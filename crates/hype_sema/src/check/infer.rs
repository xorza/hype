use alloc::vec::Vec;

use hype_collections::{Interner, index};

use crate::program::ty::{InferVar, LiteralKind, TyId, TyKind};

/// The types of one body's number literals that nothing has stated yet. Each is a variable
/// that is free, or bound to a type, which may be another variable.
#[derive(Debug, Default)]
pub(super) struct InferTable {
    /// What each variable is bound to, by its index.
    vars: Vec<Option<TyId>>,
}

impl InferTable {
    pub(super) fn clear(&mut self) {
        self.vars.clear();
    }

    /// A new free variable, as a type.
    pub(super) fn fresh(&mut self, kind: LiteralKind, types: &mut Interner<TyKind>) -> TyId {
        let index = index::from_usize(self.vars.len());
        self.vars.push(None);
        types.intern(TyKind::Infer(InferVar { kind, index }))
    }

    /// The type `ty` stands for now: itself, or what its variable is bound to, followed to
    /// the end. Every variable passed on the way is bound to that end, so the next walk is one
    /// step.
    pub(super) fn resolve(&mut self, types: &Interner<TyKind>, ty: TyId) -> TyId {
        let mut end = ty;
        while let TyKind::Infer(var) = types[end]
            && let Some(next) = self.vars[index::to_usize(var.index)]
        {
            end = next;
        }
        let mut at = ty;
        while at != end {
            let TyKind::Infer(var) = types[at] else {
                unreachable!("only a variable is bound");
            };
            at = self.vars[index::to_usize(var.index)]
                .replace(end)
                .expect("a variable on the way is bound");
        }
        end
    }

    /// Binds a free variable to a type that does not lead back to it.
    pub(super) fn bind(&mut self, var: InferVar, to: TyId) {
        let slot = &mut self.vars[index::to_usize(var.index)];
        debug_assert!(slot.is_none());
        *slot = Some(to);
    }
}

#[cfg(test)]
mod tests {
    use hype_syntax::{FloatType, IntType};

    use super::*;

    #[test]
    fn a_variable_stands_for_what_it_is_bound_to() {
        let mut types = Interner::new();
        let mut table = InferTable::default();
        let usize = types.intern(TyKind::Int(IntType::Usize));
        let a = table.fresh(LiteralKind::Int, &mut types);
        let b = table.fresh(LiteralKind::Int, &mut types);
        let c = table.fresh(LiteralKind::Float, &mut types);
        assert_ne!(a, b);
        // Free, each is itself; a type that is no variable always is.
        assert_eq!(table.resolve(&types, a), a);
        assert_eq!(table.resolve(&types, usize), usize);

        let var = |types: &Interner<TyKind>, ty: TyId| match types[ty] {
            TyKind::Infer(var) => var,
            other => panic!("{other:?} is no variable"),
        };
        assert_eq!(var(&types, a).kind, LiteralKind::Int);
        assert_eq!(var(&types, c).kind, LiteralKind::Float);
        // a -> b -> usize: both stand for `usize`, and `c` is untouched.
        table.bind(var(&types, a), b);
        assert_eq!(table.resolve(&types, a), b);
        table.bind(var(&types, b), usize);
        assert_eq!(table.resolve(&types, a), usize);
        assert_eq!(table.resolve(&types, b), usize);
        assert_eq!(table.resolve(&types, c), c);
        // The walk left `a` bound to the end itself.
        assert_eq!(table.vars[0], Some(usize));

        let f32 = types.intern(TyKind::Float(FloatType::F32));
        table.bind(var(&types, c), f32);
        assert_eq!(table.resolve(&types, c), f32);

        // A cleared table starts its variables over.
        table.clear();
        assert_eq!(table.fresh(LiteralKind::Int, &mut types), a);
        assert_eq!(table.resolve(&types, a), a);
    }
}
