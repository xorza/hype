use hype_syntax::NumberType;

/// A name the language declares: a file sees it without `use`, and no program declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Builtin {
    Number(NumberType),
    Bool,
    Never,
    Str,
    /// `Array[T, N]`
    Array,
    /// `Self`: in an `impl` block, the type the block is for.
    SelfType,
    /// One the compiler does not check yet.
    Unchecked,
}

impl Builtin {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "bool" => Self::Bool,
            "Never" => Self::Never,
            "Str" => Self::Str,
            "Array" => Self::Array,
            "Self" => Self::SelfType,
            "char" | "Fmt" | "Type" | "Option" | "Result" | "Some" | "None" | "Ok" | "Err" => {
                Self::Unchecked
            }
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
        for name in [
            "char", "Fmt", "Type", "Option", "Result", "Some", "None", "Ok", "Err",
        ] {
            assert_eq!(Builtin::from_name(name), Some(Builtin::Unchecked), "{name}");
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
