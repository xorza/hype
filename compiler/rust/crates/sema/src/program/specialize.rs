//! A function that reflects, checked for the arguments of each instance: its body asks what a
//! type parameter is, so there is no one body of it, as Zig checks a generic function
//! ([Generic Data Structures](https://ziglang.org/documentation/master/#Generic-Data-Structures)).

use alloc::vec::Vec;
use core::ops::Range;

use collections::index;
use syntax::{Node, NodeId, TokenId};

use crate::check::Checker;
use crate::program::Program;
use crate::program::def::{DefId, Parent};
use crate::program::instance::{Instance, InstanceId};
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::ty::{Arg, ArgsId, TyId};

/// The errors found in the body of one instance: a run of the program's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstanceErrors {
    pub(crate) errors: Range<usize>,
    pub(crate) instance: InstanceId,
}

impl Program {
    /// Whether the body of `def`, a function or a constant, asks what a generic parameter in its
    /// scope is: it reads one's `name`, `fields` or another reflection of it, or computes something
    /// of it as the program is compiled. Such a body is checked for each instance.
    pub(crate) fn reflects(&self, def: DefId) -> bool {
        if self.generics[def].is_empty() {
            return false;
        }
        let file = self.def_file(def);
        let (ast, text) = (&self.asts[file], self.files[file].text());
        let (Node::Fn {
            body: Some(body), ..
        }
        | Node::ComptimeLet { value: body, .. }
        | Node::FieldDecl {
            default: Some(body),
            ..
        }) = ast.node(self.defs[def].node)
        else {
            return false;
        };
        let params = self.generics[def].clone();
        let params =
            &self.generic_params[index::to_usize(params.start)..index::to_usize(params.end)];
        let has_self = self.defs[def].parent != Parent::Module;
        let is_param = |name: &str| {
            has_self && name == "Self"
                || params.iter().any(|param| self.symbols[param.name] == *name)
        };
        let names_param = |node: NodeId| {
            let (first, last) = ast.token_range(node);
            (first.index()..=last.index())
                .any(|token| is_param(ast.tokens().text(text, TokenId::new(token))))
        };
        let mut open = Vec::from([body]);
        while let Some(node) = open.pop() {
            match ast.node(node) {
                // `T.name()` calls a function the bounds of `T` give it, but for the two that
                // read its markers where no bound has one so named.
                Node::Call { callee, args }
                    if let Node::Field { base, name } = ast.node(callee) =>
                {
                    let name = ast.tokens().text(text, name);
                    if ast.node(base) == Node::Name
                        && is_param(ast.tokens().text(text, ast.token_range(base).0))
                        && Reflected::MARKER_READS.contains(&name)
                        && !self.is_bound_function(def, name)
                    {
                        return true;
                    }
                    open.push(base);
                    open.extend_from_slice(ast.list(args));
                    continue;
                }
                Node::Field { base, name } => {
                    let of = ast.token_range(base).0;
                    if ast.node(base) == Node::Name
                        && is_param(ast.tokens().text(text, of))
                        && Reflected::OF_TYPE.contains(&ast.tokens().text(text, name))
                    {
                        return true;
                    }
                }
                Node::ComptimeLet { .. } if names_param(node) => return true,
                Node::Comptime { inner } => {
                    if let Node::For { iterable, .. } = ast.node(inner)
                        && names_param(iterable)
                    {
                        return true;
                    }
                    if let Node::Match { scrutinees, arms } = ast.node(inner) {
                        let is_picked_by = |&arm: &NodeId| match ast.node(arm) {
                            Node::Arm { guard, .. } => guard.is_some_and(names_param),
                            _ => false,
                        };
                        if ast.list(scrutinees).iter().any(|&value| names_param(value))
                            || ast.list(arms).iter().any(is_picked_by)
                        {
                            return true;
                        }
                    }
                    let mut branches = inner;
                    while let Node::If {
                        condition,
                        otherwise,
                        ..
                    } = ast.node(branches)
                    {
                        if names_param(condition) {
                            return true;
                        }
                        let Some(otherwise) = otherwise else { break };
                        branches = otherwise;
                    }
                }
                _ => {}
            }
            ast.children(node, &mut open);
        }
        false
    }

    /// Whether a trait among the bounds of the function `def` has a function `name`.
    fn is_bound_function(&self, def: DefId, name: &str) -> bool {
        let bounds = self.bounds_of(def);
        self.symbols.get(name).is_some_and(|name| {
            bounds
                .iter()
                .any(|bound| self.trait_items.contains_key(&(bound.trait_ref.def, name)))
        })
    }

    /// The instance `def` is the body of, or a comptime value in it, where it is one of a
    /// function that reflects.
    pub(crate) fn specialized(&self, def: DefId) -> Option<Instance> {
        let &instance = self.specialized.get(&def)?;
        Some(self.instances[instance])
    }

    /// The type whose fields the body `def` sees as another module does, and that module: a
    /// trait's default, checked for the type of an impl, sees those of `Self` as the impl does.
    pub(crate) fn sees_as_impl(&self, def: DefId) -> Option<(TyId, ModuleId)> {
        let Instance { def, args } = self.specialized(def)?;
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            return None;
        };
        let header = &self.types.args[args][..self.generics[trait_def].len()];
        let Arg::Ty(ty) = header[0] else {
            unreachable!("a trait's first parameter is its type, `Self`");
        };
        let (block, _) = self.match_impl(trait_def, header)?;
        Some((ty, self.impls[block].module))
    }

    /// The signature of `def` with the arguments `args` put in, or the error it is.
    pub(crate) fn signature_with(
        &mut self,
        def: DefId,
        args: ArgsId,
    ) -> Result<Signature, Reported> {
        let Lazy::Done(signature) = self.signatures[def] else {
            unreachable!("the signatures are read before an instance is made");
        };
        let signature = signature?;
        Ok(Signature {
            params: self.subst_tys(signature.params, args, None),
            ret: self.subst(signature.ret, args),
            ..signature
        })
    }

    /// Checks the body of `instance`, of a function that reflects, as that of a function with no
    /// generic parameters, a definition of its own. What is wrong with it is told to be so in
    /// the instance.
    pub(crate) fn specialize(&mut self, instance: InstanceId) -> Result<(), Reported> {
        let Instance { def, args } = self.instances[instance];
        let signature = self.signature_with(def, args)?;
        let start = self.errors.len();
        let specialized = self.push_def(self.defs[def]);
        let row = self.generics.push(0..0);
        debug_assert_eq!(row, specialized);
        let row = self.bounds.push(0..0);
        debug_assert_eq!(row, specialized);
        self.signatures[specialized] = Lazy::Done(Ok(signature));
        self.specialized.insert(specialized, instance);
        self.specializations.insert(instance, specialized);
        if let Some(&Instance { def, args: given }) = self.trait_fns.get(&def) {
            let args = self.subst_args(given, args);
            self.trait_fns.insert(specialized, Instance { def, args });
        }
        Checker::check_body(self, specialized);
        if self.errors.len() > start {
            self.instance_errors.push(InstanceErrors {
                errors: start..self.errors.len(),
                instance,
            });
        }
        if self.mirs.contains_key(&instance) {
            Ok(())
        } else {
            self.assert_reported();
            Err(Reported(()))
        }
    }
}
