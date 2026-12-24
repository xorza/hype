//! Which modules see an item, a field or a function.

use syntax::Visibility;

use crate::program::Program;
use crate::program::def::{Def, DefId};
use crate::program::impl_block::{Owner, OwnerRef};
use crate::program::module::ModuleId;
use crate::program::package::{PackageId, PathId};
use crate::program::ty::{Arg, ArgsId, DynTy, TyId, TyKind};

/// The modules that see something, from the fewest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Audience {
    /// The one that declares it, and what a body states of its own.
    Module,
    /// The module at this path of the package, and every one under it.
    Under(PathId),
    Package,
    Everyone,
}

impl Program {
    /// Who sees what `module` declares with `visibility`.
    pub(crate) fn audience(&self, module: ModuleId, visibility: Visibility) -> Audience {
        match visibility {
            Visibility::Private => Audience::Module,
            Visibility::Parent => Audience::Under(self.modules[module].parent),
            Visibility::Package => Audience::Package,
            Visibility::Exported => Audience::Everyone,
        }
    }

    pub(crate) fn audience_of(&self, def: DefId) -> Audience {
        let Def {
            module, visibility, ..
        } = self.defs[def];
        self.audience(module, visibility)
    }

    /// Whether code of `from` names what `module` declares with `visibility`.
    pub(crate) fn sees(&self, from: ModuleId, module: ModuleId, visibility: Visibility) -> bool {
        let is_in_package = self.modules[from].package == self.modules[module].package;
        match self.audience(module, visibility) {
            Audience::Module => from == module,
            Audience::Under(path) => is_in_package && self.is_under(self.modules[from].path, path),
            Audience::Package => is_in_package,
            Audience::Everyone => true,
        }
    }

    /// Who sees what both `a` and `b` see, two of one package.
    pub(crate) fn both(&self, a: Audience, b: Audience) -> Audience {
        if self.is_seen_by(a, b) { b } else { a }
    }

    /// Leaves in `audience` who sees every type `ty` is written with too, in `package`.
    fn narrow(&self, ty: TyId, package: PackageId, audience: &mut Audience) {
        if let TyKind::Adt { def, .. } | TyKind::Dyn(DynTy { def, .. }) = self.types[ty] {
            *audience = self.with_def(*audience, def, package);
        }
        self.types.any_part(ty, |part| {
            if let Arg::Ty(ty) = part {
                self.narrow(ty, package, audience);
            }
            false
        });
    }

    /// Who sees `def`, a function or a constant: one of a type or of an effect, where it, its owner
    /// and each type that its block's header writes are seen. A built-in type is seen everywhere, and a
    /// trait's items where it is.
    pub(crate) fn audience_of_member(&self, def: DefId) -> Audience {
        let declared = self.audience_of(def);
        let Some(OwnerRef { owner, args }) = self.owner_ref(def) else {
            return declared;
        };
        let package = self.modules[self.defs[def].module].package;
        let audience = match owner {
            Owner::Adt(owner) | Owner::Effect(owner) => self.with_def(declared, owner, package),
            Owner::Builtin(_)
            | Owner::Integer
            | Owner::Str
            | Owner::Slice
            | Owner::Array
            | Owner::Ptr(_) => declared,
        };
        self.with_args(audience, args, package)
    }

    /// Who of `audience` sees every type that `args` are written with too.
    pub(crate) fn with_args(
        &self,
        mut audience: Audience,
        args: ArgsId,
        package: PackageId,
    ) -> Audience {
        for &arg in &self.types.args[args] {
            if let Arg::Ty(ty) = arg {
                self.narrow(ty, package, &mut audience);
            }
        }
        audience
    }

    /// Who of `audience` sees `def` too. One of another package than `package` is seen by everyone:
    /// no other is named there.
    pub(crate) fn with_def(&self, audience: Audience, def: DefId, package: PackageId) -> Audience {
        if self.modules[self.defs[def].module].package == package {
            self.both(audience, self.audience_of(def))
        } else {
            audience
        }
    }

    /// Whether all of `audience` sees what `seen` does, of the same package. What a module alone
    /// sees names whatever the module does.
    pub(crate) fn is_seen_by(&self, seen: Audience, audience: Audience) -> bool {
        match (seen, audience) {
            (_, Audience::Module) | (Audience::Everyone, _) => true,
            (Audience::Module, _) | (_, Audience::Everyone) => false,
            (Audience::Package, _) => true,
            (Audience::Under(_), Audience::Package) => false,
            (Audience::Under(seen), Audience::Under(path)) => self.is_under(path, seen),
        }
    }

    /// Whether `path` is `parent`, or is under it.
    fn is_under(&self, path: PathId, parent: PathId) -> bool {
        self.paths[path].starts_with(&self.paths[parent])
    }
}
