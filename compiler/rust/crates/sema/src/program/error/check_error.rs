use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, Location};
use syntax::NumberType;

use crate::program::Program;
use crate::program::error::{FieldsOwner, note, text_at, told};
use crate::program::lang::LangItem;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};

/// What is wrong with an expression or a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckError {
    /// What stands after the `:` of a substitution, at `at`, and is no format.
    FormatForm {
        at: Location,
    },
    /// A format with a part a value of `ty` does not have. `at` is the format.
    FormatOf {
        part: FormatPart,
        ty: TyId,
        at: Location,
    },
    /// A name after a type and a dot, where a value is, that is none of a constant of the type.
    NoConstant {
        of: FieldsOwner,
        at: Location,
    },
    /// `at` is the method's name.
    NoMethod {
        of: FieldsOwner,
        at: Location,
    },
    /// A name that a pattern binds, at `at`, which starts with a capital, as those of types and
    /// variants do.
    BoundAsType {
        at: Location,
    },
    /// A field that holds a `fn`, called as a method is, of which the type has none. `at` is its
    /// name.
    FieldCalled {
        at: Location,
    },
    /// A function or a constant of an `impl` for other arguments of the type than those of `ty`: for
    /// `header`. `at` is its name.
    MethodOfOther {
        header: TyId,
        ty: TyId,
        at: Location,
        declared: Location,
    },
    /// A function of a type that takes no `self`, called on a value. `at` is its name.
    NoReceiver {
        at: Location,
        declared: Location,
    },
    Mismatch {
        expected: TyId,
        found: TyId,
        at: Location,
    },
    /// A call of a destructor by its name. `at` is the call.
    DestroyCalled {
        at: Location,
    },
    /// Fewer arguments than a variadic function's parameters.
    ArgumentCountLeast {
        least: u32,
        found: u32,
        at: Location,
    },
    /// An argument past `...` of a type a variadic function does not take.
    VariadicType {
        ty: TyId,
        at: Location,
    },
    /// A number literal with no suffix, in a place that states no type.
    LiteralWithoutType {
        at: Location,
    },
    LiteralOutOfRange {
        ty: NumberType,
        at: Location,
    },
    /// An operand of a type its operator does not take.
    Operand {
        ty: TyId,
        at: Location,
    },
    /// A closure of `found` parameters where its `fn` takes `expected`.
    ClosureParams {
        expected: u32,
        found: u32,
        at: Location,
    },
    /// A parameter of a closure that no `fn` type tells the type of, written without one.
    ClosureParamType {
        at: Location,
    },
    /// A closure's own type among what a `fn` takes or gives.
    ClosureInFn {
        at: Location,
    },
    /// `?` or `fail` in a closure whose result nothing states yet.
    ClosureResult {
        at: Location,
    },
    /// As `ClosureResult`, in a closure that no place takes as a `fn`.
    OwnClosureResult {
        at: Location,
    },
    /// An index of other than one position or one range.
    IndexArgs {
        at: Location,
    },
    /// An index of a value of the type `ty`, which is no array or slice.
    NotIndexable {
        ty: TyId,
        at: Location,
    },
    /// `[]` where no type states what its values are.
    EmptyArray {
        at: Location,
    },
    /// `at` is the field's name.
    NoField {
        of: FieldsOwner,
        name: Symbol,
        at: Location,
    },
    /// A struct, tuple or variant value or pattern that leaves a field out. `at` is the
    /// value or the pattern.
    MissingField {
        name: Symbol,
        at: Location,
    },
    /// `at` is where the field `name` is written again.
    SetTwice {
        name: Symbol,
        at: Location,
    },
    /// A value with no name in a struct, tuple or variant value, or a pattern with none in
    /// such a pattern.
    UnlabeledField {
        at: Location,
    },
    /// `form` written after a value of `ty`, which is no `Option` or `Result` it takes.
    NotFallible {
        form: FallibleForm,
        /// Whether it is the other of the two.
        is_other: bool,
        ty: TyId,
        at: Location,
    },
    /// The value a number type's `function` converts, of `ty`, which is no number.
    ConvertedNotNumber {
        function: NumberFunction,
        ty: TyId,
        at: Location,
    },
    /// What `char`'s function is given, of `ty`, which is no integer.
    CharNotOfInteger {
        ty: TyId,
        at: Location,
    },
    /// A `char` given to a function of a number type that is not `u32.from`.
    ConvertedChar {
        at: Location,
    },
    /// `wrapping_from` from or to `ty`, a float, which has no low bits to keep.
    WrappingFloat {
        ty: TyId,
        at: Location,
    },
    /// The value a `for` loop is given, of `ty`, which it goes through no way.
    NotIterable {
        ty: TyId,
        at: Location,
    },
    /// `fail` in a function or a closure that returns no `Result`.
    FailOutsideResult {
        at: Location,
    },
    /// `?` on a value of the library's `item`, in a function or a closure that returns none.
    TryReturn {
        item: LangItem,
        at: Location,
    },
    /// `catch _` on a `Result` whose error type, `ty`, is must-close.
    ErrorDropped {
        ty: TyId,
        at: Location,
    },
    /// An `Err(…)` written as what a function or a closure returns.
    ErrReturned {
        at: Location,
    },
    /// The name of the one field of a variant, whose value and pattern have none for it.
    LabeledVariant {
        at: Location,
    },
    /// A named value among a call's arguments.
    LabeledArgument {
        at: Location,
    },
    ArgumentCount {
        expected: u32,
        found: u32,
        at: Location,
    },
    UnusedResult {
        at: Location,
    },
    /// The fields of `ty`, a struct whose members say by its arguments which it has, asked at
    /// `at` where one is not known.
    FieldsUnknown {
        ty: TyId,
        at: Location,
    },
    /// A `break` or a `continue` outside every loop.
    OutsideLoop {
        at: Location,
    },
    /// A `return` in a `comptime` value that is no function's.
    OutsideFunction {
        at: Location,
    },
    /// A call of an `unsafe fn` outside an `unsafe` block.
    UnsafeCall {
        at: Location,
    },
    /// What a pointer points to, read or written outside an `unsafe` block. `at` is the `*`.
    UnsafeDeref {
        at: Location,
    },
    /// An `unsafe fn` given where a `fn` type is taken, which is called outside a block.
    UnsafeFnValue {
        at: Location,
    },
    /// `*mut x`, where a value is. `at` is all of it.
    PointerOf {
        at: Location,
    },
    /// A generic argument left out of an expression that nothing in its statement states:
    /// the parameter's `name`.
    CannotInfer {
        name: Symbol,
        at: Location,
    },
    /// A value read by what its type is, a method called on it or a field named, before
    /// anything in the body states that type.
    TypeNotKnown {
        at: Location,
    },
    /// `let Some(n) = value else other`, at the `else`: a reader takes it for the way out where the
    /// pattern does not match.
    ElseOfLet {
        at: Location,
    },
    /// A `return` with no value where `ret` holds a `()`, an `Option` or a `Result`.
    BareReturn {
        ret: TyId,
        at: Location,
    },
    /// `defer f()?`, at the `?`.
    DeferTry {
        at: Location,
    },
    /// `defer` of what is no call.
    DeferForm {
        at: Location,
    },
    /// A `break`, a `continue` or a `return` in a deferred call, which would leave it at
    /// the block's exit.
    JumpFromDefer {
        at: Location,
    },
}

impl CheckError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::FormatForm { at } => (
                String::from(
                    "a format is a width, `5`, the digits after a float's point, `.2`, both, \
                     `8.2`, or base 16, `x`, with a width before it or none; a number of it is at \
                     most 65535",
                ),
                at,
            ),
            Self::FormatOf { part, ty, at } => {
                let what = match part {
                    FormatPart::Width => "a width is for a number, a `bool`, a `char` and a text",
                    FormatPart::Precision => "digits after the point are for a float",
                    FormatPart::Hex => "`x` is for an integer",
                };
                (format!("{what}, and this is {}", program.ty_phrase(ty)), at)
            }
            Self::NoConstant { of, at } => (
                format!(
                    "{} has no `comptime` value `{}`",
                    of.phrase(program),
                    text_at(program, at)
                ),
                at,
            ),
            Self::NoMethod { of, at } => (
                format!(
                    "{} has no method `{}`",
                    of.phrase(program),
                    text_at(program, at)
                ),
                at,
            ),
            Self::BoundAsType { at } => (
                format!(
                    "a pattern binds `{0}` to any value: a variant is `.{0}`, and a name for a value \
                     starts with a small letter",
                    text_at(program, at)
                ),
                at,
            ),
            Self::FieldCalled { at } => {
                let name = text_at(program, at);
                (
                    format!("`{name}` is a field, which is called as `(value.{name})()`"),
                    at,
                )
            }
            Self::MethodOfOther {
                header,
                ty,
                at,
                declared,
            } => {
                notes = note("declared here", declared);
                let message = format!(
                    "`{}` is declared for `{}`, not for `{}`",
                    text_at(program, at),
                    program.ty_name(header),
                    program.ty_name(ty)
                );
                (message, at)
            }
            Self::NoReceiver { at, declared } => {
                notes = note("declared here", declared);
                let message = format!(
                    "`{}` takes no `self`: it is called on the type, and on no value",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::Mismatch {
                expected,
                found,
                at,
            } => {
                let found_ty = found;
                let mut phrases = [expected, found].map(|ty| program.ty_phrase(ty));
                // Two types that read the same name types of one name: their modules tell
                // them apart.
                if phrases[0] == phrases[1] {
                    phrases = [expected, found].map(|ty| format!("`{}`", program.ty_path(ty)));
                }
                let are_closures = [expected, found]
                    .iter()
                    .all(|&ty| matches!(program.types[ty], TyKind::Closure(_)));
                let [expected, found] = phrases;
                let text = if are_closures {
                    String::from(
                        "this closure is not the one the other values are, and each is of a type \
                         of its own: a place of the type `&fn` holds any",
                    )
                } else if expected == found {
                    // What parts them is not written: whose the regions of a `fn`'s result and of
                    // its parameters are.
                    format!(
                        "expected {expected}, found one that reads the same, of another `fn`: a \
                         reference that a `fn` type writes is of each call alone, and one that a \
                         type parameter stands for is the same at every call",
                    )
                } else {
                    let is_text = program.is_fmt(found_ty);
                    let made = if is_text {
                        ", whose text `String.from` makes"
                    } else {
                        ""
                    };
                    format!("expected {expected}, found {found}{made}")
                };
                (text, at)
            }
            Self::DestroyCalled { at } => (
                String::from(
                    "a destructor is not called by its name: it runs where the value ends, as at `.drop()`",
                ),
                at,
            ),
            Self::ArgumentCountLeast { least, found, at } => {
                let arguments = if least == 1 { "argument" } else { "arguments" };
                (
                    format!("expected at least {least} {arguments}, found {found}"),
                    at,
                )
            }
            Self::VariadicType { ty, at } => (
                format!(
                    "an argument past `...` is an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64`, a raw pointer, an `extern fn` or an `Option` of one, not {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::LiteralWithoutType { at } => (
                String::from(
                    "a number needs a type here: a suffix, as `5_i32`, or a place that states one",
                ),
                at,
            ),
            Self::LiteralOutOfRange { ty, at } => (format!("this number does not fit `{ty}`"), at),
            Self::Operand { ty, at } => (
                format!("this operator does not take {}", program.ty_phrase(ty)),
                at,
            ),
            Self::ClosureParams {
                expected,
                found,
                at,
            } => {
                let parameters = if found == 1 {
                    "parameter"
                } else {
                    "parameters"
                };
                (
                    format!(
                        "the closure takes {found} {parameters} where its `fn` takes {expected}"
                    ),
                    at,
                )
            }
            Self::ClosureParamType { at } => (
                String::from(
                    "nothing here states what the closure takes, so its parameter does, as \
                     `|x: i32|`",
                ),
                at,
            ),
            Self::ClosureInFn { at } => (
                String::from(
                    "a `fn` takes no closure and gives none, as each is of a type of its own: a \
                     `Box[fn]` holds any",
                ),
                at,
            ),
            Self::ClosureResult { at } => (
                String::from(
                    "this leaves the closure with an error or a `None`, and nothing states yet what \
                     the closure returns: the place that takes what its call gives does, as \
                     `let x: Result[i32, Error] = ...`",
                ),
                at,
            ),
            Self::OwnClosureResult { at } => (
                String::from(
                    "this leaves the closure with an error or a `None`, and nothing states what the \
                     closure returns: a function does, or a `fn` type where it is written, as \
                     `let f: &fn() -> Option[i32] = ...`",
                ),
                at,
            ),
            Self::IndexArgs { at } => (
                String::from(
                    "an array is indexed by one position, as `a[i]`, or one range, as `a[i..j]`",
                ),
                at,
            ),
            Self::NotIndexable { ty, at } => (
                format!(
                    "{} is no array or slice, and has no values to index",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::EmptyArray { at } => (
                String::from(
                    "nothing states the type of this array's values: state it, as \
                     `let a: Array[u8, 0] = []`",
                ),
                at,
            ),
            Self::NoField { of, name, at } => (
                format!(
                    "{} has no field `{}`",
                    of.phrase(program),
                    &program.symbols[name]
                ),
                at,
            ),
            Self::MissingField { name, at } => (
                format!("the field `{}` is missing", &program.symbols[name]),
                at,
            ),
            Self::SetTwice { name, at } => (
                format!("the field `{}` is written twice", &program.symbols[name]),
                at,
            ),
            Self::UnlabeledField { at } => (
                String::from(
                    "each field is written with its name, as `x: 0`, and `x:` is short for `x: x`",
                ),
                at,
            ),
            Self::NotFallible {
                form,
                is_other,
                ty,
                at,
            } => {
                let takes = match form {
                    FallibleForm::Try => "an `Option` or a `Result`",
                    FallibleForm::Else => "an `Option`",
                    FallibleForm::Catch => "a `Result`",
                };
                let instead = match form {
                    FallibleForm::Else if is_other => ", which `catch _ { ... }` takes",
                    FallibleForm::Catch if is_other => ", which `else` takes",
                    _ => "",
                };
                let message = format!(
                    "{} takes {takes}, and this is {}{instead}",
                    form.text(),
                    program.ty_phrase(ty)
                );
                (message, at)
            }
            Self::ConvertedNotNumber { function, ty, at } => (
                format!(
                    "{} converts a number, and this is {}",
                    function.text(),
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::CharNotOfInteger { ty, at } => (
                format!(
                    "a `char` is made of its number, an integer, and this is {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ConvertedChar { at } => (
                String::from("a `char` becomes a number by `u32.from` alone"),
                at,
            ),
            Self::WrappingFloat { ty, at } => (
                format!(
                    "`wrapping_from` keeps the low bits of an integer, and {} is a float",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::NotIterable { ty, at } => (
                format!(
                    "`for` takes a range of integers, a reference to an array or a slice, or a \
                     value whose type implements `Iterator` or `IntoIterator`, and this is {}",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::FailOutsideResult { at } => (
                String::from("`fail` returns an error, and what it leaves returns no `Result`"),
                at,
            ),
            Self::TryReturn { item, at } => {
                let message = match item {
                    LangItem::Result => {
                        "`?` on a `Result` returns its error, and what it leaves returns no `Result`"
                    }
                    _ => {
                        "`?` on an `Option` returns its `None`, and what it leaves returns no `Option`"
                    }
                };
                (String::from(message), at)
            }
            Self::ErrorDropped { ty, at } => (
                format!(
                    "`catch _` drops the error, and {} is must-close: `catch e` names it",
                    program.ty_phrase(ty)
                ),
                at,
            ),
            Self::ErrReturned { at } => (
                String::from("an error is returned by `fail`, as `fail e` in place of `Err(e)`"),
                at,
            ),
            Self::LabeledVariant { at } => (
                String::from("a variant of one field is written without its name, as `Some(x)`"),
                at,
            ),
            Self::LabeledArgument { at } => {
                (String::from("a call does not name its arguments"), at)
            }
            Self::ArgumentCount {
                expected,
                found,
                at,
            } => {
                let arguments = if expected == 1 {
                    "argument"
                } else {
                    "arguments"
                };
                (
                    format!("expected {expected} {arguments}, found {found}"),
                    at,
                )
            }
            Self::UnusedResult { at } => (
                String::from("this value is not used: `.drop()` discards it"),
                at,
            ),
            Self::FieldsUnknown { ty, at } => (
                format!(
                    "which fields `{}` has is known once each of its arguments is",
                    program.ty_name(ty)
                ),
                at,
            ),
            Self::OutsideLoop { at } => {
                (format!("`{}` is outside a loop", text_at(program, at)), at)
            }
            Self::OutsideFunction { at } => (String::from("`return` is outside a function"), at),
            Self::UnsafeCall { at } => (
                String::from("an `unsafe fn` is called in an `unsafe` block"),
                at,
            ),
            Self::UnsafeDeref { at } => (
                String::from("what a pointer points to is read and written in an `unsafe` block"),
                at,
            ),
            Self::UnsafeFnValue { at } => (
                String::from(
                    "an `unsafe fn` is no value of a `fn` type, which is called outside an \
                     `unsafe` block",
                ),
                at,
            ),
            Self::PointerOf { at } => (
                String::from(
                    "`*mut` writes a type: `&mut x` is taken where a `*mut T` is, and `*x` reads \
                     what `x` refers to",
                ),
                at,
            ),
            Self::CannotInfer { name, at } => (
                format!(
                    "nothing here states the argument of `{}`: a call states it in `[]`",
                    &program.symbols[name]
                ),
                at,
            ),
            Self::TypeNotKnown { at } => (
                String::from(
                    "nothing before this states its type: write it where the value is made",
                ),
                at,
            ),
            Self::ElseOfLet { at } => (
                String::from(
                    "this `else` is for the `None` of an `Option`, as `(x else y)`, and not for \
                     what the pattern does not match, which an `if … is` or a `match` tests for",
                ),
                at,
            ),
            Self::BareReturn { ret, at } => (
                format!(
                    "expected {}, found `()`: `return ()` gives one",
                    program.ty_phrase(ret)
                ),
                at,
            ),
            Self::DeferTry { at } => (
                String::from(
                    "`?` cannot leave a deferred call, which runs as its block ends: a call whose \
                     error is returned is made before",
                ),
                at,
            ),
            Self::DeferForm { at } => (String::from("`defer` takes a call"), at),
            Self::JumpFromDefer { at } => (
                format!("`{}` cannot leave a deferred call", text_at(program, at)),
                at,
            ),
        };
        told(message, location, notes)
    }
}

/// A part of a substitution's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatPart {
    Width,
    Precision,
    Hex,
}

/// A function of a number type or of `char` that converts a number, as `DESIGN.md`'s Numbers section
/// names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberFunction {
    From,
    WrappingFrom,
    CheckedFrom,
}

impl NumberFunction {
    /// The function of a type of the kind `of` that `name` names, where it names one.
    pub(crate) fn of(of: TyKind, name: &str) -> Option<Self> {
        match (of, name) {
            (TyKind::Int(_) | TyKind::Float(_) | TyKind::Char, "from") => Some(Self::From),
            (TyKind::Int(_) | TyKind::Float(_) | TyKind::Char, "checked_from") => {
                Some(Self::CheckedFrom)
            }
            (TyKind::Int(_) | TyKind::Float(_), "wrapping_from") => Some(Self::WrappingFrom),
            _ => None,
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::From => "`from`",
            Self::WrappingFrom => "`wrapping_from`",
            Self::CheckedFrom => "`checked_from`",
        }
    }
}

/// A form of `DESIGN.md`'s Errors section that takes an `Option` or a `Result` apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FallibleForm {
    Try,
    Else,
    Catch,
}

impl FallibleForm {
    const fn text(self) -> &'static str {
        match self {
            Self::Try => "`?`",
            Self::Else => "`else`",
            Self::Catch => "`catch`",
        }
    }

    /// The one type it takes apart; `None` where it takes either.
    pub(crate) const fn takes(self) -> Option<LangItem> {
        match self {
            Self::Try => None,
            Self::Else => Some(LangItem::Option),
            Self::Catch => Some(LangItem::Result),
        }
    }
}
