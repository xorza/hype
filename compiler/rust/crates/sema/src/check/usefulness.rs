//! Which values the arms of a `match` or the pattern of a `let` leave out, and which arm no
//! value reaches, by Maranget's usefulness
//! ([Warnings for pattern matching](http://moscova.inria.fr/~maranget/papers/warn/warn.pdf)),
//! as rustc finds them: a pattern is useful after others where some value matches it and
//! none of them.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;
use core::slice;

use collections::{ListPool, SideTable, Table, index};
use syntax::{FloatType, IntType};

use crate::hir::{Expr, Pat, PatId};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::package::PackageId;
use crate::program::ty::{TyId, TyKind};
use crate::value::{Value, ValueId, int};

/// The most cases the sides of `|` in one pattern make, each a choice of a side of every
/// `|` in it: past it the pattern is refused, as rustc refuses a match past its
/// `pattern_complexity` limit.
const ALTERNATIVES_MAX: usize = 1 << 10;
/// The most steps the check of one `match` or `let` takes, for the same reason: the
/// algorithm is exponential in the patterns' depth at worst.
const STEPS_MAX: u32 = 1 << 16;

/// What the check finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Finding {
    /// A value no arm matches, as a pattern is written, and the enum it is of where that is one
    /// that may gain it.
    Missing { value: String, grows: Option<DefId> },
    /// An arm, or a side of `|`, that no value reaches past `covered`, after which none does.
    Unreachable { side: Side, covered: Side },
    /// The patterns have more cases than are checked.
    TooComplex,
}

/// What values reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// The arm at a position.
    Arm(usize),
    /// A side of an `|`.
    Pat(PatId),
}

/// An arm of a `match`: a pattern for each value matched. One with a guard covers none.
#[derive(Debug, Clone, Copy)]
pub(super) struct Arm<'a> {
    pub(super) pats: &'a [PatId],
    pub(super) is_guarded: bool,
}

/// The patterns of one body, read for the check of each of its `match`es and `let`s.
pub(super) struct Usefulness<'a> {
    pub(super) program: &'a Program,
    /// The one the body is of, which knows every variant of its own enums.
    pub(super) package: PackageId,
    pub(super) pats: &'a Table<Pat>,
    pub(super) tys: &'a SideTable<Pat, TyId>,
    pub(super) lists: &'a ListPool<Pat>,
    pub(super) exprs: &'a Table<Expr>,
}

/// A pattern with no `|`, as the algorithm takes it apart.
#[derive(Debug, Clone)]
struct Flat {
    ty: TyId,
    kind: FlatKind,
}

#[derive(Debug, Clone)]
enum FlatKind {
    /// What matches anything: `_` or a name.
    Wild,
    /// A constructor, and a pattern for each of its fields: a run of `fields`.
    Ctor { ctor: Ctor, fields: Range<usize> },
}

/// What makes a value of a type, one of a set the type's values are split by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctor {
    /// The one of a struct, a tuple or `()`.
    Single,
    Variant(u32),
    Bool(bool),
    /// An integer by its bits, as a value holds them.
    Int(u64),
    Char(char),
    Text(ValueId),
    /// A float by its bits, `-0.0` as `0.0` is, as `==` finds them equal.
    Float(u64),
}

/// One case of patterns side by side: a choice of a side of each `|` in them.
#[derive(Debug, Clone)]
struct Alternative {
    /// What is left of each pattern.
    flats: Vec<usize>,
    /// The sides chosen, each `|`'s inside the one before.
    sides: Vec<PatId>,
}

impl Alternative {
    /// The one case of a pattern with no `|` in it and no fields.
    fn one(flat: usize) -> Vec<Self> {
        vec![Self {
            flats: vec![flat],
            sides: Vec::new(),
        }]
    }
}

/// A value a pattern is useful for, column by column.
#[derive(Debug, Clone)]
enum Witness {
    Wild,
    /// A variant that this enum may gain.
    Later(DefId),
    Ctor {
        ctor: Ctor,
        ty: TyId,
        fields: Vec<Self>,
    },
}

/// How a column's constructors split its type's values.
enum Split {
    /// They are every one there is: these.
    Complete(Vec<Ctor>),
    /// Some value is missing: one with this constructor, or any where `None`.
    Incomplete(Option<Ctor>),
    /// They are every one there is yet of this enum.
    Growing(DefId),
}

/// The check of one `match` or `let`, which the steps bound.
struct Run<'u, 'a> {
    of: &'u Usefulness<'a>,
    flats: Vec<Flat>,
    fields: Vec<usize>,
    steps: u32,
    /// Whether an enum may have variants not known here.
    is_growing: bool,
}

/// The step bound was reached.
struct TooComplex;

impl Usefulness<'_> {
    /// Checks a `match`'s arms, in their order, or the pattern of a `let`, against values of
    /// `tys`: each arm and each side of `|` in it no value reaches, then values none of the arms
    /// matches. The arms from `looped` on may be reached by none, and a loop's variants are those
    /// an enum gains, too.
    pub(super) fn check(
        &self,
        arms: &[Arm<'_>],
        looped: Option<usize>,
        tys: &[TyId],
        findings: &mut Vec<Finding>,
    ) {
        let mut run = Run {
            of: self,
            flats: Vec::new(),
            fields: Vec::new(),
            steps: 0,
            is_growing: looped.is_none(),
        };
        let reached = looped.unwrap_or(arms.len());
        if run.check(arms, reached, tys, findings).is_err() {
            findings.clear();
            findings.push(Finding::TooComplex);
        }
    }
}

impl Run<'_, '_> {
    fn check(
        &mut self,
        arms: &[Arm<'_>],
        reached: usize,
        tys: &[TyId],
        findings: &mut Vec<Finding>,
    ) -> Result<(), TooComplex> {
        // Every arm's cases, a run of `alternatives` each.
        let mut alternatives = Vec::new();
        let mut runs = Vec::with_capacity(arms.len());
        for arm in arms {
            let start = alternatives.len();
            alternatives.extend(self.expand_all(arm.pats)?);
            runs.push(start..alternatives.len());
        }
        // Whether each case is useful after those before it that keep values from it.
        let mut is_useful = Vec::with_capacity(alternatives.len());
        let mut rows: Vec<Vec<usize>> = Vec::with_capacity(alternatives.len());
        for (arm, run) in arms.iter().zip(&runs) {
            let before = rows.len();
            for alt in &alternatives[run.clone()] {
                is_useful.push(self.useful(&rows, &alt.flats)?.is_some());
                rows.push(alt.flats.clone());
            }
            // What its guard refuses is left to the arms after it.
            if arm.is_guarded {
                rows.truncate(before);
            }
        }
        for (arm, run) in runs[..reached].iter().enumerate() {
            if !is_useful[run.clone()].iter().any(|&useful| useful) {
                let cases: Vec<usize> = run.clone().collect();
                let covered = self.covered_cases(&alternatives, &runs, arms, arm, &cases)?;
                let side = Side::Arm(arm);
                findings.push(Finding::Unreachable { side, covered });
                continue;
            }
            // A side no case of which is useful, where the side around it, or the arm, has
            // one that is.
            for nth in run.clone() {
                for (depth, &side) in alternatives[nth].sides.iter().enumerate() {
                    let with_side: Vec<usize> = run
                        .clone()
                        .filter(|&other| alternatives[other].sides.contains(&side))
                        .collect();
                    if with_side.iter().any(|&other| is_useful[other]) {
                        continue;
                    }
                    // Reported once, at its first case, and not under a side reported.
                    if with_side.first() != Some(&nth) {
                        continue;
                    }
                    let is_outer_useful = depth == 0 || {
                        let outer = alternatives[nth].sides[depth - 1];
                        run.clone().any(|other| {
                            alternatives[other].sides.contains(&outer) && is_useful[other]
                        })
                    };
                    if is_outer_useful {
                        let covered =
                            self.covered_cases(&alternatives, &runs, arms, arm, &with_side)?;
                        let side = Side::Pat(side);
                        findings.push(Finding::Unreachable { side, covered });
                    }
                }
            }
        }
        let wilds: Vec<usize> = tys
            .iter()
            .map(|&ty| self.flat(ty, FlatKind::Wild))
            .collect();
        if let Some(witness) = self.useful(&rows, &wilds)? {
            let (mut value, mut grows) = (String::new(), None);
            for (nth, witness) in witness.iter().enumerate() {
                if nth > 0 {
                    value.push_str(", ");
                }
                self.write(witness, &mut value, &mut grows);
            }
            findings.push(Finding::Missing { value, grows });
        }
        Ok(())
    }

    /// What none of `cases`, of the arm at `own`, is useful after: the case the last of them
    /// stops being useful at, named as its arm where it is of another arm, else as its side.
    fn covered_cases(
        &mut self,
        alternatives: &[Alternative],
        runs: &[Range<usize>],
        arms: &[Arm<'_>],
        own: usize,
        cases: &[usize],
    ) -> Result<Side, TooComplex> {
        let covers = |&before: &usize| {
            (runs.iter().zip(arms).enumerate())
                .any(|(nth, (run, arm))| run.contains(&before) && (nth == own || !arm.is_guarded))
        };
        let mut last = 0;
        for &case in cases {
            // Useful after no rows, and after all before it not.
            let mut rows = Vec::new();
            for before in (0..case).filter(covers) {
                rows.push(alternatives[before].flats.clone());
                if self.useful(&rows, &alternatives[case].flats)?.is_none() {
                    last = last.max(before);
                    break;
                }
            }
        }
        let covering = runs.iter().position(|run| run.contains(&last));
        let covering = covering.expect("every case is of an arm");
        Ok(match alternatives[last].sides.last() {
            Some(&side) if covering == own => Side::Pat(side),
            _ => Side::Arm(covering),
        })
    }

    fn flat(&mut self, ty: TyId, kind: FlatKind) -> usize {
        self.flats.push(Flat { ty, kind });
        self.flats.len() - 1
    }

    /// The cases of patterns side by side: each one's, crossed with every other's.
    fn expand_all(&mut self, pats: &[PatId]) -> Result<Vec<Alternative>, TooComplex> {
        let mut partial = vec![Alternative {
            flats: Vec::new(),
            sides: Vec::new(),
        }];
        for &pat in pats {
            let cases = self.expand(pat)?;
            if partial.len() * cases.len() > ALTERNATIVES_MAX {
                return Err(TooComplex);
            }
            let mut crossed = Vec::with_capacity(partial.len() * cases.len());
            for before in &partial {
                for case in &cases {
                    let mut both = before.clone();
                    both.flats.extend_from_slice(&case.flats);
                    both.sides.extend_from_slice(&case.sides);
                    crossed.push(both);
                }
            }
            partial = crossed;
        }
        Ok(partial)
    }

    /// The cases of a pattern, `|` by `|`.
    fn expand(&mut self, pat: PatId) -> Result<Vec<Alternative>, TooComplex> {
        let of = self.of;
        let ty = of.tys[pat];
        let ctor = match of.pats[pat] {
            // No value of `Never` is one of several.
            Pat::Fields(_) if of.program.types[ty] == TyKind::Never => {
                let flat = self.flat(ty, FlatKind::Wild);
                return Ok(Alternative::one(flat));
            }
            Pat::Wild | Pat::Binding(_) | Pat::Lent { .. } => {
                let flat = self.flat(ty, FlatKind::Wild);
                return Ok(Alternative::one(flat));
            }
            Pat::Or(sides) => {
                let mut all = Vec::new();
                for &side in &of.lists[sides] {
                    for mut alt in self.expand(side)? {
                        alt.sides.insert(0, side);
                        all.push(alt);
                    }
                    if all.len() > ALTERNATIVES_MAX {
                        return Err(TooComplex);
                    }
                }
                return Ok(all);
            }
            Pat::Literal(literal) => {
                let Expr::Literal(value) = of.exprs[literal] else {
                    unreachable!("a literal pattern's expression is a literal");
                };
                let ctor = match of.program.types.values[value] {
                    Value::Int { bits, .. } => Ctor::Int(bits),
                    Value::Float { ty, bits } => Ctor::Float(Self::canonical(ty, bits)),
                    Value::Bool(value) => Ctor::Bool(value),
                    Value::Char(value) => Ctor::Char(value),
                    Value::Unit => Ctor::Single,
                    Value::Str(_)
                    | Value::Param { .. }
                    | Value::Named { .. }
                    | Value::Infer { .. } => {
                        unreachable!("a text's pattern is no literal's")
                    }
                };
                let flat = self.flat(ty, FlatKind::Ctor { ctor, fields: 0..0 });
                return Ok(Alternative::one(flat));
            }
            Pat::Text { text, .. } => {
                let ctor = Ctor::Text(text);
                let flat = self.flat(ty, FlatKind::Ctor { ctor, fields: 0..0 });
                return Ok(Alternative::one(flat));
            }
            Pat::Fields(fields) => (Ctor::Single, &of.lists[fields]),
            Pat::Variant { variant, fields } => (Ctor::Variant(variant), &of.lists[fields]),
            Pat::Deref(ref pat) => (Ctor::Single, slice::from_ref(pat)),
        };
        let (ctor, fields) = ctor;
        let mut cases = self.expand_all(fields)?;
        for case in &mut cases {
            let start = self.fields.len();
            self.fields.append(&mut case.flats);
            let fields = start..self.fields.len();
            case.flats
                .push(self.flat(ty, FlatKind::Ctor { ctor, fields }));
        }
        Ok(cases)
    }

    /// The bits of a float, `-0.0`'s as `0.0`'s: the two are one where values are compared.
    fn canonical(ty: FloatType, bits: u64) -> u64 {
        let is_zero = match ty {
            FloatType::F32 => Value::f32_of(bits) == 0.0,
            FloatType::F64 => f64::from_bits(bits) == 0.0,
        };
        if is_zero { 0 } else { bits }
    }

    /// The types of the fields of a constructor of `ty`.
    fn field_tys(&self, ty: TyId, ctor: Ctor) -> Vec<TyId> {
        let program = self.of.program;
        match (ctor, program.types[ty]) {
            (Ctor::Variant(variant), _) => (0..program.variant_fields(ty, variant).len())
                .map(|field| program.variant_field_ty(ty, variant, index::from_usize(field)))
                .collect(),
            (Ctor::Single, TyKind::Adt { .. } | TyKind::Tuple(_)) => (0..program.field_count(ty))
                .map(|field| program.field_ty(ty, field))
                .collect(),
            (Ctor::Single, TyKind::Ref { pointee, .. }) => vec![pointee],
            _ => Vec::new(),
        }
    }

    /// Whether a pattern is useful after `rows`, all of one width: where it is, the value it
    /// matches and they do not, column by column.
    fn useful(
        &mut self,
        rows: &[Vec<usize>],
        q: &[usize],
    ) -> Result<Option<Vec<Witness>>, TooComplex> {
        self.steps += 1;
        if self.steps > STEPS_MAX {
            return Err(TooComplex);
        }
        let Some((&head, rest)) = q.split_first() else {
            return Ok(rows.is_empty().then(Vec::new));
        };
        let ty = self.flats[head].ty;
        if let FlatKind::Ctor { ctor, ref fields } = self.flats[head].kind {
            let mut q = self.fields[fields.clone()].to_vec();
            let arity = q.len();
            q.extend_from_slice(rest);
            let specialized = self.specialize(rows, ty, ctor);
            return Ok(self
                .useful(&specialized, &q)?
                .map(|witness| Self::rebuilt(ctor, ty, arity, witness)));
        }
        let mut seen = Vec::new();
        for row in rows {
            if let FlatKind::Ctor { ctor, .. } = self.flats[row[0]].kind
                && !seen.contains(&ctor)
            {
                seen.push(ctor);
            }
        }
        match self.split(ty, &seen) {
            Split::Complete(all) => {
                for ctor in all {
                    let mut q = self.wilds(ty, ctor);
                    let arity = q.len();
                    q.extend_from_slice(rest);
                    let specialized = self.specialize(rows, ty, ctor);
                    if let Some(witness) = self.useful(&specialized, &q)? {
                        return Ok(Some(Self::rebuilt(ctor, ty, arity, witness)));
                    }
                }
                Ok(None)
            }
            split @ (Split::Incomplete(_) | Split::Growing(_)) => {
                let default: Vec<Vec<usize>> = rows
                    .iter()
                    .filter(|row| matches!(self.flats[row[0]].kind, FlatKind::Wild))
                    .map(|row| row[1..].to_vec())
                    .collect();
                let Some(mut witness) = self.useful(&default, rest)? else {
                    return Ok(None);
                };
                let head = match split {
                    Split::Growing(def) => Witness::Later(def),
                    Split::Incomplete(Some(ctor)) => Witness::Ctor {
                        ctor,
                        ty,
                        fields: vec![Witness::Wild; self.field_tys(ty, ctor).len()],
                    },
                    _ => Witness::Wild,
                };
                witness.insert(0, head);
                Ok(Some(witness))
            }
        }
    }

    /// The rows whose first pattern matches a value of `ctor`, that pattern taken apart into
    /// its fields' before the rest.
    fn specialize(&mut self, rows: &[Vec<usize>], ty: TyId, ctor: Ctor) -> Vec<Vec<usize>> {
        let wilds = self.wilds(ty, ctor);
        let mut specialized = Vec::new();
        for row in rows {
            let fields = match &self.flats[row[0]].kind {
                FlatKind::Wild => wilds.clone(),
                FlatKind::Ctor {
                    ctor: other,
                    fields,
                } if *other == ctor => self.fields[fields.clone()].to_vec(),
                FlatKind::Ctor { .. } => continue,
            };
            let mut specialized_row = fields;
            specialized_row.extend_from_slice(&row[1..]);
            specialized.push(specialized_row);
        }
        specialized
    }

    /// A `_` for each field of a constructor of `ty`.
    fn wilds(&mut self, ty: TyId, ctor: Ctor) -> Vec<usize> {
        self.field_tys(ty, ctor)
            .into_iter()
            .map(|ty| self.flat(ty, FlatKind::Wild))
            .collect()
    }

    /// The witness of a constructor of `arity` fields, which are the first of `witness`.
    fn rebuilt(ctor: Ctor, ty: TyId, arity: usize, mut witness: Vec<Witness>) -> Vec<Witness> {
        let fields = witness.drain(..arity).collect();
        witness.insert(0, Witness::Ctor { ctor, ty, fields });
        witness
    }

    /// How the constructors `seen` in a column of `ty` split its values.
    fn split(&self, ty: TyId, seen: &[Ctor]) -> Split {
        let program = self.of.program;
        let all: Vec<Ctor> = match program.types[ty] {
            TyKind::Bool => vec![Ctor::Bool(false), Ctor::Bool(true)],
            // Its fields hold an error, so no pattern here takes it apart.
            TyKind::Adt { def, .. } if program.adt_fields(def).is_none() => {
                return Split::Incomplete(None);
            }
            TyKind::Adt { def, .. } if program.defs[def].kind == DefKind::Enum => {
                let count = program.variants_of(ty).len();
                (0..index::from_usize(count)).map(Ctor::Variant).collect()
            }
            TyKind::Adt { .. } | TyKind::Tuple(_) | TyKind::Unit | TyKind::Ref { .. } => {
                vec![Ctor::Single]
            }
            TyKind::Int(int) => return Self::split_int(int, seen),
            _ => return Split::Incomplete(None),
        };
        match all.iter().find(|ctor| !seen.contains(ctor)) {
            None => match program.types[ty] {
                TyKind::Adt { def, .. } if self.may_grow(def) => Split::Growing(def),
                _ => Split::Complete(all),
            },
            Some(_) if seen.is_empty() => Split::Incomplete(None),
            Some(&missing) => Split::Incomplete(Some(missing)),
        }
    }

    /// Whether the enum `def` may gain variants that the package of the body does not know.
    fn may_grow(&self, def: DefId) -> bool {
        let program = self.of.program;
        self.is_growing
            && program.non_exhaustive.contains(def)
            && program.modules[program.defs[def].module].package != self.of.package
    }

    /// An integer column is complete where it lists every value of its type; else the value
    /// missing is the first of 0, 1, …, the largest, then -1, -2, … that it does not list.
    fn split_int(ty: IntType, seen: &[Ctor]) -> Split {
        let count = 1_u128 << ty.bits();
        if seen.len() as u128 == count {
            return Split::Complete(seen.to_vec());
        }
        if seen.is_empty() {
            return Split::Incomplete(None);
        }
        let (min, max) = int::range(ty);
        let candidates = (0..=max).chain((min..0).rev());
        for value in candidates.take(seen.len() + 1) {
            let bits = int::bits(ty, value).expect("a value of the type's range has bits");
            if !seen.contains(&Ctor::Int(bits)) {
                return Split::Incomplete(Some(Ctor::Int(bits)));
            }
        }
        unreachable!("fewer values are listed than the first of them past the list");
    }

    /// A witness as a pattern is written, and the first enum in it that may gain a variant.
    fn write(&self, witness: &Witness, out: &mut String, grows: &mut Option<DefId>) {
        let written = "a `String` takes every write";
        let program = self.of.program;
        let (ctor, ty, fields) = match witness {
            Witness::Wild => return out.push('_'),
            Witness::Later(def) => {
                grows.get_or_insert(*def);
                return out.push('_');
            }
            Witness::Ctor { ctor, ty, fields } => (ctor, ty, fields),
        };
        let ty = *ty;
        let names: Vec<String> = match (ctor, program.types[ty]) {
            (Ctor::Bool(value), _) => {
                write!(out, "{value}").expect(written);
                return;
            }
            (Ctor::Int(bits), TyKind::Int(int)) => {
                write!(out, "{}", int::value(int, *bits)).expect(written);
                return;
            }
            (Ctor::Float(_) | Ctor::Char(_) | Ctor::Text(_), _) => {
                unreachable!("no witness names a float, a `char` or a text")
            }
            (Ctor::Single, TyKind::Unit) => {
                out.push_str("()");
                return;
            }
            // It is matched by what it refers to.
            (Ctor::Single, TyKind::Ref { .. }) => return self.write(&fields[0], out, grows),
            (Ctor::Variant(variant), TyKind::Adt { def, .. }) => {
                let enum_name = &program.symbols[program.defs[def].name];
                write!(out, "{enum_name}.{}", program.variant_name(ty, *variant)).expect(written);
                if fields.is_empty() {
                    return;
                }
                program
                    .variant_fields(ty, *variant)
                    .iter()
                    .map(|field| String::from(&program.symbols[field.name]))
                    .collect()
            }
            (Ctor::Single, TyKind::Adt { def, .. }) => {
                out.push_str(&program.symbols[program.defs[def].name]);
                (0..program.field_count(ty))
                    .map(|field| String::from(program.field_name(ty, field)))
                    .collect()
            }
            (Ctor::Single, TyKind::Tuple(_)) => (0..program.field_count(ty))
                .map(|field| String::from(program.field_name(ty, field)))
                .collect(),
            (ctor, ty) => unreachable!("no {ctor:?} makes a {ty:?}"),
        };
        out.push('(');
        if let (Ctor::Variant(_), [field]) = (ctor, &**fields) {
            self.write(field, out, grows);
        } else {
            let mut separator = "";
            for (name, field) in names.iter().zip(fields) {
                if !matches!(field, Witness::Wild) {
                    write!(out, "{separator}{name}: ").expect(written);
                    self.write(field, out, grows);
                    separator = ", ";
                }
            }
            if fields.iter().any(|field| matches!(field, Witness::Wild)) {
                write!(out, "{separator}..").expect(written);
            }
        }
        out.push(')');
    }
}
