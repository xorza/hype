//! The generic parameters a definition declares, and their marks.

use alloc::format;

use collections::index;
use syntax::{EffectForm, IntType, Linkage, Node, NodeId, NodeList, NumberType};

use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, Parent};
use crate::program::error::SemaError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::generic_param::{
    ExactParam, GenericKind, GenericParam, Held, ParamOrigin, TyDefault,
};
use crate::program::impl_block::{ImplBlock, ImplOf};
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::ty::{Closing, Marks, Sizing};
use crate::resolve::{ParamsOf, Resolver};

impl Resolver<'_> {
    /// Reads the generic parameters of every `impl` block and every definition, in their
    /// order: an item of a block or of a trait takes the block's or the trait's first, and a
    /// trait's first is `Self`. An impl `@derive` stands for takes its type's. Its types are
    /// read where it is named: a default's when first taken.
    pub(crate) fn generics(&mut self) {
        for block in self.program.impls.ids() {
            let ImplBlock { module, node, of } = self.program.impls[block];
            self.enter(module);
            let start = index::from_usize(self.program.generic_params.len());
            // A derived impl's are its type's, which are read below.
            if !matches!(
                of,
                ImplOf::Trait {
                    derived: Some(_),
                    ..
                }
            ) {
                let Node::Impl { generics, .. } = self.node(node) else {
                    unreachable!("a written block's node is its `impl`");
                };
                self.generic_list(generics, start, ParamsOf::Other);
            }
            let run = start..index::from_usize(self.program.generic_params.len());
            let row = self.program.impl_generics.push(run);
            debug_assert_eq!(row, block);
        }
        for def in self.program.defs.ids() {
            let Def {
                module,
                node,
                parent,
                ..
            } = self.program.defs[def];
            if let Parent::Struct(owner) = parent {
                let row = self
                    .program
                    .generics
                    .push(self.program.generics[owner].clone());
                debug_assert_eq!(row, def);
                continue;
            }
            self.enter(module);
            let start = index::from_usize(self.program.generic_params.len());
            let before = match parent {
                Parent::Module => 0..0,
                Parent::Impl(block) => self.program.impl_generics[block].clone(),
                Parent::Trait(owner) => self.program.generics[owner].clone(),
                Parent::Struct(_) => unreachable!("a default has its struct's own"),
                Parent::Body(_) => unreachable!("a closure has the parameters of its body"),
            };
            self.program
                .generic_params
                .extend_from_within(index::to_usize(before.start)..index::to_usize(before.end));
            let (list, of) = match self.node(node) {
                Node::Fn { generics, .. } => (generics, ParamsOf::Other),
                Node::Struct { generics, .. } | Node::Enum { generics, .. } => {
                    (generics, ParamsOf::Adt)
                }
                Node::Trait {
                    attributes,
                    generics,
                    ..
                } => {
                    let name = self.program.symbols.intern("Self");
                    let marks = self.trait_markers(attributes);
                    self.program.generic_params.push(GenericParam {
                        name,
                        kind: GenericKind::Ty {
                            default: None,
                            marks,
                        },
                        node,
                        origin: ParamOrigin::Written,
                        held: Held::default(),
                    });
                    (generics, ParamsOf::Other)
                }
                // The first of an effect is its `Self`, as a trait's.
                Node::Effect { attributes, .. } => {
                    for nth in 0..attributes.len() {
                        let attribute = self.nth(attributes, nth);
                        if !self.is_deprecated(attribute) {
                            self.refuse_marker(attribute);
                        }
                    }
                    let name = self.program.symbols.intern("Self");
                    self.program.generic_params.push(GenericParam {
                        name,
                        kind: GenericKind::Ty {
                            default: None,
                            marks: Marks::NONE,
                        },
                        node,
                        origin: ParamOrigin::Written,
                        held: Held::default(),
                    });
                    (NodeList::default(), ParamsOf::Other)
                }
                Node::AssocType { attributes, .. } if let Parent::Trait(_) = parent => {
                    self.assoc_markers(def, attributes);
                    (NodeList::default(), ParamsOf::Other)
                }
                _ => (NodeList::default(), ParamsOf::Other),
            };
            self.generic_list(list, start, of);
            if let Node::Fn {
                uses,
                linkage: Linkage::Own,
                ..
            }
            | Node::Test { uses, .. } = self.node(node)
            {
                self.effect_params(uses);
            }
            let run = start..index::from_usize(self.program.generic_params.len());
            let row = self.program.generics.push(run);
            debug_assert_eq!(row, def);
        }
        for block in self.program.impls.ids() {
            if let ImplOf::Trait {
                derived: Some(def), ..
            } = self.program.impls[block].of
            {
                let run = self.program.generics[def].clone();
                let start = index::from_usize(self.program.generic_params.len());
                self.program
                    .generic_params
                    .extend_from_within(index::to_usize(run.start)..index::to_usize(run.end));
                self.program.impl_generics[block] =
                    start..index::from_usize(self.program.generic_params.len());
            }
        }
    }

    /// Reads a list of generic parameters, the next of the run that starts at `start`, each
    /// pushed even where something is wrong with it, so each stays at the position its
    /// argument is written at.
    fn generic_list(&mut self, list: NodeList, start: u32, of: ParamsOf) {
        let mut first_default = None;
        for nth in 0..list.len() {
            let node = self.nth(list, nth);
            let (name, kind) = match self.node(node) {
                // Its bound is read with every definition's, once traits are.
                Node::TypeParam {
                    attributes,
                    name,
                    default,
                    ..
                } => {
                    let marks = self.param_markers(attributes, of);
                    let default = default.and_then(|default| match of {
                        ParamsOf::Adt => Some(TyDefault {
                            node: default,
                            ty: Lazy::Pending,
                        }),
                        ParamsOf::Other => {
                            let at = self.at(default);
                            self.error(SemaError::Resolve(ResolveError::DefaultRefused { at }));
                            None
                        }
                    });
                    (name, GenericKind::Ty { default, marks })
                }
                Node::ValueParam { name, ty } => {
                    (name, GenericKind::Value(self.value_param_ty(ty)))
                }
                _ => unreachable!("a tree with no error holds whole parameters"),
            };
            match (kind, first_default) {
                (
                    GenericKind::Ty {
                        default: Some(_), ..
                    },
                    None,
                ) => first_default = Some(node),
                (
                    GenericKind::Ty {
                        default: Some(_), ..
                    },
                    Some(_),
                ) => {}
                (_, Some(first)) => {
                    let (at, default) = (self.at(node), self.at(first));
                    self.error(SemaError::Resolve(ResolveError::DefaultNotLast {
                        at,
                        default,
                    }));
                }
                (_, None) => {}
            }
            let symbol = self.symbol(name);
            let run = index::to_usize(start)..self.program.generic_params.len();
            let first = self.program.generic_params[run]
                .iter()
                .find(|param| param.name == symbol)
                .map(|param| param.node);
            if self.declarable(name).is_ok()
                && let Some(first) = first
            {
                let (Node::TypeParam { name: first, .. } | Node::ValueParam { name: first, .. }) =
                    self.node(first)
                else {
                    unreachable!("a generic parameter's node is its declaration");
                };
                let (at, first) = (self.at_token(name), self.at_token(first));
                self.error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
            }
            self.program.generic_params.push(GenericParam {
                name: symbol,
                kind,
                node,
                origin: ParamOrigin::Written,
                held: Held::default(),
            });
        }
    }

    /// Pushes a generic parameter for each plain `E` of a function's `uses`: the type of the
    /// implementation the function is compiled for, which may be the pair of a `dyn`. They
    /// get the order of the effects with the bounds.
    fn effect_params(&mut self, uses: NodeList) {
        for nth in 0..uses.len() {
            let node = self.nth(uses, nth);
            let Node::UsedEffect {
                form: EffectForm::Plain,
                effect,
            } = self.node(node)
            else {
                continue;
            };
            // As a type prints, and no name a program writes.
            let name = format!("impl {}", self.token_text(self.last_token(effect)));
            let name = self.program.symbols.intern(&name);
            self.program.generic_params.push(GenericParam {
                name,
                kind: GenericKind::Ty {
                    default: None,
                    marks: Marks {
                        closing: Closing::Dropped,
                        sizing: Sizing::Unsized,
                    },
                },
                node,
                origin: ParamOrigin::Effect,
                held: Held::default(),
            });
        }
    }

    /// Reads the markers of a type parameter, the next of the program's: `@must_close` and
    /// `@unsized` are those it takes, and `@exact` where it is a struct's or an enum's.
    fn param_markers(&mut self, attributes: NodeList, of: ParamsOf) -> Marks {
        let mut marks = Marks::NONE;
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            if self.is_marker(attribute, "must_close") {
                marks.closing = Closing::MustClose;
            } else if self.is_marker(attribute, "unsized") {
                marks.sizing = Sizing::Unsized;
            } else if of == ParamsOf::Adt && self.is_marker(attribute, "exact") {
                let param = index::from_usize(self.program.generic_params.len());
                let at = self.at(attribute);
                self.exact_params.push(ExactParam { param, at });
            } else {
                self.refuse_marker(attribute);
            }
        }
        marks
    }

    /// Reads the markers of `def`, an associated type of a trait: it takes `@unsized` alone.
    fn assoc_markers(&mut self, def: DefId, attributes: NodeList) {
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            if self.is_marker(attribute, "unsized") {
                self.program.unsized_assocs.insert(def, ());
            } else {
                self.refuse_marker(attribute);
            }
        }
    }

    /// What a trait's markers say of its `Self`: a trait marked `@must_close` is implemented
    /// for a must-close type, and its default bodies never drop `Self`; one marked `@unsized`
    /// for a type of no size of its own, and they hold no `Self`. Its `@lang` and its
    /// `@deprecated` are read where items are declared.
    fn trait_markers(&mut self, attributes: NodeList) -> Marks {
        let mut marks = Marks::NONE;
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            if self.is_lang(attribute) || self.is_deprecated(attribute) {
                continue;
            }
            if self.is_marker(attribute, "must_close") {
                marks.closing = Closing::MustClose;
            } else if self.is_marker(attribute, "unsized") {
                marks.sizing = Sizing::Unsized;
            } else {
                self.refuse_marker(attribute);
            }
        }
        marks
    }

    /// The type of a value parameter, written at `node`: an integer type's name.
    fn value_param_ty(&mut self, node: NodeId) -> Result<IntType, Reported> {
        if self.node(node) == Node::Name
            && let Some(Builtin::Number(NumberType::Int(ty))) =
                Builtin::from_name(self.token_text(self.first_token(node)))
        {
            return Ok(ty);
        }
        let at = self.at(node);
        Err(self.error(SemaError::Resolve(ResolveError::ValueParamType { at })))
    }
}
