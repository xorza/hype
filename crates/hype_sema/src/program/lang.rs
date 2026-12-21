use core::fmt;

use hype_syntax::{Ast, Node, NodeId};

use crate::program::def::{DefId, DefKind};

/// A library item the compiler must find, which a marker `@lang(option)` names: a closed
/// list, as rustc's lang items are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangItem {
    Option,
    Result,
    Copy,
}

impl LangItem {
    const ALL: [Self; 3] = [Self::Option, Self::Result, Self::Copy];

    /// The item a marker names by `name`, as `option` in `@lang(option)`.
    pub(crate) fn from_marker(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.marker() == name)
    }

    /// What `@lang(…)` names it by.
    pub(crate) const fn marker(self) -> &'static str {
        match self {
            Self::Option => "option",
            Self::Result => "result",
            Self::Copy => "copy",
        }
    }

    /// The language's name it declares, which no other item may.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Option => "Option",
            Self::Result => "Result",
            Self::Copy => "Copy",
        }
    }

    /// What kind of item it is.
    pub(crate) const fn kind(self) -> DefKind {
        match self {
            Self::Option | Self::Result => DefKind::Enum,
            Self::Copy => DefKind::Trait,
        }
    }

    /// The type parameters of an enum, or of a trait besides `Self`, by the names its shape
    /// is told with.
    pub(crate) const fn params(self) -> &'static [&'static str] {
        match self {
            Self::Option => &["T"],
            Self::Result => &["T", "E"],
            Self::Copy => &[],
        }
    }

    /// The variants of an enum, in their order.
    pub(crate) const fn variants(self) -> &'static [LangVariant] {
        match self {
            Self::Option => &[
                LangVariant {
                    name: "Some",
                    holds: Some(0),
                },
                LangVariant {
                    name: "None",
                    holds: None,
                },
            ],
            Self::Result => &[
                LangVariant {
                    name: "Ok",
                    holds: Some(0),
                },
                LangVariant {
                    name: "Err",
                    holds: Some(1),
                },
            ],
            Self::Copy => &[],
        }
    }

    /// The shape of the item, as an error tells it.
    pub(crate) const fn shape(self) -> LangShape {
        LangShape(self)
    }

    const fn index(self) -> usize {
        match self {
            Self::Option => 0,
            Self::Result => 1,
            Self::Copy => 2,
        }
    }
}

/// A variant of an enum that is a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangVariant {
    pub(crate) name: &'static str,
    /// The parameter whose value it holds in its one field, where it holds one.
    pub(crate) holds: Option<u32>,
}

/// A lang item's shape: `` `Option[T]` has the variants `Some`, with one field of type `T`,
/// and `None`, with none ``, or `` `Copy` is a trait with no parameter and no item ``.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LangShape(LangItem);

impl fmt::Display for LangShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let item = self.0;
        if item.kind() == DefKind::Trait {
            debug_assert!(
                item.params().is_empty(),
                "no lang trait has a parameter yet"
            );
            return write!(
                f,
                "`{}` is a trait with no parameter and no item",
                item.name()
            );
        }
        write!(
            f,
            "`{}[{}]` has the variants ",
            item.name(),
            item.params().join(", ")
        )?;
        let variants = item.variants();
        for (nth, variant) in variants.iter().enumerate() {
            let before = match nth {
                0 => "",
                _ if nth + 1 == variants.len() => ", and ",
                _ => ", ",
            };
            write!(f, "{before}`{}`, with ", variant.name)?;
            match variant.holds {
                Some(param) => {
                    let param = item.params()[usize::try_from(param).unwrap()];
                    write!(f, "one field of type `{param}`")?;
                }
                None => f.write_str("none")?,
            }
        }
        Ok(())
    }
}

/// The library item each [`LangItem`] is, where a package declares it.
#[derive(Debug, Default)]
pub(crate) struct LangItems {
    defs: [Option<DefId>; LangItem::ALL.len()],
}

impl LangItems {
    pub(crate) const fn get(&self, item: LangItem) -> Option<DefId> {
        self.defs[item.index()]
    }

    /// The lang item `def` is, where it is one.
    pub(crate) fn item_of(&self, def: DefId) -> Option<LangItem> {
        LangItem::ALL
            .into_iter()
            .find(|&item| self.get(item) == Some(def))
    }

    /// Each lang item a package declares, with its definition.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (LangItem, DefId)> + '_ {
        LangItem::ALL
            .into_iter()
            .filter_map(|item| Some((item, self.get(item)?)))
    }

    /// States that `def` is `item`, which no item is yet.
    pub(crate) fn set(&mut self, item: LangItem, def: DefId) {
        let slot = &mut self.defs[item.index()];
        assert!(slot.is_none(), "a lang item is declared once");
        *slot = Some(def);
    }
}

/// What a marker of an item is, as the compiler reads it: `@lang`, `@lang(name)` or another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangMarker {
    /// `@lang`, on an `impl` block of a built-in type.
    Bare,
    /// `@lang(name)`: `name` is the node of what it names.
    Named(NodeId),
    /// `@lang(…)` with anything else than one name.
    Malformed,
    /// Any other marker.
    Other,
}

impl LangMarker {
    /// What the marker `attribute`, an `Attribute` node of `ast`, is: `text` is the file's.
    pub(crate) fn read(ast: &Ast, text: &str, attribute: NodeId) -> Self {
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let is_lang = |node| {
            let token = ast.token_range(node).0;
            ast.node(node) == Node::Name && ast.tokens().text(text, token) == "lang"
        };
        match ast.node(value) {
            Node::Name if is_lang(value) => Self::Bare,
            Node::Call { callee, args } if is_lang(callee) => match *ast.list(args) {
                [name] if ast.node(name) == Node::Name => Self::Named(name),
                _ => Self::Malformed,
            },
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    #[test]
    fn each_lang_item_is_named_by_its_marker() {
        for item in LangItem::ALL {
            assert_eq!(LangItem::from_marker(item.marker()), Some(item));
            assert_eq!(LangItem::ALL[item.index()], item);
        }
        assert_eq!(LangItem::from_marker("option"), Some(LangItem::Option));
        assert_eq!(LangItem::Option.name(), "Option");
        for name in ["Option", "options", ""] {
            assert_eq!(LangItem::from_marker(name), None, "{name}");
        }
    }

    #[test]
    fn a_shape_is_told_from_its_variants() {
        assert_eq!(
            LangItem::Option.shape().to_string(),
            "`Option[T]` has the variants `Some`, with one field of type `T`, and `None`, with \
             none"
        );
        assert_eq!(
            LangItem::Result.shape().to_string(),
            "`Result[T, E]` has the variants `Ok`, with one field of type `T`, and `Err`, with \
             one field of type `E`"
        );
        assert_eq!(
            LangItem::Copy.shape().to_string(),
            "`Copy` is a trait with no parameter and no item"
        );
    }
}
