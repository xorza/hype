//! Which values the arms of a `match` or the pattern of a `let` leave out, and which arm no
//! value reaches, by Maranget's usefulness
//! ([Warnings for pattern matching](http://moscova.inria.fr/~maranget/papers/warn/warn.pdf)),
//! as rustc finds them: a pattern is useful after others where some value matches it and
//! none of them. What the patterns before one are is kept in a tree of their constructors, so a
//! pattern is held to those alone that match a value it matches, and a `match` takes time by its
//! length. Refused: the rows gone through for each pattern, as rustc does.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;
use core::slice;

use collections::{Id, IndexMap, ListPool, SideTable, Table, index};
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
/// The most steps the check of one case of one pattern takes, for the same reason: the algorithm is
/// exponential in the patterns' depth at worst. Not of the whole `match`, which may be long.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

/// The rows that match a value of the constructors on the way to a node from the first, whose rows
/// are the cases themselves. A node takes its rows from the one above it when it is asked for.
#[derive(Debug, Default)]
struct Node {
    /// In the order of their cases.
    rows: Vec<Row>,
    /// Those that start with a constructor.
    groups: Vec<GroupId>,
    /// The places in `rows` of those that start with a `_`.
    wilds: Vec<usize>,
    /// Those with that `_` left out, and how many of `wilds` it has.
    default: Option<NodeId>,
    default_taken: usize,
}

type NodeId = Id<Node>;

/// Some patterns of one case, side by side.
#[derive(Debug, Clone, Copy)]
struct Row {
    /// Their run of `cells`.
    start: usize,
    end: usize,
    case: usize,
    /// The arm the case is of, where that has a guard.
    guarded: Option<usize>,
}

/// The rows of a node that match a value of one constructor.
#[derive(Debug)]
struct Group {
    /// The places in the node's `rows` of those that start with it.
    rows: Vec<usize>,
    /// A `_` for each of its fields.
    wilds: Vec<usize>,
    /// The rows with the constructor taken apart into its fields, those of the node that start with a
    /// `_` among them.
    node: NodeId,
    /// How many of `rows` and of the node's `wilds` it has.
    taken: usize,
    wilds_taken: usize,
}

type GroupId = Id<Group>;

/// The cases a pattern is held to: those before `end`, and of the arms with a guard `arm`'s alone.
#[derive(Debug, Clone, Copy)]
struct Before {
    end: usize,
    arm: usize,
}

impl Before {
    fn holds(self, row: &Row) -> bool {
        row.case < self.end && row.guarded.is_none_or(|arm| arm == self.arm)
    }
}

/// Every case of the arms of one `match` or `let`, and each arm's run of them.
struct Cases {
    alternatives: Vec<Alternative>,
    runs: Vec<Range<usize>>,
}

/// The check of one `match` or `let`.
struct Run<'u, 'a> {
    of: &'u Usefulness<'a>,
    flats: Vec<Flat>,
    fields: Vec<usize>,
    nodes: Table<Node>,
    groups: Table<Group>,
    group_of: IndexMap<(NodeId, Ctor), GroupId>,
    /// The patterns of each row.
    cells: Vec<usize>,
    /// Those of the case being checked.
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
            nodes: Table::new(),
            groups: Table::new(),
            group_of: IndexMap::new(),
            cells: Vec::new(),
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
        let first = self.nodes.push(Node::default());
        let cases = Cases { alternatives, runs };
        let Cases { alternatives, runs } = &cases;
        // Whether each case is useful after those before it that keep values from it.
        let mut is_useful = Vec::with_capacity(alternatives.len());
        for (nth, (arm, run)) in arms.iter().zip(runs).enumerate() {
            for case in run.clone() {
                let flats = &alternatives[case].flats;
                let before = Before {
                    end: case,
                    arm: nth,
                };
                is_useful.push(self.case(first, flats, before)?.is_some());
                // What a guard refuses is left to the arms after it.
                if !arm.is_guarded || run.len() > 1 {
                    let guarded = arm.is_guarded.then_some(nth);
                    let start = self.cells.len();
                    self.cells.extend_from_slice(flats);
                    self.add_row(first, start, case, guarded);
                }
            }
        }
        for (arm, run) in runs[..reached].iter().enumerate() {
            if !is_useful[run.clone()].iter().any(|&useful| useful) {
                let of_arm: Vec<usize> = run.clone().collect();
                let covered = self.covered_cases(first, &cases, arm, &of_arm)?;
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
                        let covered = self.covered_cases(first, &cases, arm, &with_side)?;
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
        let all = Before {
            end: alternatives.len(),
            arm: arms.len(),
        };
        if let Some(witness) = self.case(first, &wilds, all)? {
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

    /// What none of `of`, cases of the arm at `own`, is useful after: the case the last of them
    /// stops being useful at, named as its arm where it is of another arm, else as its side.
    fn covered_cases(
        &mut self,
        first: NodeId,
        cases: &Cases,
        own: usize,
        of: &[usize],
    ) -> Result<Side, TooComplex> {
        let Cases { alternatives, runs } = cases;
        let mut last = 0;
        for &case in of {
            // Useful after those before `useful`, and not after those before `end`.
            let (mut useful, mut end) = (0, case);
            while end - useful > 1 {
                let middle = useful.midpoint(end);
                let before = Before {
                    end: middle,
                    arm: own,
                };
                if self
                    .case(first, &alternatives[case].flats, before)?
                    .is_some()
                {
                    useful = middle;
                } else {
                    end = middle;
                }
            }
            last = last.max(useful);
        }
        let covering = runs.partition_point(|run| run.end <= last);
        Ok(match alternatives[last].sides.last() {
            Some(&side) if covering == own => Side::Pat(side),
            _ => Side::Arm(covering),
        })
    }

    /// Whether a case of the patterns `flats` is useful after those `before`, as [`useful`](Self::useful)
    /// says.
    fn case(
        &mut self,
        first: NodeId,
        flats: &[usize],
        before: Before,
    ) -> Result<Option<Vec<Witness>>, TooComplex> {
        self.steps = 0;
        self.useful(first, flats, before)
    }

    /// Adds a row to a node, after those it has: of the patterns in `cells` from `start` on.
    fn add_row(&mut self, node: NodeId, start: usize, case: usize, guarded: Option<usize>) {
        let end = self.cells.len();
        let nth = self.nodes[node].rows.len();
        self.nodes[node].rows.push(Row {
            start,
            end,
            case,
            guarded,
        });
        if start == end {
            return;
        }
        let Flat { ty, ref kind } = self.flats[self.cells[start]];
        match *kind {
            FlatKind::Wild => self.nodes[node].wilds.push(nth),
            FlatKind::Ctor { ctor, .. } => {
                let group = self.group(node, ty, ctor);
                self.groups[group].rows.push(nth);
            }
        }
    }

    /// The group of a node of a constructor of `ty`, which has no row where none came yet.
    fn group(&mut self, node: NodeId, ty: TyId, ctor: Ctor) -> GroupId {
        if let Some(&group) = self.group_of.get(&(node, ctor)) {
            return group;
        }
        let wilds = self.wilds(ty, ctor);
        let taken_apart = self.nodes.push(Node::default());
        let group = self.groups.push(Group {
            rows: Vec::new(),
            wilds,
            node: taken_apart,
            taken: 0,
            wilds_taken: 0,
        });
        self.group_of.insert((node, ctor), group);
        self.nodes[node].groups.push(group);
        group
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

    /// Whether the patterns `q` are useful after those rows of a node that `before` holds: where
    /// they are, the value they match and the rows do not, column by column.
    fn useful(
        &mut self,
        node: NodeId,
        q: &[usize],
        before: Before,
    ) -> Result<Option<Vec<Witness>>, TooComplex> {
        self.steps += 1;
        if self.steps > STEPS_MAX {
            return Err(TooComplex);
        }
        let Some((&head, rest)) = q.split_first() else {
            let is_matched = self.nodes[node].rows.iter().any(|row| before.holds(row));
            return Ok((!is_matched).then(Vec::new));
        };
        let ty = self.flats[head].ty;
        if let FlatKind::Ctor { ctor, ref fields } = self.flats[head].kind {
            let fields = self.fields[fields.clone()].to_vec();
            return self.useful_as(node, ty, ctor, fields, rest, before);
        }
        let split = self.split(node, ty, before);
        if let Split::Complete(all) = split {
            for ctor in all {
                let group = self.group(node, ty, ctor);
                let fields = self.groups[group].wilds.clone();
                if let Some(witness) = self.useful_as(node, ty, ctor, fields, rest, before)? {
                    return Ok(Some(witness));
                }
            }
            return Ok(None);
        }
        let default = self.default(node);
        let Some(mut witness) = self.useful(default, rest, before)? else {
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

    /// Whether a pattern of the constructor `ctor`, of the fields `q`, then `rest`, is useful, as
    /// [`useful`](Self::useful) says.
    fn useful_as(
        &mut self,
        node: NodeId,
        ty: TyId,
        ctor: Ctor,
        mut q: Vec<usize>,
        rest: &[usize],
        before: Before,
    ) -> Result<Option<Vec<Witness>>, TooComplex> {
        let arity = q.len();
        q.extend_from_slice(rest);
        let specialized = self.specialized(node, ty, ctor);
        let witness = self.useful(specialized, &q, before)?;
        Ok(witness.map(|witness| Self::rebuilt(ctor, ty, arity, witness)))
    }

    /// The node of the rows whose first pattern matches a value of `ctor`, that pattern taken apart
    /// into its fields' before the rest.
    fn specialized(&mut self, node: NodeId, ty: TyId, ctor: Ctor) -> NodeId {
        let group = self.group(node, ty, ctor);
        let to = self.groups[group].node;
        loop {
            let Group {
                ref rows,
                taken,
                wilds_taken,
                ..
            } = self.groups[group];
            let own = rows.get(taken).copied();
            let wild = self.nodes[node].wilds.get(wilds_taken).copied();
            // The first of the two is of the case before the other's.
            let nth = match (own, wild) {
                (None, None) => return to,
                (Some(own), None) => own,
                (None, Some(wild)) => wild,
                (Some(own), Some(wild)) => own.min(wild),
            };
            let row = self.nodes[node].rows[nth];
            let start = self.cells.len();
            let Group {
                wilds,
                taken,
                wilds_taken,
                ..
            } = &mut self.groups[group];
            match &self.flats[self.cells[row.start]].kind {
                FlatKind::Wild => {
                    *wilds_taken += 1;
                    self.cells.extend_from_slice(wilds);
                }
                FlatKind::Ctor { fields, .. } => {
                    *taken += 1;
                    self.cells.extend_from_slice(&self.fields[fields.clone()]);
                }
            }
            self.cells.extend_from_within(row.start + 1..row.end);
            self.add_row(to, start, row.case, row.guarded);
        }
    }

    /// The node of the rows that match a value of a constructor none of them names.
    fn default(&mut self, node: NodeId) -> NodeId {
        let to = if let Some(to) = self.nodes[node].default {
            to
        } else {
            let to = self.nodes.push(Node::default());
            self.nodes[node].default = Some(to);
            to
        };
        while let Some(&nth) = self.nodes[node].wilds.get(self.nodes[node].default_taken) {
            self.nodes[node].default_taken += 1;
            let row = self.nodes[node].rows[nth];
            let start = self.cells.len();
            self.cells.extend_from_within(row.start + 1..row.end);
            self.add_row(to, start, row.case, row.guarded);
        }
        to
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

    /// Whether a row of a node that `before` holds starts with `ctor`.
    fn is_seen(&self, node: NodeId, ctor: Ctor, before: Before) -> bool {
        let group = self.group_of.get(&(node, ctor));
        group.is_some_and(|&group| self.has_row(node, group, before))
    }

    fn has_row(&self, node: NodeId, group: GroupId, before: Before) -> bool {
        let rows = &self.nodes[node].rows;
        (self.groups[group].rows.iter()).any(|&nth| before.holds(&rows[nth]))
    }

    /// Whether some row of a node that `before` holds starts with a constructor.
    fn is_any_seen(&self, node: NodeId, before: Before) -> bool {
        (self.nodes[node].groups.iter()).any(|&group| self.has_row(node, group, before))
    }

    /// How the constructors in the first column of a node, of `ty`, split its values.
    fn split(&self, node: NodeId, ty: TyId, before: Before) -> Split {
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
            TyKind::Int(int) => return self.split_int(node, int, before),
            _ => return Split::Incomplete(None),
        };
        match (all.iter()).find(|&&ctor| !self.is_seen(node, ctor, before)) {
            None => match program.types[ty] {
                TyKind::Adt { def, .. } if self.may_grow(def) => Split::Growing(def),
                _ => Split::Complete(all),
            },
            Some(&missing) => Split::Incomplete(self.is_any_seen(node, before).then_some(missing)),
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
    fn split_int(&self, node: NodeId, ty: IntType, before: Before) -> Split {
        let (min, max) = int::range(ty);
        let ctors = (0..=max).chain((min..0).rev()).map(|value| {
            Ctor::Int(int::bits(ty, value).expect("a value of the type's range has bits"))
        });
        let missing = (ctors.clone()).find(|&ctor| !self.is_seen(node, ctor, before));
        if missing.is_none() {
            return Split::Complete(ctors.collect());
        }
        Split::Incomplete(missing.filter(|_| self.is_any_seen(node, before)))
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
