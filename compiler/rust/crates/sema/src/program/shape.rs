//! What a struct whose body reflects, as `Columns[T]`, is made of for one list of arguments: its
//! members say which fields it has only once they are known.

use alloc::vec::Vec;
use core::ops::Range;

use collections::index;

use crate::program::Program;
use crate::program::assoc_regions::OfRegion;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::instance_error::InstanceError;
use crate::program::instance::Instance;
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::specialize::InstanceErrors;
use crate::program::ty::{TyId, TyKind};
use crate::resolve::Resolver;

/// The fields of one type of a derived struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shape {
    /// The definition that has them, a struct with no generic parameters.
    pub(crate) def: DefId,
    pub(crate) regions: ShapeRegions,
}

/// What each region of each field of a shape is of, by their positions among the type's: `of_field`
/// holds where each field's end, one field's after another's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShapeRegions {
    pub(crate) positions: Vec<OfRegion<u32>>,
    pub(crate) of_field: Vec<u32>,
}

impl ShapeRegions {
    /// Those of the field at the position `field`.
    pub(crate) fn field(&self, field: u32) -> &[OfRegion<u32>] {
        let field = index::to_usize(field);
        let start = field
            .checked_sub(1)
            .map_or(0, |before| self.of_field[before]);
        &self.positions[index::to_usize(start)..index::to_usize(self.of_field[field])]
    }
}

impl Program {
    /// Whether `def` has the fields of `ty`, a type of a derived struct.
    pub(crate) fn is_shape_of(&self, def: DefId, ty: TyId) -> bool {
        self.shapes.get(&ty).is_some_and(|shape| shape.def == def)
    }

    /// The definition that has the fields of `ty`, a derived struct with every argument known:
    /// read the first time, once every declaration is. An error where the struct or a member of
    /// it is wrong for these arguments, which is reported.
    pub(crate) fn shape(&mut self, ty: TyId) -> Result<DefId, Reported> {
        debug_assert!(self.is_concrete(ty));
        let TyKind::Adt { def, args } = self.types[ty] else {
            unreachable!("a derived struct is a struct");
        };
        if let Some(&Shape { def: shape, .. }) = self.shapes.get(&ty) {
            return match &self.struct_fields[shape] {
                Lazy::Done(fields) => fields.clone().map(|_| shape),
                Lazy::Running | Lazy::Pending => {
                    let at = self.def_location(def);
                    Err(self.report(SemaError::Instance(InstanceError::ShapeCycle { ty, at })))
                }
            };
        }
        self.settle_fields(def);
        // One that holds itself has a field that is an error, and would have no end.
        let declared = self.adt_fields(def).ok_or(Reported(()))?;
        if self
            .fields(declared)
            .iter()
            .any(|field| self.types[field.ty] == TyKind::Error)
        {
            return Err(Reported(()));
        }
        assert!(
            self.are_structs_read,
            "a member's condition is computed once every struct is read"
        );
        let shape = self.push_def(self.defs[def]);
        let row = self.generics.push(0..0);
        debug_assert_eq!(row, shape);
        let row = self.bounds.push(0..0);
        debug_assert_eq!(row, shape);
        let instance = self.instances.intern(Instance { def, args });
        self.specialized.insert(shape, instance);
        self.struct_fields[shape] = Lazy::Running;
        let regions = ShapeRegions::default();
        self.shapes.insert(
            ty,
            Shape {
                def: shape,
                regions,
            },
        );
        let start = self.errors.len();
        let module = self.defs[def].module;
        let read = Resolver::new(self, module).shape(ty, shape);
        let fields = read.map(|(fields, regions)| {
            self.shapes.insert(
                ty,
                Shape {
                    def: shape,
                    regions,
                },
            );
            fields
        });
        if self.errors.len() > start {
            self.instance_errors.push(InstanceErrors {
                errors: start..self.errors.len(),
                instance,
            });
        }
        self.struct_fields[shape] = Lazy::Done(fields.clone());
        fields.map(|_| shape)
    }

    /// The fields of `ty`, a struct or an enum, and the arguments to put in their types: a
    /// derived struct's have them put in. `None` where they are an error, or which they are is
    /// not known.
    pub(super) fn held_fields(&mut self, ty: TyId) -> Option<Range<u32>> {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a field is a struct's or an enum's");
        };
        if !self.is_derived(def) {
            self.settle_fields(def);
            return self.adt_fields(def);
        }
        if !self.is_concrete(ty) {
            return None;
        }
        let shape = self.shape(ty).ok()?;
        self.adt_fields(shape)
    }

    /// Whether the members of the struct `def` say which fields it has by its arguments.
    pub(crate) fn is_derived(&self, def: DefId) -> bool {
        self.derived.contains(def)
    }
}
