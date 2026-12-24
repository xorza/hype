//! `"${x}: ${y:.2}"`: a literal with substitutions, a `Fmt` of its texts and its values.

use alloc::string::String;
use core::mem;

use collections::index;
use syntax::{
    FloatType, IntType, Mutability, Node, NodeId, NodeList, NumberType, Signedness, TokenId,
};

use crate::check::{Checker, Expect};
use crate::hir::{Expr, ExprId};
use crate::program::Program;
use crate::program::error::SemaError;
use crate::program::error::check_error::{CheckError, FormatPart};
use crate::program::error::lang_error::LangUse;
use crate::program::lang::{LangItem, PieceKind};
use crate::program::reported::Reported;
use crate::program::ty::{DynTy, ThreadMarks, TyId, TyKind};
use crate::value::Value;
use crate::value::conversion::{Conversion, ConvertTy};

/// How a substitution's value is written: `5`, `.2`, `x`, or a width before one of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Format {
    /// The fewest characters it takes.
    width: Option<u16>,
    /// The digits after a float's point.
    precision: Option<u16>,
    /// An integer in base 16.
    is_hex: bool,
}

impl Format {
    /// Reads what stands after the `:`, or `None` where it is no format.
    fn read(text: &str) -> Option<Self> {
        let number = |text: &mut &str| -> Option<u16> {
            let end = text
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(text.len());
            let (digits, rest) = text.split_at(end);
            *text = rest;
            digits.parse().ok()
        };
        let mut rest = text;
        let width = if rest.starts_with(|c: char| c.is_ascii_digit()) {
            Some(number(&mut rest)?)
        } else {
            None
        };
        let precision = if let Some(digits) = rest.strip_prefix('.') {
            rest = digits;
            Some(number(&mut rest)?)
        } else {
            None
        };
        let is_hex = rest == "x";
        ((is_hex || rest.is_empty()) && !text.is_empty()).then_some(Self {
            width,
            precision,
            is_hex,
        })
    }
}

impl Checker<'_> {
    /// Whether the place an expression is written in states a `Fmt`.
    pub(super) fn is_fmt_expected(&mut self, expect: Expect) -> bool {
        let Some(ty) = expect.ty() else {
            return false;
        };
        let ty = self.resolved(ty);
        let fmt = self.names.program.lang.get(LangItem::Fmt);
        matches!(self.kind(ty), TyKind::Adt { def, .. } if Some(def) == fmt)
    }

    /// A literal as a `Fmt`: `pieces` are its texts and its substitutions, whose values are
    /// evaluated where it is written and borrowed by it.
    pub(super) fn fmt(&mut self, pieces: NodeList, node: NodeId) -> ExprId {
        let at = self.names.at(node);
        let Ok(fmt) = self.names.lang_def(LangItem::Fmt, LangUse::Literal, at) else {
            return self.error_expr(node);
        };
        let mark = self.walk.stack.len();
        let mut text = String::new();
        let mut is_whole = true;
        for nth in 0..pieces.len() {
            let piece = self.names.nth(pieces, nth);
            let Node::Subst { value, spec } = self.names.node(piece) else {
                let token = self.names.first_token(piece);
                self.names.push_text(token, &mut text);
                continue;
            };
            self.text_piece(&mut text, node);
            match self.substitution(value, spec) {
                Ok(piece) => self.walk.stack.push(piece),
                Err(Reported(())) => is_whole = false,
            }
        }
        self.text_piece(&mut text, node);
        if !is_whole {
            self.walk.stack.truncate(mark);
            return self.error_expr(node);
        }
        let len = Value::Int {
            ty: IntType::Usize,
            bits: index::from_usize(self.walk.stack.len() - mark).into(),
        };
        let items = self.take_list(mark);
        let len = self.names.program.types.values.intern(len);
        let elem = self.lang_ty(LangItem::Piece);
        let ty = self.names.intern(TyKind::Array { elem, len });
        let array = self.push(Expr::Array { items }, ty, node);
        let array = self.borrowed(array);
        let ty = self.names.intern(TyKind::Slice(elem));
        let ty = self.names.reference(Mutability::Shared, ty);
        let value = self.push(Expr::Unsize(array), ty, node);
        let init = self.push(Expr::Init { field: 0, value }, ty, node);
        self.walk.stack.push(init);
        let inits = self.take_list(mark);
        let ty = self.names.intern(TyKind::Adt {
            def: fmt,
            args: Program::NO_ARGS,
        });
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// Puts the piece of `text`, which is taken, on the stack, where it holds anything.
    fn text_piece(&mut self, text: &mut String, node: NodeId) {
        if text.is_empty() {
            return;
        }
        let value = self.names.program.symbols.intern(&mem::take(text));
        let value = self.constant(Value::Str(value), self.text_ref, node);
        let width = self.format_count(0, node);
        let piece = self.piece(PieceKind::Text, &[value, width], node);
        self.walk.stack.push(piece);
    }

    /// The piece of `${value}` or `${value:spec}`: one of the language's types is copied into
    /// it, and a value of any other is lent to it by its `Show`.
    fn substitution(&mut self, node: NodeId, spec: Option<TokenId>) -> Result<ExprId, Reported> {
        let marks = self.marks();
        let value = self.infer_expr(node, Expect::None);
        self.settle(marks);
        let ty = self.known_or_assoc(self.body.tys[value], node);
        if ty == self.error {
            return Err(Reported(()));
        }
        let format = match spec {
            Some(token) => {
                let text = self.names.token_text(token);
                let text = text.strip_prefix(':').expect("a format starts with one");
                let Some(format) = Format::read(text) else {
                    let at = self.names.at_token(token);
                    return Err(self
                        .names
                        .error(SemaError::Check(CheckError::FormatForm { at })));
                };
                format
            }
            None => Format::default(),
        };

        // What references lead to is shown as it is itself.
        let mut shown = ty;
        while let TyKind::Ref { pointee, .. } = self.kind(shown) {
            shown = pointee;
        }
        let kind = match self.kind(shown) {
            TyKind::Str => PieceKind::Text,
            kind => PieceKind::of(kind).unwrap_or(PieceKind::Value),
        };
        let unfit = if format.width.is_some() && kind == PieceKind::Value {
            Some(FormatPart::Width)
        } else if format.precision.is_some() && !matches!(kind, PieceKind::F32 | PieceKind::F64) {
            Some(FormatPart::Precision)
        } else if format.is_hex && !matches!(kind, PieceKind::Signed | PieceKind::Unsigned) {
            Some(FormatPart::Hex)
        } else {
            None
        };
        if let (Some(part), Some(token)) = (unfit, spec) {
            let at = self.names.at_token(token);
            let error = SemaError::Check(CheckError::FormatOf { part, ty, at });
            return Err(self.names.error(error));
        }

        if kind == PieceKind::Value {
            let lent = self.borrowed(value);
            let def = self.names.program.lang.get(LangItem::Show);
            let shown = self.names.intern(TyKind::Dyn(DynTy {
                def: def.expect("a `Piece` holds a `&dyn Show`"),
                args: Program::NO_ARGS,
                threads: ThreadMarks::NONE,
            }));
            let shown = self.names.reference(Mutability::Shared, shown);
            // One of no size is shown as the reference to it is.
            let lent = if self.names.program.is_unsized(ty) && self.ty(lent) != shown {
                self.borrowed(lent)
            } else {
                lent
            };
            let lent = self.held_to(lent, Expect::Type(shown));
            return Ok(self.piece(kind, &[lent], node));
        }
        let mut value = value;
        // A text has no size to read it by, so it stays behind its last reference.
        let mut of = ty;
        while let TyKind::Ref { pointee, .. } = self.kind(of)
            && of != self.text_ref
        {
            value = self.push(Expr::Deref(value), pointee, node);
            of = pointee;
        }
        if of == shown && kind == PieceKind::Text {
            value = self.borrowed(value);
        }
        let width = self.format_count(format.width.unwrap_or(0), node);
        if let Some(precision) = format.precision {
            let value = self.convert(
                Conversion::Exact,
                value,
                NumberType::Float(FloatType::F64),
                node,
            );
            let precision = self.format_count(precision, node);
            return Ok(self.piece(PieceKind::Fixed, &[value, width, precision], node));
        }
        let kind = if format.is_hex { PieceKind::Hex } else { kind };
        if format.is_hex
            && let TyKind::Int(int) = self.kind(shown)
            && int.signedness() == Signedness::Signed
        {
            // A number below zero is shown by the bits it has, not by those it is widened to.
            let bits = match int {
                IntType::Bits { width, .. } => IntType::Bits {
                    signedness: Signedness::Unsigned,
                    width,
                },
                IntType::Isize | IntType::Usize => IntType::Usize,
            };
            value = self.convert(Conversion::Wrapping, value, NumberType::Int(bits), node);
        }
        if let Some(number) = kind.number() {
            value = self.convert(Conversion::Exact, value, number, node);
        }
        Ok(self.piece(kind, &[value, width], node))
    }

    /// `value` as a number of the type `to`, which it may be already.
    fn convert(
        &mut self,
        conversion: Conversion,
        value: ExprId,
        to: NumberType,
        node: NodeId,
    ) -> ExprId {
        let ty = self.names.intern(match to {
            NumberType::Int(ty) => TyKind::Int(ty),
            NumberType::Float(ty) => TyKind::Float(ty),
        });
        if self.ty(value) == ty {
            return value;
        }
        let to = ConvertTy::Number(to);
        let convert = Expr::Convert {
            conversion,
            value,
            to,
        };
        self.push(convert, ty, node)
    }

    /// A `usize` a format states.
    fn format_count(&mut self, count: u16, node: NodeId) -> ExprId {
        let value = Value::Int {
            ty: IntType::Usize,
            bits: count.into(),
        };
        let ty = self.names.intern(TyKind::Int(IntType::Usize));
        self.constant(value, ty, node)
    }

    /// The library's `Piece` of the variant `kind`, of the values `fields`.
    fn piece(&mut self, kind: PieceKind, fields: &[ExprId], node: NodeId) -> ExprId {
        let mark = self.walk.stack.len();
        for (field, &value) in (0..).zip(fields) {
            let ty = self.ty(value);
            let init = self.push(Expr::Init { field, value }, ty, node);
            self.walk.stack.push(init);
        }
        let inits = self.take_list(mark);
        let ty = self.lang_ty(LangItem::Piece);
        let variant = kind.position();
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// The type of a lang item of no parameter, which another the program has names.
    fn lang_ty(&mut self, item: LangItem) -> TyId {
        let def = self.names.program.lang.get(item);
        self.names.intern(TyKind::Adt {
            def: def.expect("the shape of a `Fmt` names it"),
            args: Program::NO_ARGS,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_is_a_width_a_precision_and_a_base() {
        let format = |width, precision, is_hex| {
            Some(Format {
                width,
                precision,
                is_hex,
            })
        };
        let cases = [
            ("5", format(Some(5), None, false)),
            (".2", format(None, Some(2), false)),
            ("x", format(None, None, true)),
            ("8.3", format(Some(8), Some(3), false)),
            ("8x", format(Some(8), None, true)),
            ("0", format(Some(0), None, false)),
            ("65535", format(Some(65535), None, false)),
            ("65536", None),
            (".65536", None),
            ("", None),
            (".", None),
            ("X", None),
            ("x8", None),
            ("-5", None),
            (" 5", None),
            ("5 ", None),
            ("8.3.1", None),
        ];
        for (text, expected) in cases {
            assert_eq!(Format::read(text), expected, "{text}");
        }
    }
}
