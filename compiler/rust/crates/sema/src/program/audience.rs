//! Which modules see an item, a field or a function.

use syntax::Visibility;

use crate::program::Program;
use crate::program::def::{Def, DefId};
use crate::program::module::ModuleId;
use crate::program::package::PathId;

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
