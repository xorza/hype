use alloc::vec::Vec;

use hype_collections::{Interner, index};

use hype_syntax::IntType;

use crate::program::reported::Reported;
use crate::program::ty::{InferVar, TyId, TyKind, VarKind};
use crate::value::{Value, ValueId};

/// The types of one body's number literals and generic arguments that nothing has stated
/// yet, and the values of its generic arguments. Each is a variable that is free, or bound
/// to a type or a value, which may be another variable.
#[derive(Debug, Default)]
pub(super) struct InferTable {
    /// What each variable is bound to, by its index.
    vars: Vec<Option<TyId>>,
    /// What each value variable is bound to, by its index: the error where nothing stated
    /// it, which is reported.
    values: Vec<Option<Result<ValueId, Reported>>>,
}

impl InferTable {
    pub(super) fn clear(&mut self) {
        self.vars.clear();
        self.values.clear();
    }

    /// A new free value variable of the integer type `ty`, as a value.
    pub(super) fn fresh_value(&mut self, ty: IntType, values: &mut Interner<Value>) -> ValueId {
        let index = index::from_usize(self.values.len());
        self.values.push(None);
        values.intern(Value::Infer { index, ty })
    }

    /// The value `value` stands for now: itself, what its variable is bound to, followed
    /// to the end, or the error.
    pub(super) fn resolve_value(
        &self,
        values: &Interner<Value>,
        value: ValueId,
    ) -> Result<ValueId, Reported> {
        let mut end = value;
        // Each step is to a variable bound later than the one before, so it ends.
        while let Value::Infer { index, .. } = values[end]
            && let Some(next) = self.values[index::to_usize(index)]
        {
            end = next?;
        }
        Ok(end)
    }

    /// Binds a free value variable, at `index`, to a value that is not itself.
    pub(super) fn bind_value(&mut self, index: u32, to: Result<ValueId, Reported>) {
        let slot = &mut self.values[index::to_usize(index)];
        debug_assert!(slot.is_none());
        *slot = Some(to);
    }

    /// A new free variable, as a type.
    pub(super) fn fresh(&mut self, kind: VarKind, types: &mut Interner<TyKind>) -> TyId {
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
    use hype_syntax::FloatType;

    use super::*;

    #[test]
    fn a_variable_stands_for_what_it_is_bound_to() {
        let mut types = Interner::new();
        let mut table = InferTable::default();
        let usize = types.intern(TyKind::Int(IntType::Usize));
        let a = table.fresh(VarKind::Int, &mut types);
        let b = table.fresh(VarKind::Int, &mut types);
        let c = table.fresh(VarKind::Float, &mut types);
        assert_ne!(a, b);
        // Free, each is itself; a type that is no variable always is.
        assert_eq!(table.resolve(&types, a), a);
        assert_eq!(table.resolve(&types, usize), usize);

        let var = |types: &Interner<TyKind>, ty: TyId| match types[ty] {
            TyKind::Infer(var) => var,
            other => panic!("{other:?} is no variable"),
        };
        assert_eq!(var(&types, a).kind, VarKind::Int);
        assert_eq!(var(&types, c).kind, VarKind::Float);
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
        assert_eq!(table.fresh(VarKind::Int, &mut types), a);
        assert_eq!(table.resolve(&types, a), a);
    }
}
