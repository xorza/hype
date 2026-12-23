//! What the declaration of a function states.

use alloc::vec::Vec;

use collections::{Id, index};
use syntax::{IntType, Mutability, Node, NodeId, Safety};

use crate::program::Program;
use crate::program::def::{DefId, DefKind, Parent};
use crate::program::error::{OperationWhy, SemaError};
use crate::program::generic_param::GenericKind;
use crate::program::hint::Hint;
use crate::program::impl_block::Owner;
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::{LangItem, LangTy};
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, ResultSource, Signature};
use crate::program::ty::{FnTy, ParamTy, PositionsId, ThreadMarks, TyId, TyKind, TysId};
use crate::resolve::borrowed_from::{FromOf, FromParams};
use crate::resolve::{Resolver, SelfOf};

impl Resolver<'_> {
    /// What the declaration of a function states, read once.
    pub(crate) fn signature(&mut self, def: DefId) -> Result<Signature, Reported> {
        if let Lazy::Done(signature) = self.program.signatures[def] {
            return signature;
        }
        let signature = self.away(|resolver| {
            resolver.enter_function(def);
            resolver.read_signature(def)
        });
        self.program.signatures[def] = Lazy::Done(signature);
        signature
    }

    fn read_signature(&mut self, def: DefId) -> Result<Signature, Reported> {
        let function = self.program.defs[def];
        // A function of a type is seen outside its module where it and the type both are
        // `pub`; one of a block for no struct states nothing.
        let self_of = self.self_of.transpose()?;
        let visibility = match self_of {
            Some(SelfOf::Type(Owner::Adt(owner))) => {
                Self::seen(function.visibility, self.program.defs[owner].visibility)
            }
            // A built-in type is seen everywhere, and a trait's items where it is.
            Some(
                SelfOf::Type(
                    Owner::Builtin(_) | Owner::Str | Owner::Slice | Owner::Array | Owner::Ptr(_),
                )
                | SelfOf::Impl(_)
                | SelfOf::Trait,
            )
            | None => function.visibility,
        };
        let self_ty = self_of.map(|of| self.self_of_ty(of));
        let Node::Fn {
            attributes,
            safety,
            params,
            variadic,
            ret,
            from,
            uses,
            body,
            ..
        } = self.node(function.node)
        else {
            unreachable!("a function's node is its declaration");
        };
        let mut unsupported = Ok(());
        // `@lang` and `@deprecated` are the collector's, and `@intrinsic` marks a function of the program's
        // own once.
        let mut is_intrinsic = false;
        let mut test = None;
        let mut hints: Vec<(Hint, NodeId)> = Vec::new();
        let file = self.program.modules[self.module].file;
        for nth in 0..attributes.len() {
            let marker = self.nth(attributes, nth);
            if self.is_lang(marker) || self.is_deprecated(marker) {
                continue;
            }
            if self.is_marker(marker, "intrinsic") && !is_intrinsic && function.kind == DefKind::Fn
            {
                is_intrinsic = true;
                continue;
            }
            if let Some(hint) = self.program.hint(file, marker) {
                if body.is_none() {
                    self.refuse_marker(marker);
                } else if let Some(&(_, first)) = hints.iter().find(|&&(of, _)| of == hint) {
                    let (at, first) = (self.at(marker), self.at(first));
                    self.error(SemaError::WrittenTwice { at, first });
                }
                hints.push((hint, marker));
                continue;
            }
            if self.is_marker(marker, "test") {
                let is_plain = function.parent == Parent::Module
                    && body.is_some()
                    && safety == Safety::Safe
                    && self.program.written_generic_count(def) == 0;
                if !is_plain {
                    self.refuse_marker(marker);
                } else if let Some(first) = test {
                    let (at, first) = (self.at(marker), self.at(first));
                    self.error(SemaError::WrittenTwice { at, first });
                } else {
                    test = Some(marker);
                    self.program.tests.push(def);
                }
                continue;
            }
            unsupported = self.own_marker(def, function.node, marker);
            if unsupported.is_err() {
                break;
            }
        }
        unsupported?;
        let effects = self.program.uses.get(&def).copied();
        let effects = effects.unwrap_or(Ok(Program::NO_EFFECTS));
        let operation_of = self.program.operation_of(def);
        if operation_of.is_some() && !uses.is_empty() {
            let at = self.at(self.nth(uses, 0));
            let why = OperationWhy::Uses;
            self.error(SemaError::OperationForm { why, at });
        }
        let mut receiver = Ok(false);
        self.tys.clear();
        let mut names = Vec::with_capacity(index::to_usize(params.len()));
        for nth in 0..params.len() {
            let Node::Param {
                name, ty: written, ..
            } = self.node(self.nth(params, nth))
            else {
                unreachable!("a tree with no error holds whole parameters");
            };
            let ty = self.ty(written, visibility);
            self.tys.push(ty);
            names.push(Some(name));
            let Some(self_ty) = self_ty.filter(|_| self.token_text(name) == "self") else {
                continue;
            };
            let at = if nth > 0 {
                Some(self.at_token(name))
            } else {
                (!self.is_receiver(ty, self_ty)).then(|| self.at(written))
            };
            receiver = match at {
                Some(at) => Err(self.error(SemaError::Receiver { at })),
                None => receiver.map(|_| true),
            };
        }
        let mut tys = self.tys.clone();
        let params = self.program.ty_lists.intern(&tys);
        let ret = match ret {
            Some(ret) => self.ty(ret, visibility),
            None => self.intern(TyKind::Unit),
        };
        let has_receiver = receiver?;
        // An operation's result refers to what its other parameters do, and to nothing of the
        // implementation, which the next operation may change.
        let by_rule = if operation_of.is_some() && has_receiver {
            let others = self.program.ty_lists.intern(&tys[1..]);
            let others = FnTy {
                params: others,
                ret,
                from: Program::NO_POSITIONS,
                given: Program::NO_POSITIONS,
                threads: ThreadMarks::NONE,
            };
            self.program.function_result_from(others, 1)
        } else {
            self.result_from(params, ret, self_of.filter(|_| has_receiver))
        };
        let effects = effects?;
        self.effect_params_of(def, effects, &mut tys);
        let passed: Vec<DefId> = self.program.passed_effects(effects).collect();
        let named = FromParams {
            names: &names,
            effects: &passed,
            tys: &tys,
            of: match self_of {
                _ if !has_receiver => FromOf::Function,
                _ if operation_of.is_some() => FromOf::Operation,
                Some(SelfOf::Trait | SelfOf::Impl(_)) => FromOf::Trait,
                _ => FromOf::Function,
            },
        };
        let named = self.named_sources(from, named, ret)?;
        let result_from = if from.is_empty() {
            by_rule
        } else {
            let sources = self.sources_of(named, &tys, has_receiver);
            self.beside_the_rule(from, sources, by_rule)?
        };
        let params = self.program.ty_lists.intern(&tys);
        let signature = Signature {
            params,
            ret,
            has_receiver,
            safety,
            arity: match variadic {
                Some(_) => Arity::Variadic,
                None => Arity::Fixed,
            },
            effects,
            from: named,
            result_from,
            given: Program::NO_POSITIONS,
        };
        if operation_of.is_some() && matches!(function.parent, Parent::Trait(_)) {
            self.operation_form(def, signature);
        }
        if is_intrinsic {
            self.intrinsic(def, self_of, self_ty, signature)?;
        }
        Ok(signature)
    }

    /// Reads which function the compiler supplies the function `def` marked `@intrinsic`
    /// is, declared in a module, `self_of` `None`, or in a block, whose type is `self_ty`:
    /// the one of its name, of the shape the compiler takes. None is a trait's or an impl's.
    pub(super) fn intrinsic(
        &mut self,
        def: DefId,
        self_of: Option<SelfOf>,
        self_ty: Option<TyId>,
        signature: Signature,
    ) -> Result<(), Reported> {
        let at = self.program.def_location(def);
        let name = self.program.name(def);
        let found = match self_of {
            None => Intrinsic::find(None, name),
            Some(SelfOf::Type(owner)) => Intrinsic::find(Some(owner), name),
            Some(SelfOf::Impl(_) | SelfOf::Trait) => None,
        };
        let Some(intrinsic) = found else {
            let reported = self.error(SemaError::UnknownIntrinsic { at });
            self.program.intrinsics.insert(def, Err(reported));
            return Err(reported);
        };
        self.program.intrinsics.insert(def, Ok(intrinsic));
        let usize_ty = self.intern(TyKind::Int(IntType::Usize));
        let isize_ty = self.intern(TyKind::Int(IntType::Isize));
        let bytes = self.bytes_ptr();
        let word_ptr = self.word_ptr();
        let word = self.program.pointee(word_ptr);
        let byte = self.program.pointee(bytes);
        let byte_slice = self.intern(TyKind::Slice(byte));
        let byte_slice = self.reference(Mutability::Shared, byte_slice);
        let text = self.intern(TyKind::Str);
        let text = self.reference(Mutability::Shared, text);
        let lent = self_ty.map(|ty| {
            [Mutability::Shared, Mutability::Mutable]
                .map(|mutability| self.reference(mutability, ty))
        });
        let program = &*self.program;
        let generics = program.generics[def].clone();
        let generics =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let is_ty = |nth: usize| {
            matches!(
                generics.get(nth).map(|param| param.kind),
                Some(GenericKind::Ty { default: None, .. })
            )
        };
        let params = &program.ty_lists[signature.params];
        let Signature {
            ret,
            has_receiver,
            safety,
            ..
        } = signature;
        let is_shape = match (intrinsic, self_ty) {
            (Intrinsic::Target, None) => {
                generics.is_empty()
                    && params.is_empty()
                    && safety == Safety::Safe
                    && self.is_lang_target(ret)
            }
            (Intrinsic::SizeOf | Intrinsic::AlignOf, None) => {
                generics.len() == 1
                    && is_ty(0)
                    && params.is_empty()
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::Add | Intrinsic::Sub, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty, usize_ty]
                    && ret == self_ty
                    && safety == Safety::Unsafe
            }
            // `*U` of the mutability of `self`, `U` the function's own parameter.
            (Intrinsic::Cast, Some(self_ty)) => {
                let is_cast = match (program.types[self_ty], program.types[ret]) {
                    (
                        TyKind::Ptr { mutability, .. },
                        TyKind::Ptr {
                            mutability: to,
                            pointee,
                        },
                    ) => {
                        mutability == to
                            && matches!(
                                program.types[pointee],
                                TyKind::Param(ParamTy { index: 1, .. })
                            )
                    }
                    _ => false,
                };
                generics.len() == 2
                    && is_ty(1)
                    && has_receiver
                    && *params == [self_ty]
                    && is_cast
                    && safety == Safety::Safe
            }
            (Intrinsic::CastMut, Some(self_ty)) => {
                let pointee = program.pointee(self_ty);
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty]
                    && program.types[ret]
                        == TyKind::Ptr {
                            mutability: Mutability::Mutable,
                            pointee,
                        }
                    && safety == Safety::Safe
            }
            (Intrinsic::Read, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty]
                    && ret == program.pointee(self_ty)
                    && safety == Safety::Unsafe
            }
            (Intrinsic::Write, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty, program.pointee(self_ty)]
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Unsafe
            }
            (
                Intrinsic::DropInPlace | Intrinsic::SizeOfValue | Intrinsic::AlignOfValue,
                Some(self_ty),
            ) => {
                let result = match intrinsic {
                    Intrinsic::DropInPlace => TyKind::Unit,
                    _ => TyKind::Int(IntType::Usize),
                };
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty]
                    && program.types[ret] == result
                    && safety == Safety::Unsafe
            }
            // Of `[T]`, whose block has its `T` alone, or of `Str`, whose block has none.
            (Intrinsic::Len, Some(self_ty)) => {
                generics.len() == usize::from(program.types[self_ty] != TyKind::Str)
                    && has_receiver
                    && lent.is_some_and(|[shared, _]| *params == [shared])
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::AsPtr | Intrinsic::AsMutPtr, Some(self_ty)) => {
                let mutability = match intrinsic {
                    Intrinsic::AsPtr => Mutability::Shared,
                    _ => Mutability::Mutable,
                };
                let elem = program.elem(self_ty);
                generics.len() == 1
                    && has_receiver
                    && lent.is_some_and(|[shared, mutable]| {
                        let this = match mutability {
                            Mutability::Shared => shared,
                            Mutability::Mutable => mutable,
                        };
                        *params == [this]
                    })
                    && program.types[ret]
                        == TyKind::Ptr {
                            mutability,
                            pointee: elem,
                        }
                    && safety == Safety::Safe
            }
            (Intrinsic::AsBytes, Some(_)) => {
                generics.is_empty()
                    && has_receiver
                    && *params == [text]
                    && ret == byte_slice
                    && safety == Safety::Safe
            }
            (Intrinsic::FromBytes, Some(_)) => {
                generics.is_empty()
                    && *params == [byte_slice]
                    && ret == text
                    && safety == Safety::Unsafe
            }
            // A pointer to the function's own parameter, and a reference of its mutability to
            // a slice of it.
            (Intrinsic::FromParts | Intrinsic::FromPartsMut, None) => {
                let expected = match intrinsic {
                    Intrinsic::FromParts => Mutability::Shared,
                    _ => Mutability::Mutable,
                };
                let is_slice_of = |elem: TyId| match program.types[ret] {
                    TyKind::Ref {
                        mutability,
                        pointee,
                    } => mutability == expected && program.types[pointee] == TyKind::Slice(elem),
                    _ => false,
                };
                generics.len() == 1
                    && is_ty(0)
                    && matches!(*params, [pointer, len] if len == usize_ty
                        && matches!(program.types[pointer], TyKind::Ptr { mutability, pointee }
                            if mutability == expected
                                && matches!(program.types[pointee], TyKind::Param(_))
                                && is_slice_of(pointee)))
                    && safety == Safety::Unsafe
            }
            (Intrinsic::OffsetFrom, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty, self_ty]
                    && ret == isize_ty
                    && safety == Safety::Unsafe
            }
            (Intrinsic::Address, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty]
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::FromAddress, None) => {
                let is_pointer = matches!(
                    program.types[ret],
                    TyKind::Ptr { mutability: Mutability::Mutable, pointee }
                        if matches!(program.types[pointee], TyKind::Param(ParamTy { index: 0, .. }))
                );
                generics.len() == 1
                    && is_ty(0)
                    && *params == [usize_ty]
                    && is_pointer
                    && safety == Safety::Safe
            }
            (Intrinsic::StartThread, None) => {
                generics.is_empty()
                    && *params == [word_ptr, bytes]
                    && program.types[ret] == TyKind::Bool
                    && safety == Safety::Unsafe
            }
            (Intrinsic::ThreadEntry, None) => {
                generics.is_empty()
                    && params.is_empty()
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::Syscall | Intrinsic::Clone | Intrinsic::CloneChild, None) => {
                generics.is_empty()
                    && *params == [usize_ty; 7]
                    && ret == isize_ty
                    && safety == Safety::Unsafe
            }
            (Intrinsic::AtomicLoad, None) => {
                generics.is_empty()
                    && *params == [word_ptr]
                    && ret == word
                    && safety == Safety::Unsafe
            }
            (Intrinsic::AtomicStore, None) => {
                generics.is_empty()
                    && *params == [word_ptr, word]
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Unsafe
            }
            (Intrinsic::AtomicCompareSwap, None) => {
                generics.is_empty()
                    && *params == [word_ptr, word, word]
                    && ret == word
                    && safety == Safety::Unsafe
            }
            (Intrinsic::Lock | Intrinsic::Unlock, None) => {
                generics.is_empty()
                    && *params == [word_ptr]
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Unsafe
            }
            (Intrinsic::HeapAlloc, None) => {
                generics.is_empty()
                    && *params == [usize_ty, usize_ty]
                    && program.is_option_of(ret, bytes)
                    && safety == Safety::Unsafe
            }
            (Intrinsic::HeapFree, None) => {
                generics.is_empty()
                    && *params == [bytes, usize_ty, usize_ty]
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Unsafe
            }
            (Intrinsic::StartData, None) => {
                generics.is_empty()
                    && params.is_empty()
                    && program.types[ret]
                        == TyKind::Ptr {
                            mutability: Mutability::Mutable,
                            pointee: usize_ty,
                        }
                    && safety == Safety::Unsafe
            }
            (Intrinsic::Panic, None) => {
                let fmt = LangTy::Item(LangItem::Fmt);
                // What writes the message is the library's too.
                program.lang.get(LangItem::PanicAt).is_some()
                    && generics.is_empty()
                    && matches!(*params, [message]
                        if program.is_lang_ty(LangItem::PanicAt, message, fmt))
                    && program.types[ret] == TyKind::Never
                    && safety == Safety::Safe
            }
            (Intrinsic::Assert, None) => {
                // What prints the sides of a comparison is the library's too.
                program.lang.get(LangItem::AssertFailedAt).is_some()
                    && generics.is_empty()
                    && matches!(*params, [holds] if program.types[holds] == TyKind::Bool)
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Safe
            }
            (Intrinsic::PanicText, None) => {
                let text = LangTy::Ref(Mutability::Shared, &LangTy::Str);
                generics.is_empty()
                    && matches!(*params, [param]
                        if program.is_lang_ty(LangItem::PanicAt, param, text))
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Safe
            }
            (
                Intrinsic::OutOfMemory
                | Intrinsic::Unreachable
                | Intrinsic::NotImplemented
                | Intrinsic::PanicEnd,
                None,
            ) => {
                generics.is_empty()
                    && params.is_empty()
                    && program.types[ret] == TyKind::Never
                    && safety == Safety::Safe
            }
            _ => unreachable!("an intrinsic is found where it is declared"),
        };
        if !is_shape {
            return Err(self.error(SemaError::IntrinsicShape { intrinsic, at }));
        }
        Ok(())
    }

    /// Whether a marker is the bare name `name`, as `@must_close`.
    pub(super) fn is_marker(&self, attribute: NodeId, name: &str) -> bool {
        let file = self.program.modules[self.module].file;
        self.program.bare_marker(file, attribute) == Some(name)
    }

    /// The parameters a function's result depends on, by `DESIGN.md`'s rules: a method's on
    /// `self`, or on what `self` refers to where its struct is a view; a function's on every
    /// reference parameter. A result that holds no reference depends on nothing, and one with
    /// nothing to depend on refers to the program's constant data. `method_of` is what the
    /// `Self` of a method is, which `self` is or refers to: a trait's method, and an impl's of
    /// one, depends on `self` alone, whatever type implements it.
    fn result_from(
        &mut self,
        params: TysId,
        ret: TyId,
        method_of: Option<SelfOf>,
    ) -> Id<[ResultSource]> {
        let Some(owner) = method_of else {
            let fn_ty = FnTy {
                params,
                ret,
                from: Program::NO_POSITIONS,
                given: Program::NO_POSITIONS,
                threads: ThreadMarks::NONE,
            };
            return self.program.function_result_from(fn_ty, 0);
        };
        let program = &*self.program;
        let mut sources = Vec::new();
        if program.region_count(ret) > 0 {
            let params = &program.ty_lists[params];
            let is_reference = |ty: TyId| matches!(program.types[ty], TyKind::Ref { .. });
            let region = match owner {
                SelfOf::Type(Owner::Adt(def)) => program.adt_regions.get(&def),
                SelfOf::Type(
                    Owner::Builtin(_) | Owner::Str | Owner::Slice | Owner::Array | Owner::Ptr(_),
                ) => None,
                SelfOf::Impl(_) | SelfOf::Trait => {
                    sources.push(if is_reference(params[0]) {
                        ResultSource::Borrow(0)
                    } else {
                        ResultSource::Inner(0)
                    });
                    return self.program.result_sources.intern(&sources);
                }
            };
            let is_view = region.is_some_and(|region| !region.holds_mut);
            if is_reference(params[0]) && !is_view {
                sources.push(ResultSource::Borrow(0));
            } else if region.is_some() {
                sources.push(ResultSource::Inner(0));
            }
        }
        self.program.result_sources.intern(&sources)
    }

    /// What a result borrows from by the parameters `named`, of the types `tys`: a reference's
    /// borrow, and of any other all it refers to.
    fn sources_of(
        &mut self,
        named: PositionsId,
        tys: &[TyId],
        has_receiver: bool,
    ) -> Id<[ResultSource]> {
        let program = &mut *self.program;
        let source = |&nth: &u32| match program.types[tys[index::to_usize(nth)]] {
            TyKind::Ref { .. } => ResultSource::Borrow(nth),
            _ if has_receiver && nth == 0 => ResultSource::Inner(nth),
            _ => ResultSource::Whole(nth),
        };
        let sources: Vec<ResultSource> = program.positions[named].iter().map(source).collect();
        program.result_sources.intern(&sources)
    }

    /// Whether a type is one a method's `self` has: `Self`, `self_ty`, or a reference to it.
    /// A type that is an error passes, as its error is reported.
    fn is_receiver(&self, ty: TyId, self_ty: TyId) -> bool {
        // `Self` is a reference itself in an impl for `&Vec2`.
        ty == self_ty
            || match self.program.types[ty] {
                TyKind::Ref { pointee, .. } => pointee == self_ty,
                TyKind::Error => true,
                _ => false,
            }
    }
}
