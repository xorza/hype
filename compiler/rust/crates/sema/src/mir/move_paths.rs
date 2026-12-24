use alloc::vec::Vec;
use core::ops::Range;

use collections::{BitSet, Id, IndexMap, Table, index};

use crate::mir::{
    Local, LocalId, Mir, Operand, Place, Point, Projection, Rvalue, Statement, Terminator,
};

pub(crate) type MovePathId = Id<MovePath>;

/// A place a body may move a value out of by itself: a local, or a part that some statement
/// moves or takes apart, and each part on the way to one. A part is a field, or a field of a
/// variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MovePath {
    /// The path it is a field of: a local has none.
    pub(crate) parent: Option<MovePathId>,
    /// One past the last path inside it: they follow it, so a path and what is inside it are
    /// one run of ids.
    end: u32,
}

/// The move paths of one body: a local's, then those inside it, for each local in turn.
#[derive(Debug)]
pub(crate) struct MovePaths {
    paths: Table<MovePath>,
    /// The path of each local, by the local's index.
    locals: Vec<MovePathId>,
    /// The locals that some statement or block's end moves out of, takes apart or ends, whole or in
    /// part.
    emptied: BitSet<Local>,
    /// The path of a part of a path, a field or a variant's field, where the part is one.
    fields: IndexMap<(MovePathId, Projection), MovePathId>,
}

/// The path a place is, or the innermost one it is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) path: MovePathId,
    /// Whether the place is the path. One that is not is a field nothing moves by itself, or
    /// is reached through a reference the path holds.
    pub(crate) is_exact: bool,
}

/// What a statement or the end of a block does with a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    /// Reads or lends what it holds.
    Read(Place),
    /// Takes what it holds out of it.
    Move(Place),
    /// Gives it a value.
    Write(Place),
    /// Ends what it holds: where its scope ends, or before an assignment gives it another.
    Drop(Place),
    /// Leaves it with no value and ends nothing: what it held is taken apart.
    Deinit(Place),
}

impl MovePaths {
    pub(crate) fn new(mir: &Mir) -> Self {
        // Every place moved and each place it is inside of, as its local and its fields, in
        // one buffer: sorted, a place stands before what is inside it.
        let mut fields = Vec::new();
        let mut keys: Vec<(LocalId, Range<usize>)> = Vec::new();
        for local in mir.locals.ids() {
            keys.push((local, 0..0));
        }
        let mut emptied = BitSet::new(mir.locals.len());
        for at in mir.points() {
            Self::effects(mir, at, |effect| {
                if let Effect::Move(place) | Effect::Deinit(place) | Effect::Drop(place) = effect {
                    emptied.insert(place.local);
                }
                let (Effect::Move(place) | Effect::Deinit(place)) = effect else {
                    return;
                };
                let start = fields.len();
                for &step in mir.projection(place) {
                    debug_assert!(
                        matches!(step, Projection::Field(_) | Projection::VariantField { .. }),
                        "nothing is moved out of what a reference refers to, or of an array"
                    );
                    fields.push(step);
                    keys.push((place.local, start..fields.len()));
                }
            });
        }
        let fields_of = |key: &(LocalId, Range<usize>)| (key.0, &fields[key.1.clone()]);
        keys.sort_unstable_by(|a, b| fields_of(a).cmp(&fields_of(b)));
        keys.dedup_by(|a, b| fields_of(a) == fields_of(b));

        let mut paths = Self {
            paths: Table::new(),
            locals: Vec::with_capacity(index::to_usize(mir.locals.len())),
            emptied,
            fields: IndexMap::new(),
        };
        // The paths the next one may be inside of, the innermost last, each with how many
        // fields lead to it.
        let mut open: Vec<(MovePathId, usize)> = Vec::new();
        for key in &keys {
            let (_, steps) = fields_of(key);
            // A place follows what it is inside of, one field further in.
            while open.last().is_some_and(|&(_, depth)| depth >= steps.len()) {
                let (closed, _) = open.pop().expect("it has a last");
                paths.paths[closed].end = paths.paths.len();
            }
            let parent = open.last().map(|&(parent, _)| parent);
            let path = paths.paths.push(MovePath { parent, end: 0 });
            match (parent, steps.last()) {
                (Some(parent), Some(&field)) => {
                    paths.fields.insert((parent, field), path);
                }
                (None, None) => {
                    debug_assert_eq!(paths.locals.len(), index::to_usize(key.0.index()));
                    paths.locals.push(path);
                }
                _ => unreachable!("a local has no field before it, and a field has its place"),
            }
            open.push((path, steps.len()));
        }
        for (closed, _) in open {
            paths.paths[closed].end = paths.paths.len();
        }
        paths
    }

    pub(crate) fn len(&self) -> u32 {
        self.paths.len()
    }

    /// How many locals the body had when its paths were found: each has one.
    pub(crate) fn local_count(&self) -> u32 {
        index::from_usize(self.locals.len())
    }

    /// Whether the body moves a value out of a place or ends one anywhere: where it does
    /// neither, every place holds its value wherever it is read, and no drop is to decide.
    pub(crate) fn has_ends(mir: &Mir) -> bool {
        let mut has_ends = false;
        for at in mir.points() {
            Self::effects(mir, at, |effect| {
                has_ends |= matches!(
                    effect,
                    Effect::Move(_) | Effect::Drop(_) | Effect::Deinit(_)
                );
            });
        }
        has_ends
    }

    /// The path of a local.
    pub(crate) fn of_local(&self, local: LocalId) -> MovePathId {
        self.locals[index::to_usize(local.index())]
    }

    /// Whether the local may be without its value, or a part of it, anywhere in its scope.
    pub(crate) fn is_emptied(&self, local: LocalId) -> bool {
        self.emptied.contains(local)
    }

    /// The path of a part of a path, where some statement moves or takes apart the part or a
    /// part of it.
    pub(crate) fn field(&self, path: MovePathId, step: Projection) -> Option<MovePathId> {
        self.fields.get(&(path, step)).copied()
    }

    pub(crate) fn parent(&self, path: MovePathId) -> Option<MovePathId> {
        self.paths[path].parent
    }

    /// A path and every path inside it.
    pub(crate) fn with_inner(&self, path: MovePathId) -> impl Iterator<Item = MovePathId> + use<> {
        (path.index()..self.paths[path].end).map(MovePathId::new)
    }

    /// Whether `inner` is `path` or inside it.
    pub(crate) fn holds(&self, path: MovePathId, inner: MovePathId) -> bool {
        (path.index()..self.paths[path].end).contains(&inner.index())
    }

    pub(crate) fn find(&self, mir: &Mir, place: Place) -> Found {
        let mut path = self.of_local(place.local);
        for &step in mir.projection(place) {
            let inner = match step {
                Projection::Field(_) | Projection::VariantField { .. } => self.field(path, step),
                Projection::Deref | Projection::Index(_) | Projection::Range { .. } => None,
            };
            let Some(inner) = inner else {
                return Found {
                    path,
                    is_exact: false,
                };
            };
            path = inner;
        }
        Found {
            path,
            is_exact: true,
        }
    }

    /// What the statement or the end of a block at a point does with the places it names, in
    /// the order it does it: its operands as written, then what it writes, each after the
    /// positions of the indexes it reads. A local's storage begins and ends around every use
    /// of it, and does nothing to what it holds.
    pub(crate) fn effects(mir: &Mir, at: Point, mut each: impl FnMut(Effect)) {
        let mut each = |effect: Effect| {
            let (Effect::Read(place)
            | Effect::Move(place)
            | Effect::Write(place)
            | Effect::Drop(place)
            | Effect::Deinit(place)) = effect;
            for local in mir.index_locals(place) {
                each(Effect::Read(Place::whole(local)));
            }
            each(effect);
        };
        let of = |operand: &Operand| match *operand {
            Operand::Copy(place) => Some(Effect::Read(place)),
            Operand::Move(place) => Some(Effect::Move(place)),
            Operand::Const(_) => None,
        };
        let block = &mir.blocks[at.block];
        if let Some(&statement) = mir.statements(at.block).get(index::to_usize(at.statement)) {
            let (place, value) = match statement {
                Statement::Assign(place, value) => (place, value),
                Statement::Deinit(place) => return each(Effect::Deinit(place)),
                Statement::StorageLive(_) | Statement::StorageDead(_) => return,
            };
            match value {
                Rvalue::Use(operand)
                | Rvalue::Unary { operand, .. }
                | Rvalue::Convert { operand, .. }
                | Rvalue::Unsize(operand)
                | Rvalue::Pointer(operand)
                | Rvalue::Cast(operand)
                | Rvalue::Address(operand)
                | Rvalue::FromAddress(operand)
                | Rvalue::MeasureOf {
                    pointer: operand, ..
                }
                | Rvalue::Repeat { value: operand, .. }
                | Rvalue::Erase { operand, .. } => {
                    of(&operand).into_iter().for_each(&mut each);
                }
                Rvalue::MulAdd(floats) => {
                    floats.iter().filter_map(of).for_each(&mut each);
                }
                Rvalue::Binary { lhs, rhs, .. }
                | Rvalue::Offset {
                    pointer: lhs,
                    count: rhs,
                    ..
                }
                | Rvalue::Parts {
                    pointer: lhs,
                    len: rhs,
                }
                | Rvalue::Distance {
                    pointer: lhs,
                    origin: rhs,
                } => {
                    [lhs, rhs].iter().filter_map(of).for_each(&mut each);
                }
                Rvalue::Measure { .. } | Rvalue::Lend(_) | Rvalue::LendConstant { .. } => {}
                Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                    mir.operands(fields)
                        .iter()
                        .filter_map(of)
                        .for_each(&mut each);
                }
                Rvalue::Ref { place, .. } | Rvalue::Discriminant(place) | Rvalue::Len(place) => {
                    each(Effect::Read(place));
                }
                // One that is the program's data stays that.
                Rvalue::Own { place, .. } if mir.is_behind(place) => each(Effect::Read(place)),
                // The `fn` owns the closure from here, where it stays.
                Rvalue::Own { place, .. } => each(Effect::Move(place)),
            }
            return each(Effect::Write(place));
        }
        debug_assert_eq!(at.statement, block.statements.end - block.statements.start);
        match block.terminator {
            Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                of(&value).into_iter().for_each(&mut each);
            }
            Terminator::Call { args, dest, .. } => {
                mir.operands(args).iter().filter_map(of).for_each(&mut each);
                each(Effect::Write(dest));
            }
            Terminator::Drop { place, .. } => each(Effect::Drop(place)),
            Terminator::Goto(_) | Terminator::Return => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use source::SourceFile;
    use target::Target;

    use super::*;
    use crate::program::Program;
    use crate::program::package::PackagePlace;

    #[test]
    fn a_path_is_a_local_or_a_field_that_is_moved_and_each_field_on_the_way() {
        let main = "
struct Pack { weight: u32 }
struct Inner { a: Pack, b: Pack }
struct Outer { inner: Inner, n: u32 }
fn keep(pack: Pack) { pack.drop() }
fn store(outer: Outer) { outer.drop() }
fn paths(outer: Outer, other: Outer, r: &Outer) -> u32 {
    keep(outer.inner.b.move())
    store(other.move())
    outer.inner.a.weight + outer.n + r.inner.b.weight
}
fn still(n: u32) -> u32 { n + 1 }";
        let file = |name: &str, text: &str| {
            SourceFile::new(String::from(name), String::from(text)).unwrap()
        };
        let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
        let package = program.add_package(
            file("package.hype", "name = \"test.program\""),
            PackagePlace::ALONE,
        );
        program.add_module(package, &["main"], file("src/main.hype", main));
        program.check();
        assert_eq!(program.diagnostics(), []);
        let body = |name: &str| {
            let mut bodies = program.bodies();
            bodies
                .find(|&(instance, _)| program.name(program.instance(instance).def) == name)
                .unwrap()
                .1
        };
        assert!(!MovePaths::has_ends(body("still")));

        // The result, the three parameters, a `()` of each call and the sum of the first two
        // fields are locals 0 to 6. `_1.inner` and `_1.inner.b` follow `_1`, so `_2` is the
        // path 4 and `_3` the path 5.
        let mir = body("paths");
        assert!(MovePaths::has_ends(mir));
        let paths = MovePaths::new(mir);
        assert_eq!(paths.len(), 9);
        let path = MovePathId::new;
        let find = |text: &str| {
            let mut found = None;
            for at in mir.points() {
                MovePaths::effects(mir, at, |effect| {
                    let (Effect::Read(place)
                    | Effect::Move(place)
                    | Effect::Write(place)
                    | Effect::Drop(place)
                    | Effect::Deinit(place)) = effect;
                    let mut dump = String::new();
                    mir.dump_place(&program, place, &mut dump);
                    if dump == text {
                        found = Some(paths.find(mir, place));
                    }
                });
            }
            found.unwrap()
        };
        let exact = |nth: u32| Found {
            path: path(nth),
            is_exact: true,
        };
        let inside = |nth: u32| Found {
            path: path(nth),
            is_exact: false,
        };
        assert_eq!(find("_1.inner.b"), exact(3));
        assert_eq!(find("_2"), exact(4));
        assert_eq!(find("_6"), exact(8));
        // A field nothing moves is inside the last path on the way to it, and what a
        // reference refers to is inside the reference's.
        assert_eq!(find("_1.inner.a.weight"), inside(2));
        assert_eq!(find("_1.n"), inside(1));
        assert_eq!(find("(*_3).inner.b.weight"), inside(5));

        assert_eq!(paths.parent(path(3)), Some(path(2)));
        assert_eq!(paths.parent(path(2)), Some(path(1)));
        assert_eq!(paths.parent(path(1)), None);
        assert_eq!(paths.parent(path(4)), None);
        assert!(paths.with_inner(path(1)).eq([path(1), path(2), path(3)]));
        assert!(paths.with_inner(path(2)).eq([path(2), path(3)]));
        assert!(paths.with_inner(path(3)).eq([path(3)]));
        assert!(paths.with_inner(path(4)).eq([path(4)]));
        assert!(paths.holds(path(1), path(3)));
        assert!(paths.holds(path(3), path(3)));
        assert!(!paths.holds(path(2), path(1)));
        assert!(!paths.holds(path(1), path(4)));
    }
}
