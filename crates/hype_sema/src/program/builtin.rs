use hype_syntax::NumberType;

use crate::program::lang::LangItem;

/// A name the language declares: a file sees it without `use`, and no program declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Builtin {
    Number(NumberType),
    Bool,
    Char,
    Never,
    Str,
    /// `Array[T, N]`
    Array,
    /// `Self`: in an `impl` block, the type the block is for.
    SelfType,
    /// `Option`, `Result` or `Fmt`: the library's item that `@lang` marks.
    Lang(LangItem),
    /// `Some`, `None`, `Ok` or `Err`: a variant of the library's `Option` or `Result`, by
    /// its name.
    LangVariant(LangItem),
    /// One the compiler does not check yet.
    Unchecked,
}

impl Builtin {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "bool" => Self::Bool,
            "char" => Self::Char,
            "Never" => Self::Never,
            "Str" => Self::Str,
            "Array" => Self::Array,
            "Self" => Self::SelfType,
            "Option" => Self::Lang(LangItem::Option),
            "Result" => Self::Lang(LangItem::Result),
            "Some" | "None" => Self::LangVariant(LangItem::Option),
            "Ok" | "Err" => Self::LangVariant(LangItem::Result),
            "Fmt" => Self::Lang(LangItem::Fmt),
            "Type" => Self::Unchecked,
            _ => Self::Number(NumberType::from_name(name)?),
        })
    }
}

#[cfg(test)]
mod tests {
    use hype_syntax::{FloatType, IntType};

    use super::*;

    #[test]
    fn the_language_declares_exactly_its_names() {
        assert_eq!(Builtin::from_name("bool"), Some(Builtin::Bool));
        assert_eq!(Builtin::from_name("char"), Some(Builtin::Char));
        assert_eq!(Builtin::from_name("Never"), Some(Builtin::Never));
        assert_eq!(Builtin::from_name("Self"), Some(Builtin::SelfType));
        assert_eq!(Builtin::from_name("Str"), Some(Builtin::Str));
        assert_eq!(Builtin::from_name("Array"), Some(Builtin::Array));
        assert_eq!(
            Builtin::from_name("usize"),
            Some(Builtin::Number(NumberType::Int(IntType::Usize)))
        );
        assert_eq!(
            Builtin::from_name("f64"),
            Some(Builtin::Number(NumberType::Float(FloatType::F64)))
        );
        for name in ["i1", "u1", "i64", "u64"] {
            assert!(
                matches!(
                    Builtin::from_name(name),
                    Some(Builtin::Number(NumberType::Int(_)))
                ),
                "{name}"
            );
        }
        assert_eq!(Builtin::from_name("Type"), Some(Builtin::Unchecked));
        assert_eq!(
            Builtin::from_name("Fmt"),
            Some(Builtin::Lang(LangItem::Fmt))
        );
        assert_eq!(
            Builtin::from_name("Result"),
            Some(Builtin::Lang(LangItem::Result))
        );
        for (name, item) in [
            ("Some", LangItem::Option),
            ("None", LangItem::Option),
            ("Ok", LangItem::Result),
            ("Err", LangItem::Result),
        ] {
            assert_eq!(
                Builtin::from_name(name),
                Some(Builtin::LangVariant(item)),
                "{name}"
            );
        }
        // A width outside 1 to 64 is a plain name, and so is another spelling.
        for name in [
            "i0", "u0", "i65", "u65", "i01", "f16", "Bool", "never", "int", "str", "STR", "self",
            "Char", "",
        ] {
            assert_eq!(Builtin::from_name(name), None, "{name}");
        }
    }
}
