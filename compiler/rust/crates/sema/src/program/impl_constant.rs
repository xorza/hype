//! The constants of an `impl` block with parameters, `Grid[T].WIDE`: the body of one is checked
//! once, as a function's is, and computed for each list of arguments the program uses, as Rust does
//! what it calls an
//! [unevaluated constant](https://rustc-dev-guide.rust-lang.org/constants.html).

use crate::check::Checker;
use crate::mir::{Mir, Rvalue, Statement};
use crate::program::Program;
use crate::program::comptime_value::{Comptime, ComptimeOf, ComptimeValue, Constant, GlobalId};
use crate::program::def::DefId;
use crate::program::instance::{Instance, InstanceId};
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, Signature};
use crate::program::specialize::InstanceErrors;
use crate::program::ty::TyId;
use crate::resolve::Resolver;
use crate::value::ValueId;
use source::Location;
use syntax::Safety;

impl Program {
    /// What the body of a constant of the type `ty` is, as a function's.
    pub(crate) fn signature_of_constant(&mut self, ty: TyId) -> Signature {
        Signature {
            params: self.types.lists.intern(&[]),
            ret: ty,
            has_receiver: false,
            safety: Safety::Safe,
            arity: Arity::Fixed,
            effects: Self::NO_EFFECTS,
            result_from: Self::NO_SOURCES,
            given: Self::NO_POSITIONS,
        }
    }

    /// The type, in the parameters of its block, of the constant `def`, named at `at`: what it
    /// states, or else its value's, whose body is checked for it.
    pub(crate) fn constant_ty(&mut self, def: DefId, at: Location) -> Result<TyId, Reported> {
        if self.signatures[def] == Lazy::Pending {
            Resolver::new(self, self.defs[def].module).stated_constant(def);
        }
        if self.signatures[def] == Lazy::Pending {
            if self.bodies[def] == Lazy::Running {
                return Err(self.comptime_cycle(def, at));
            }
            Checker::check_body(self, def);
        }
        let Lazy::Done(signature) = self.signatures[def] else {
            unreachable!("the check of a constant's body finds its type");
        };
        signature.map(|signature| signature.ret)
    }

    /// What the constant that `instance` is of computes for its arguments, named at `at`.
    pub(crate) fn constant(
        &mut self,
        instance: InstanceId,
        at: Location,
    ) -> Result<Comptime, Reported> {
        let Instance { def, args } = self.instances[instance];
        self.computed(ComptimeOf::Instance(instance), at, |program| {
            let ty = program.constant_ty(def, at)?;
            if program.bodies[def] == Lazy::Running {
                return Err(program.comptime_cycle(def, at));
            }
            Checker::check_body(program, def);
            program.instantiate(instance)?;
            let ty = program.subst(ty, args);
            let start = program.errors.len();
            let done = Checker::compute(program, instance, ty);
            if done.is_err() {
                program.instance_errors.push(InstanceErrors {
                    errors: start..program.errors.len(),
                    instance,
                });
            }
            done
        })
    }

    /// Computes each constant that `mir`, the body of an instance of `def`, names, and puts its data in
    /// the name's place.
    pub(super) fn put_constants(&mut self, mir: &mut Mir, def: DefId) -> Result<(), Reported> {
        for nth in 0..mir.statements.len() {
            let Statement::Assign(
                dest,
                Rvalue::LendConstant {
                    def: constant,
                    args,
                },
            ) = mir.statements[nth]
            else {
                continue;
            };
            let at = self.node_location(self.def_file(def), mir.nodes[nth]);
            let instance = self.instances.intern(Instance {
                def: constant,
                args,
            });
            let Comptime { ty, value } = self.constant(instance, at)?;
            let global = match value {
                ComptimeValue::Global(global) => global,
                ComptimeValue::Value(value) => self.value_global(ty, value),
            };
            mir.statements[nth] = Statement::Assign(dest, Rvalue::Lend(global));
        }
        Ok(())
    }

    /// The data that holds `value`, of the type `ty`.
    fn value_global(&mut self, ty: TyId, value: ValueId) -> GlobalId {
        if let Some(&global) = self.value_globals.get(&value) {
            return global;
        }
        self.fill(ty);
        let size = self.layout(ty).expect("a value's type has a size").size;
        let mut data = Constant::zeroed(size);
        data.write_value(self, 0, self.types.values[value]);
        let global = self.push_global(None, ty, &data);
        self.value_globals.insert(value, global);
        global
    }
}
