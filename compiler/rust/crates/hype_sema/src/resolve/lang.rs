//! The items the compiler finds in a library, held to the shape it needs of each.

use alloc::vec::Vec;

use hype_collections::index;
use hype_source::Location;
use hype_syntax::{IntType, Mutability, NodeId, Safety, TokenId};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{DefId, DefKind};
use crate::program::error::{LangUse, SemaError};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::Owner;
use crate::program::lang::{LangItem, LangMarker, LangTy};
use crate::program::lang_operator::LangOperator;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::Resolver;

impl Resolver<'_> {
    /// The library's item `item`, taken at `at` as `by` says: an error where no package
    /// declares it.
    pub(crate) fn lang_def(
        &mut self,
        item: LangItem,
        by: LangUse,
        at: Location,
    ) -> Result<DefId, Reported> {
        match self.program.lang.get(item) {
            Some(def) => Ok(def),
            None => Err(self.error(SemaError::LangMissing { item, by, at })),
        }
    }

    /// Whether `def`, the struct marked as `item`, has the shape the compiler builds it by:
    /// its type parameters, and the fields `item` names in their order, each of its type.
    fn is_lang_struct(&self, item: LangItem, def: DefId) -> bool {
        let program = &*self.program;
        let Some(fields) = program.adt_fields(def) else {
            return false;
        };
        let generics = program.generics[def].clone();
        let params =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let fields = program.fields(fields);
        params.len() == item.params().len()
            && params
                .iter()
                .all(|param| matches!(param.kind, GenericKind::Ty { .. }))
            && fields.len() == item.fields().len()
            && fields.iter().zip(item.fields()).all(|(field, shape)| {
                program.symbols[field.name] == *shape.name
                    && program.is_lang_ty(item, field.ty, shape.ty)
            })
    }

    /// Whether the name at `token`, which no binding has, is `Some`, `None`, `Ok` or `Err`:
    /// a pattern that writes one matches the variant, as no binding is named so.
    pub(crate) fn is_lang_variant(&self, token: TokenId) -> bool {
        matches!(
            Builtin::from_name(self.token_text(token)),
            Some(Builtin::LangVariant(_))
        )
    }

    /// Reads the declaration of the library's `drop_in_place`, where it has one: whether it has
    /// decides where a table's functions stand, so it is known before the first body, which a
    /// `comptime` value may run while others are read.
    pub(crate) fn drop_in_place(&mut self) {
        let name = self.program.symbols.intern("drop_in_place");
        let owner = Owner::Ptr(Mutability::Mutable);
        if let Some(&def) = self.program.methods.get(&(owner, name)) {
            // An error in it is reported.
            let _reported = self.signature(def);
        }
    }

    /// Reports each lang item of another shape than the compiler's, once its variants are
    /// read. An error where one is, or is read with an error of its own: the compiler calls
    /// and builds each as it states it, so no body means anything beside such a library.
    pub(crate) fn lang_shapes(&mut self) -> Result<(), Reported> {
        const WORD: LangTy = LangTy::Pointer(&LangTy::Int(IntType::U64));
        const BYTES: LangTy = LangTy::Pointer(&LangTy::Int(IntType::U8));
        let items: Vec<_> = self.program.lang.iter().collect();
        let mut shapes = Ok(());
        for (item, def) in items {
            let is_shape = match item.kind() {
                DefKind::Trait => self.is_lang_trait(item, def),
                DefKind::Fn => self.signature(def).map(|signature| match item {
                    LangItem::BoxGet => self.is_box_get(Mutability::Shared, def, signature),
                    LangItem::BoxGetMut => self.is_box_get(Mutability::Mutable, def, signature),
                    LangItem::ShowPiece => {
                        const PIECE: LangTy = LangTy::Item(LangItem::Piece);
                        const OUT: LangTy = LangTy::Item(LangItem::Writer);
                        let params = [
                            LangTy::Ref(Mutability::Shared, &PIECE),
                            LangTy::Ref(Mutability::Mutable, &OUT),
                        ];
                        self.is_plain_fn(def, signature, &params, LangTy::Unit)
                    }
                    LangItem::PanicAt => {
                        let params = [
                            LangTy::Ref(Mutability::Shared, &LangTy::Str),
                            LangTy::Item(LangItem::Fmt),
                        ];
                        self.is_plain_fn(def, signature, &params, LangTy::Never)
                    }
                    LangItem::MainFailed => {
                        const SHOWN: LangTy = LangTy::Dyn(LangItem::Show);
                        let params = [LangTy::Ref(Mutability::Shared, &SHOWN)];
                        self.is_plain_fn(def, signature, &params, LangTy::Unit)
                    }
                    LangItem::AssertEqAt
                    | LangItem::AssertNeAt
                    | LangItem::AssertLtAt
                    | LangItem::AssertLeAt
                    | LangItem::AssertGtAt
                    | LangItem::AssertGeAt => self.is_assert_at(item, def, signature),
                    LangItem::IsTest => {
                        let params = [LangTy::Ref(Mutability::Shared, &LangTy::Str)];
                        self.is_plain_fn(def, signature, &params, LangTy::Bool)
                    }
                    LangItem::ParseNumber => self.is_parse_number(def, signature),
                    LangItem::NoTest => self.is_plain_fn(def, signature, &[], LangTy::Unit),
                    LangItem::RuntimePanic => {
                        let params = [LangTy::Ref(Mutability::Shared, &LangTy::Str)];
                        self.is_plain_fn(def, signature, &params, LangTy::Unit)
                    }
                    LangItem::RuntimeLock | LangItem::RuntimeUnlock => {
                        self.is_plain_fn(def, signature, &[WORD], LangTy::Unit)
                    }
                    LangItem::RuntimeStartThread => {
                        self.is_plain_fn(def, signature, &[WORD, BYTES], LangTy::Bool)
                    }
                    LangItem::RuntimeThread | LangItem::RuntimeChild => {
                        self.is_plain_fn(def, signature, &[BYTES], LangTy::Unit)
                    }
                    LangItem::RuntimePanicLock | LangItem::RuntimeStart => {
                        self.is_plain_fn(def, signature, &[], LangTy::Unit)
                    }
                    _ => self.is_runtime_typed(item, def, signature),
                }),
                DefKind::Struct => match self.program.adt_fields(def) {
                    Some(_) => Ok(self.is_lang_struct(item, def)),
                    None => Err(Reported(())),
                },
                _ => match self.enum_variants(def) {
                    Ok(_) => Ok(self.is_lang_enum(item, def)),
                    Err(reported) => Err(reported),
                },
            };
            match is_shape {
                Ok(true) => {}
                Ok(false) => {
                    let at = self.program.def_location(def);
                    shapes = Err(self.error(SemaError::LangShape { item, at }));
                }
                Err(reported) => shapes = Err(reported),
            }
        }
        // What a number is shown and read by, which has the traits with no impl.
        for (given, needed, by) in [
            (LangItem::Show, LangItem::ShowPiece, LangUse::Show),
            (LangItem::Parse, LangItem::ParseError, LangUse::Parse),
            (LangItem::Parse, LangItem::ParseNumber, LangUse::Parse),
        ] {
            if let Some(given) = self.program.lang.get(given) {
                let at = self.program.def_location(given);
                if let Err(reported) = self.lang_def(needed, by, at) {
                    shapes = Err(reported);
                }
            }
        }
        shapes
    }

    /// Whether the trait `def` holds what the compiler calls of `item`, each as it is called,
    /// where no signature of those is in error. A marker trait holds nothing; another may
    /// hold more, which is the library's.
    fn is_lang_trait(&mut self, item: LangItem, def: DefId) -> Result<bool, Reported> {
        if self.program.generics[def].len() != 1 + item.params().len() {
            return Ok(false);
        }
        if item.items().is_empty() {
            let mut owners = self.program.trait_items.keys().map(|&(owner, _)| owner);
            return Ok(!owners.any(|owner| owner == def));
        }
        for declared in item.items() {
            let name = self.program.symbols.intern(declared.name);
            let Some(&found) = self.program.trait_items.get(&(def, name)) else {
                return Ok(false);
            };
            if self.program.defs[found].kind != declared.kind() {
                return Ok(false);
            }
            let Some(shape) = declared.signature else {
                continue;
            };
            // A function's own parameters, which a call does not state, are none.
            if self.program.generics[found].len() != self.program.generics[def].len() {
                return Ok(false);
            }
            let signature = self.signature(found)?;
            let program = &*self.program;
            let params = &program.ty_lists[signature.params];
            let is_typed = params.len() == shape.params.len()
                && params
                    .iter()
                    .zip(shape.params)
                    .all(|(&param, &(_, shape))| program.is_lang_ty(item, param, shape))
                && program.is_lang_ty(item, signature.ret, shape.ret);
            if !is_typed {
                return Ok(false);
            }
        }
        // A number has an operator's trait with no impl, which would state any other item.
        let program = &*self.program;
        let mut declared = program.trait_items.iter();
        Ok(!LangOperator::is_trait(item)
            || declared.all(|(&(owner, name), &found)| {
                owner != def
                    || program.has_default(found)
                    || item
                        .items()
                        .iter()
                        .any(|known| *known.name == program.symbols[name])
            }))
    }

    /// Whether `runtime_alloc` or `runtime_free`, `def`, of `signature`, is declared as an
    /// executable's heap calls it: of no generic parameter and safe, given a `*mut` to a
    /// struct of none first, and `runtime_free` the one `runtime_alloc` is given.
    fn is_runtime_typed(&mut self, item: LangItem, def: DefId, signature: Signature) -> bool {
        let usize_ty = self.intern(TyKind::Int(IntType::Usize));
        let bytes = self.bytes_ptr();
        let program = &*self.program;
        let params = &program.ty_lists[signature.params];
        let Some((&state, rest)) = params.split_first() else {
            return false;
        };
        let is_state = match program.types[state] {
            TyKind::Ptr {
                mutability: Mutability::Mutable,
                pointee,
            } => matches!(
                program.types[pointee],
                TyKind::Adt { def, args } if program.defs[def].kind == DefKind::Struct
                    && args == Program::NO_ARGS
            ),
            _ => false,
        };
        let is_ret = match item {
            LangItem::RuntimeAlloc => {
                *rest == [usize_ty, usize_ty] && program.is_option_of(signature.ret, bytes)
            }
            LangItem::RuntimeFree => {
                *rest == [bytes, usize_ty, usize_ty] && program.types[signature.ret] == TyKind::Unit
            }
            _ => unreachable!("the runtime's functions are these two"),
        };
        // `runtime_alloc`'s first parameter, where it is read without an error.
        let alloc = program.lang.get(LangItem::RuntimeAlloc);
        let is_shared = match alloc.filter(|_| item == LangItem::RuntimeFree) {
            Some(alloc) => match self.signature(alloc) {
                Ok(alloc) => self.program.ty_lists[alloc.params].first() == Some(&state),
                Err(Reported(())) => true,
            },
            None => true,
        };
        self.program.generics[def].is_empty()
            && signature.safety == Safety::Safe
            && is_state
            && is_ret
            && is_shared
    }

    /// Whether `box_get` or `box_get_mut`, `def`, of `signature`, is declared as the compiler
    /// calls it: safe, of a `Box`'s two parameters, given a reference of `mutability` to one
    /// and giving such a one to its value.
    fn is_box_get(&self, mutability: Mutability, def: DefId, signature: Signature) -> bool {
        let program = &*self.program;
        let Some(boxed) = program.lang.get(LangItem::Box) else {
            return false;
        };
        let lent = |ty| match program.types[ty] {
            TyKind::Ref {
                mutability: found,
                pointee,
            } if found == mutability => Some(pointee),
            _ => None,
        };
        let is_param =
            |ty: TyId, nth| matches!(program.types[ty], TyKind::Param(param) if param.index == nth);
        let &[param] = &program.ty_lists[signature.params] else {
            return false;
        };
        let is_of_box = lent(param).is_some_and(|ty| match program.types[ty] {
            TyKind::Adt { def, args } => {
                def == boxed
                    && matches!(program.args[args], [Arg::Ty(value), Arg::Ty(alloc)]
                        if is_param(value, 0) && is_param(alloc, 1))
            }
            _ => false,
        });
        program.generics[def].len() == 2
            && signature.safety == Safety::Safe
            && is_of_box
            && lent(signature.ret).is_some_and(|ty| is_param(ty, 0) && program.is_unsized(ty))
    }

    /// Whether `def`, of `signature`, is a safe function of one type that takes a text and two
    /// values of the type, and returns nothing. What it asks of the type is asked of whoever
    /// calls `assert_eq` or one like it, whose declaration is held to that.
    fn is_assert_at(&self, item: LangItem, def: DefId, signature: Signature) -> bool {
        let program = &*self.program;
        let is = |ty, shape| program.is_lang_ty(item, ty, shape);
        let text = LangTy::Ref(Mutability::Shared, &LangTy::Str);
        program.generics[def].len() == 1
            && signature.safety == Safety::Safe
            && matches!(program.ty_lists[signature.params], [place, left, right]
                if is(place, text) && is(left, LangTy::Param(0)) && right == left)
            && is(signature.ret, LangTy::Unit)
    }

    /// Whether `def`, of `signature`, is a safe function of one type that takes a text and
    /// gives a value of the type or a `ParseError`.
    fn is_parse_number(&self, def: DefId, signature: Signature) -> bool {
        const ERROR: LangTy = LangTy::Item(LangItem::ParseError);
        let program = &*self.program;
        let is = |ty, shape| program.is_lang_ty(LangItem::ParseNumber, ty, shape);
        program.generics[def].len() == 1
            && signature.safety == Safety::Safe
            && matches!(program.ty_lists[signature.params], [text]
                if is(text, LangTy::Ref(Mutability::Shared, &LangTy::Str)))
            && is(signature.ret, LangTy::Result(&LangTy::Param(0), &ERROR))
    }

    /// Whether `def`, of `signature`, is a safe function of no generic parameter that takes
    /// `params` and gives `ret`.
    fn is_plain_fn(
        &self,
        def: DefId,
        signature: Signature,
        params: &[LangTy],
        ret: LangTy,
    ) -> bool {
        let program = &*self.program;
        // It has no parameter a shape could name.
        let is = |ty, shape| program.is_lang_ty(LangItem::ShowPiece, ty, shape);
        let found = &program.ty_lists[signature.params];
        program.generics[def].is_empty()
            && signature.safety == Safety::Safe
            && found.len() == params.len()
            && found.iter().zip(params).all(|(&ty, &shape)| is(ty, shape))
            && is(signature.ret, ret)
    }

    /// `*mut u8`, which the heap gives and takes.
    pub(super) fn bytes_ptr(&mut self) -> TyId {
        let u8_ty = self.intern(TyKind::Int(IntType::U8));
        self.intern(TyKind::Ptr {
            mutability: Mutability::Mutable,
            pointee: u8_ty,
        })
    }

    /// `*mut u64`, which an atomic operation and a lock take.
    pub(super) fn word_ptr(&mut self) -> TyId {
        let word = self.intern(TyKind::Int(IntType::U64));
        self.intern(TyKind::Ptr {
            mutability: Mutability::Mutable,
            pointee: word,
        })
    }

    /// Whether the enum `def`, whose variants are read, has the shape of the lang item
    /// `item`.
    fn is_lang_enum(&self, item: LangItem, def: DefId) -> bool {
        let program = &*self.program;
        let generics = program.generics[def].clone();
        let params =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let variants = program.variants(def);
        params.len() == item.params().len()
            && params
                .iter()
                .all(|param| matches!(param.kind, GenericKind::Ty { .. }))
            && variants.len() == item.variants().len()
            && variants
                .iter()
                .zip(item.variants())
                .all(|(variant, shape)| {
                    let fields = program.fields(variant.fields.clone());
                    program.symbols[variant.name] == *shape.name
                        && fields.len() == shape.fields.len()
                        && fields.iter().zip(shape.fields).all(|(field, shape)| {
                            (shape.name.is_empty() || program.symbols[field.name] == *shape.name)
                                && program.is_lang_ty(item, field.ty, shape.ty)
                        })
                })
    }

    /// Whether `ty` is the lang item `Target`, of its shape, of fields of the shapes of
    /// `Arch` and `Os`: what the compiler builds `target()`'s answer of.
    pub(super) fn is_lang_target(&mut self, ty: TyId) -> bool {
        let Some(target) = self.program.lang.get(LangItem::Target) else {
            return false;
        };
        let is_target = self.program.types[ty]
            == TyKind::Adt {
                def: target,
                args: Program::NO_ARGS,
            };
        is_target
            && self.struct_fields(target).is_ok()
            && self.is_lang_struct(LangItem::Target, target)
            && [LangItem::Arch, LangItem::Os].into_iter().all(|item| {
                let def = self.program.lang.get(item);
                def.is_some_and(|def| {
                    self.enum_variants(def).is_ok() && self.is_lang_enum(item, def)
                })
            })
    }

    /// Whether a marker is `@deprecated`, which is read where what it stands on is declared.
    pub(super) fn is_deprecated(&self, attribute: NodeId) -> bool {
        self.program.is_deprecated(self.file, attribute)
    }

    /// Whether a marker is `@lang`, which the collector reads where items are declared.
    pub(super) fn is_lang(&self, attribute: NodeId) -> bool {
        let file = self.program.modules[self.module].file;
        let (ast, text) = (&self.program.asts[file], self.program.files[file].text());
        LangMarker::read(ast, text, attribute) != LangMarker::Other
    }
}
