//! A function that reflects, checked for the arguments of each instance: its body asks what a
//! type parameter is, so there is no one body of it, as Zig checks a generic function
//! ([Generic Data Structures](https://ziglang.org/documentation/master/#Generic-Data-Structures)).

use alloc::vec::Vec;
use core::ops::Range;

use hype_collections::index;
use hype_syntax::{Node, NodeId, TokenId};

use crate::check::Checker;
use crate::program::Program;
use crate::program::def::{DefId, Parent};
use crate::program::error::SemaError;
use crate::program::instance::{Instance, InstanceId};
use crate::program::lazy::Lazy;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::ty::{Arg, ArgsId};

/// The errors found in the body of one instance: a run of the program's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstanceErrors {
    pub(crate) errors: Range<usize>,
    pub(crate) instance: InstanceId,
}

impl Program {
    /// Whether the body of the function `def` asks what a generic parameter in its scope is:
    /// it reads one's `name`, `fields` or another reflection of it, or computes something of it
    /// as the program is compiled. Such a body is checked for each instance.
    pub(crate) fn reflects(&self, def: DefId) -> bool {
        if self.generics[def].is_empty() {
            return false;
        }
        let file = self.def_file(def);
        let (ast, text) = (&self.asts[file], self.files[file].text());
        let Node::Fn {
            body: Some(body), ..
        } = ast.node(self.defs[def].node)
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
                Node::Comptime { inner } => match ast.node(inner) {
                    Node::If { condition, .. } if names_param(condition) => return true,
                    Node::For { iterable, .. } if names_param(iterable) => return true,
                    _ => {}
                },
                _ => {}
            }
            ast.children(node, &mut open);
        }
        false
    }

    /// Whether a trait among the bounds of the function `def` has a function `name`.
    fn is_bound_function(&self, def: DefId, name: &str) -> bool {
        let bounds = self.bounds[def].clone();
        let bounds = &self.predicates[index::to_usize(bounds.start)..index::to_usize(bounds.end)];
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

    /// The signature of `def` with the arguments `args` put in.
    pub(crate) fn signature_with(&mut self, def: DefId, args: ArgsId) -> Signature {
        let signature = self.signature(def);
        Signature {
            params: self.subst_tys(signature.params, args),
            ret: self.subst(signature.ret, args),
            ..signature
        }
    }

    /// Checks the body of `instance`, of a function that reflects, as that of a function with no
    /// generic parameters, a definition of its own. What is wrong with it is told to be so in
    /// the instance.
    pub(crate) fn specialize(&mut self, instance: InstanceId) -> Result<(), Reported> {
        let Instance { def, args } = self.instances[instance];
        let start = self.errors.len();
        if self.gives_reference(def, args) {
            let at = self.def_location(def);
            // What a closure gives of a `T` that is a reference would say nothing of how long
            // it lives, where the body sees the reference.
            self.errors.push(SemaError::Unsupported { at });
        }
        let specialized = self.push_def(self.defs[def]);
        let row = self.generics.push(0..0);
        debug_assert_eq!(row, specialized);
        let row = self.bounds.push(0..0);
        debug_assert_eq!(row, specialized);
        self.signatures[specialized] = Lazy::Done(Ok(self.signature_with(def, args)));
        self.specialized.insert(specialized, instance);
        self.specializations.insert(instance, specialized);
        if self.errors.len() == start {
            Checker::check_body(self, specialized);
        } else {
            self.bodies[specialized] = Lazy::Done(Err(Reported(())));
        }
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

    /// Whether a parameter of `def` is a `fn` whose result holds a type parameter that is a
    /// reference, or holds one, in `args`.
    fn gives_reference(&self, def: DefId, args: ArgsId) -> bool {
        self.ty_lists[self.signature(def).params]
            .iter()
            .any(|&param| {
                let mut found = false;
                self.params_given(param, &mut |nth| {
                    let arg = self.args[args][index::to_usize(nth)];
                    found |= matches!(arg, Arg::Ty(ty) if self.region_count(ty) > 0);
                });
                found
            })
    }
}
