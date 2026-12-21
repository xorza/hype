use alloc::format;
use alloc::string::String;
use core::fmt;

use hype_collections::index;
use hype_syntax::{Ast, Node, NodeId};

use crate::program::def::{DefId, DefKind};

/// A library item the compiler must find, which a marker `@lang(option)` names: a closed
/// list, as rustc's lang items are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangItem {
    Option,
    Result,
    Copy,
    Destroy,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    RemAssign,
    Eq,
    Ord,
    Index,
    IndexMut,
    From,
    Range,
    Iterator,
    IntoIterator,
    Target,
    Arch,
    Os,
    Heap,
    RuntimeAlloc,
    RuntimeFree,
}

/// What the compiler knows of a lang item: how it is named and the shape it has.
struct LangSpec {
    marker: &'static str,
    name: &'static str,
    kind: DefKind,
    params: &'static [&'static str],
    variants: &'static [LangVariant],
    /// A struct's fields.
    fields: &'static [LangField],
    items: &'static [LangTraitItem],
    /// A function's declaration, as an error tells it.
    form: &'static str,
}

impl LangSpec {
    const fn enumeration(
        marker: &'static str,
        name: &'static str,
        params: &'static [&'static str],
        variants: &'static [LangVariant],
    ) -> Self {
        Self {
            marker,
            name,
            kind: DefKind::Enum,
            params,
            variants,
            fields: &[],
            items: &[],
            form: "",
        }
    }

    const fn structure(
        marker: &'static str,
        name: &'static str,
        params: &'static [&'static str],
        fields: &'static [LangField],
    ) -> Self {
        Self {
            marker,
            name,
            kind: DefKind::Struct,
            params,
            variants: &[],
            fields,
            items: &[],
            form: "",
        }
    }

    const fn traits(
        marker: &'static str,
        name: &'static str,
        params: &'static [&'static str],
        items: &'static [LangTraitItem],
    ) -> Self {
        Self {
            marker,
            name,
            kind: DefKind::Trait,
            params,
            variants: &[],
            fields: &[],
            items,
            form: "",
        }
    }

    const fn function(marker: &'static str, name: &'static str, form: &'static str) -> Self {
        Self {
            marker,
            name,
            kind: DefKind::Fn,
            params: &[],
            variants: &[],
            fields: &[],
            items: &[],
            form,
        }
    }
}

/// A function of a lang trait, with no generic parameter of its own, of the parameters
/// `params`.
const fn function(name: &'static str, params: &'static [&'static str]) -> LangTraitItem {
    LangTraitItem {
        name,
        params: Some(params),
    }
}

const OUTPUT: LangTraitItem = LangTraitItem {
    name: "Output",
    params: None,
};

const BINARY: &[&str] = &["self", "rhs"];

const COMPARE: &[&str] = &["self", "other"];

const INDEX: &[&str] = &["self", "index"];

/// A variant of no field.
const fn bare(name: &'static str) -> LangVariant {
    LangVariant { name, holds: None }
}

/// Each lang item's, in the order of [`LangItem`].
const SPECS: [LangSpec; LangItem::ALL.len()] = [
    LangSpec::enumeration(
        "option",
        "Option",
        &["T"],
        &[
            LangVariant {
                name: "Some",
                holds: Some(0),
            },
            LangVariant {
                name: "None",
                holds: None,
            },
        ],
    ),
    LangSpec::enumeration(
        "result",
        "Result",
        &["T", "E"],
        &[
            LangVariant {
                name: "Ok",
                holds: Some(0),
            },
            LangVariant {
                name: "Err",
                holds: Some(1),
            },
        ],
    ),
    LangSpec::traits("copy", "Copy", &[], &[]),
    // The compiler calls `destroy` itself, with a `&mut` to the value, so its shape names the
    // type.
    LangSpec::traits(
        "destroy",
        "Destroy",
        &[],
        &[function("destroy", &["self: &mut Self"])],
    ),
    LangSpec::traits("add", "Add", &["Rhs"], &[OUTPUT, function("add", BINARY)]),
    LangSpec::traits("sub", "Sub", &["Rhs"], &[OUTPUT, function("sub", BINARY)]),
    LangSpec::traits("mul", "Mul", &["Rhs"], &[OUTPUT, function("mul", BINARY)]),
    LangSpec::traits("div", "Div", &["Rhs"], &[OUTPUT, function("div", BINARY)]),
    LangSpec::traits("rem", "Rem", &["Rhs"], &[OUTPUT, function("rem", BINARY)]),
    LangSpec::traits("neg", "Neg", &[], &[OUTPUT, function("neg", &["self"])]),
    LangSpec::traits(
        "add_assign",
        "AddAssign",
        &["Rhs"],
        &[function("add_assign", BINARY)],
    ),
    LangSpec::traits(
        "sub_assign",
        "SubAssign",
        &["Rhs"],
        &[function("sub_assign", BINARY)],
    ),
    LangSpec::traits(
        "mul_assign",
        "MulAssign",
        &["Rhs"],
        &[function("mul_assign", BINARY)],
    ),
    LangSpec::traits(
        "div_assign",
        "DivAssign",
        &["Rhs"],
        &[function("div_assign", BINARY)],
    ),
    LangSpec::traits(
        "rem_assign",
        "RemAssign",
        &["Rhs"],
        &[function("rem_assign", BINARY)],
    ),
    LangSpec::traits(
        "eq",
        "Eq",
        &[],
        &[function("eq", COMPARE), function("ne", COMPARE)],
    ),
    LangSpec::traits(
        "ord",
        "Ord",
        &[],
        &[
            function("lt", COMPARE),
            function("le", COMPARE),
            function("gt", COMPARE),
            function("ge", COMPARE),
        ],
    ),
    LangSpec::traits(
        "index",
        "Index",
        &["Idx"],
        &[OUTPUT, function("index", INDEX)],
    ),
    LangSpec::traits(
        "index_mut",
        "IndexMut",
        &["Idx"],
        &[function("index_mut", INDEX)],
    ),
    LangSpec::traits("from", "From", &["T"], &[function("from", &["value"])]),
    LangSpec::structure(
        "range",
        "Range",
        &["T"],
        &[
            LangField {
                name: "start",
                ty: LangFieldTy::Param(0),
            },
            LangField {
                name: "end",
                ty: LangFieldTy::Param(0),
            },
        ],
    ),
    LangSpec::traits(
        "iterator",
        "Iterator",
        &[],
        &[
            LangTraitItem {
                name: "Item",
                params: None,
            },
            function("next", &["self"]),
        ],
    ),
    LangSpec::traits(
        "into_iterator",
        "IntoIterator",
        &[],
        &[
            LangTraitItem {
                name: "IntoIter",
                params: None,
            },
            function("into_iter", &["self"]),
        ],
    ),
    // The variants of `Arch` and `Os` are `hype_target`'s, in its order.
    LangSpec::structure(
        "target",
        "Target",
        &[],
        &[
            LangField {
                name: "arch",
                ty: LangFieldTy::Item(LangItem::Arch),
            },
            LangField {
                name: "os",
                ty: LangFieldTy::Item(LangItem::Os),
            },
        ],
    ),
    LangSpec::enumeration("arch", "Arch", &[], &[bare("Aarch64"), bare("X86_64")]),
    LangSpec::enumeration(
        "os",
        "Os",
        &[],
        &[bare("Linux"), bare("Macos"), bare("Windows")],
    ),
    // What `main` is given, which no other package can make.
    LangSpec::structure(
        "heap",
        "Heap",
        &[],
        &[LangField {
            name: "private",
            ty: LangFieldTy::Unit,
        }],
    ),
    // What an executable's heap allocates and frees with, given the one block of `S` the
    // runtime keeps, all its bytes zero before the first call.
    LangSpec::function(
        "runtime_alloc",
        "runtime_alloc",
        "fn runtime_alloc(state: *mut S, size: usize, align: usize) -> Option[*mut u8]",
    ),
    LangSpec::function(
        "runtime_free",
        "runtime_free",
        "fn runtime_free(state: *mut S, pointer: *mut u8, size: usize, align: usize)",
    ),
];

impl LangItem {
    const ALL: [Self; 29] = [
        Self::Option,
        Self::Result,
        Self::Copy,
        Self::Destroy,
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Div,
        Self::Rem,
        Self::Neg,
        Self::AddAssign,
        Self::SubAssign,
        Self::MulAssign,
        Self::DivAssign,
        Self::RemAssign,
        Self::Eq,
        Self::Ord,
        Self::Index,
        Self::IndexMut,
        Self::From,
        Self::Range,
        Self::Iterator,
        Self::IntoIterator,
        Self::Target,
        Self::Arch,
        Self::Os,
        Self::Heap,
        Self::RuntimeAlloc,
        Self::RuntimeFree,
    ];

    /// The item a marker names by `name`, as `option` in `@lang(option)`.
    pub(crate) fn from_marker(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.marker() == name)
    }

    const fn spec(self) -> &'static LangSpec {
        &SPECS[self.index()]
    }

    /// What `@lang(…)` names it by.
    pub(crate) const fn marker(self) -> &'static str {
        self.spec().marker
    }

    /// The name the library declares it by: the language's for an enum, which no other item
    /// may declare.
    pub(crate) const fn name(self) -> &'static str {
        self.spec().name
    }

    /// What kind of item it is.
    pub(crate) const fn kind(self) -> DefKind {
        self.spec().kind
    }

    /// The type parameters of an enum, or of a trait besides `Self`, by the names its shape
    /// is told with.
    pub(crate) const fn params(self) -> &'static [&'static str] {
        self.spec().params
    }

    /// The variants of an enum, in their order.
    pub(crate) const fn variants(self) -> &'static [LangVariant] {
        self.spec().variants
    }

    /// The fields of a struct, in their order.
    pub(crate) const fn fields(self) -> &'static [LangField] {
        self.spec().fields
    }

    /// The items a trait declares, by which the compiler calls it: each it has, among any
    /// others.
    pub(crate) const fn items(self) -> &'static [LangTraitItem] {
        self.spec().items
    }

    /// A function's declaration, as an error tells it.
    pub(crate) const fn form(self) -> &'static str {
        self.spec().form
    }

    /// The shape of the item, as an error tells it.
    pub(crate) const fn shape(self) -> LangShape {
        LangShape(self)
    }

    /// Its position in [`ALL`](Self::ALL) and in [`SPECS`].
    const fn index(self) -> usize {
        // The declaration's order, which both lists follow.
        self as usize
    }
}

/// An item a trait that is a lang item declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangTraitItem {
    pub(crate) name: &'static str,
    /// A function's parameters, by the names its shape is told with; `None` for an
    /// associated type.
    pub(crate) params: Option<&'static [&'static str]>,
}

impl LangTraitItem {
    pub(crate) const fn kind(self) -> DefKind {
        match self.params {
            Some(_) => DefKind::Fn,
            None => DefKind::AssocType,
        }
    }
}

/// A field of a struct that is a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangField {
    pub(crate) name: &'static str,
    pub(crate) ty: LangFieldTy,
}

/// The type of a field of a struct that is a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangFieldTy {
    /// The struct's parameter of this position.
    Param(u32),
    /// Another lang item, of no parameter.
    Item(LangItem),
    /// `()`.
    Unit,
}

/// A variant of an enum that is a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangVariant {
    pub(crate) name: &'static str,
    /// The parameter whose value it holds in its one field, where it holds one.
    pub(crate) holds: Option<u32>,
}

/// A lang item's shape: `` `Option[T]` has the variants `Some`, with one field of type `T`,
/// and `None`, with none ``, or `` `Add[Rhs]` is a trait with the associated type `Output`
/// and the function `add` ``.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LangShape(LangItem);

impl fmt::Display for LangShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let item = self.0;
        let params = match item.params() {
            [] => String::new(),
            params => format!("[{}]", params.join(", ")),
        };
        if item.kind() == DefKind::Fn {
            return write!(f, "`{}` is the function `{}`", item.name(), item.form());
        }
        if item.kind() == DefKind::Trait {
            write!(f, "`{}{params}` is a trait with ", item.name())?;
            let items = item.items();
            if items.is_empty() {
                return f.write_str("no item");
            }
            for (nth, declared) in items.iter().enumerate() {
                let before = match nth {
                    0 => "",
                    _ if nth + 1 == items.len() => " and ",
                    _ => ", ",
                };
                match declared.params {
                    Some(params) => write!(
                        f,
                        "{before}the function `{}({})`",
                        declared.name,
                        params.join(", ")
                    )?,
                    None => write!(f, "{before}the associated type `{}`", declared.name)?,
                }
            }
            return Ok(());
        }
        if item.kind() == DefKind::Struct {
            write!(f, "`{}{params}` is a struct with the fields ", item.name())?;
            let fields = item.fields();
            for (nth, field) in fields.iter().enumerate() {
                let before = match nth {
                    0 => "",
                    _ if nth + 1 == fields.len() => " and ",
                    _ => ", ",
                };
                let ty = match field.ty {
                    LangFieldTy::Param(nth) => item.params()[index::to_usize(nth)],
                    LangFieldTy::Item(item) => item.name(),
                    LangFieldTy::Unit => "()",
                };
                write!(f, "{before}`{}: {ty}`", field.name)?;
            }
            return Ok(());
        }
        write!(f, "`{}{params}` has the variants ", item.name())?;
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

    use hype_target::{Arch, Os};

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
    fn the_target_s_variants_are_the_compiler_s_in_its_order() {
        let names = |item: LangItem| item.variants().iter().map(|variant| variant.name);
        let arches = Arch::ALL.map(|arch| format!("{arch:?}"));
        let oses = Os::ALL.map(|os| format!("{os:?}"));
        assert!(names(LangItem::Arch).eq(arches.iter().map(String::as_str)));
        assert!(names(LangItem::Os).eq(oses.iter().map(String::as_str)));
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
            "`Copy` is a trait with no item"
        );
        assert_eq!(
            LangItem::Destroy.shape().to_string(),
            "`Destroy` is a trait with the function `destroy(self: &mut Self)`"
        );
        assert_eq!(
            LangItem::Add.shape().to_string(),
            "`Add[Rhs]` is a trait with the associated type `Output` and the function \
             `add(self, rhs)`"
        );
        assert_eq!(
            LangItem::Range.shape().to_string(),
            "`Range[T]` is a struct with the fields `start: T` and `end: T`"
        );
        assert_eq!(
            LangItem::Target.shape().to_string(),
            "`Target` is a struct with the fields `arch: Arch` and `os: Os`"
        );
        assert_eq!(
            LangItem::Heap.shape().to_string(),
            "`Heap` is a struct with the fields `private: ()`"
        );
        assert_eq!(
            LangItem::RuntimeFree.shape().to_string(),
            "`runtime_free` is the function `fn runtime_free(state: *mut S, pointer: *mut u8, \
             size: usize, align: usize)`"
        );
        assert_eq!(
            LangItem::Os.shape().to_string(),
            "`Os` has the variants `Linux`, with none, `Macos`, with none, and `Windows`, with \
             none"
        );
        assert_eq!(
            LangItem::Iterator.shape().to_string(),
            "`Iterator` is a trait with the associated type `Item` and the function `next(self)`"
        );
        assert_eq!(
            LangItem::Ord.shape().to_string(),
            "`Ord` is a trait with the function `lt(self, other)`, the function \
             `le(self, other)`, the function `gt(self, other)` and the function \
             `ge(self, other)`"
        );
    }
}
