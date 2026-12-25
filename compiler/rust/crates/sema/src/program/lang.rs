use alloc::format;
use alloc::string::String;
use core::fmt;

use collections::index;
use syntax::{Ast, BitWidth, FloatType, IntType, Mutability, Node, NodeId, NumberType, Signedness};

use crate::program::def::{DefId, DefKind};
use crate::program::lang_operator::LangOperator;
use crate::program::ty::{ThreadTrait, TyKind};

/// A library item the compiler must find, which a marker `@lang(option)` names: a closed
/// list, as rustc's lang items are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangItem {
    Option,
    Result,
    Copy,
    Send,
    Sync,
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
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Not,
    BitAndAssign,
    BitOrAssign,
    BitXorAssign,
    ShlAssign,
    ShrAssign,
    Eq,
    Ord,
    Ordering,
    Index,
    IndexMut,
    From,
    Range,
    RangeInclusive,
    RangeFrom,
    Iterator,
    IntoIterator,
    Arch,
    Os,
    Heap,
    RuntimeAlloc,
    RuntimeFree,
    RuntimeCopy,
    RuntimePanic,
    RuntimeLock,
    RuntimeUnlock,
    RuntimeStartThread,
    RuntimeThread,
    RuntimeFault,
    RuntimeChild,
    RuntimePanicLock,
    RuntimeStart,
    StartThread,
    WaitThread,
    Box,
    BoxGet,
    BoxGetMut,
    Shared,
    Show,
    Writer,
    Fmt,
    Piece,
    ShowPiece,
    PanicAt,
    MainFailed,
    AssertFailedAt,
    IsTest,
    NoTest,
    Parse,
    ParseError,
    ParseNumber,
    Simd,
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

/// A function of a lang trait, with no generic parameter of its own.
const fn function(
    name: &'static str,
    params: &'static [(&'static str, LangTy)],
    ret: LangTy,
) -> LangTraitItem {
    LangTraitItem {
        name,
        signature: Some(LangSignature { params, ret }),
    }
}

/// An associated type of a lang trait.
const fn assoc(name: &'static str) -> LangTraitItem {
    LangTraitItem {
        name,
        signature: None,
    }
}

const OUTPUT: LangTraitItem = assoc("Output");

/// `a + b`, which takes both.
const fn operator(name: &'static str) -> LangTraitItem {
    function(
        name,
        &[("self", LangTy::SelfTy), ("rhs", LangTy::Param(0))],
        LangTy::Assoc("Output"),
    )
}

/// `-a`, which takes it.
const fn unary_operator(name: &'static str) -> LangTraitItem {
    function(name, &[("self", LangTy::SelfTy)], LangTy::Assoc("Output"))
}

/// `a += b`, which takes `b` and changes `a`.
const fn assigning(name: &'static str) -> LangTraitItem {
    function(
        name,
        &[
            ("self", LangTy::Ref(Mutability::Mutable, &LangTy::SelfTy)),
            ("rhs", LangTy::Param(0)),
        ],
        LangTy::Unit,
    )
}

/// `a == b`, which borrows both.
const fn comparison(name: &'static str) -> LangTraitItem {
    function(
        name,
        &[
            ("self", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
            ("other", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
        ],
        LangTy::Bool,
    )
}

/// The one field of a variant whose value is written with no name: a value of the enum's
/// parameter at the position `param`.
const fn unnamed(param: u32) -> LangField {
    LangField {
        name: "",
        ty: LangTy::Param(param),
    }
}

/// A field of a struct or a variant.
const fn field(name: &'static str, ty: LangTy) -> LangField {
    LangField { name, ty }
}

const STR: LangTy = LangTy::Ref(Mutability::Shared, &LangTy::Str);

/// The fewest characters the text of a piece takes.
const WIDTH: LangField = field("width", LangTy::Int(IntType::Usize));

const fn bits_64(signedness: Signedness) -> LangTy {
    let width = BitWidth::new(64).unwrap();
    LangTy::Int(IntType::Bits { signedness, width })
}

/// A variant of no field.
const fn bare(name: &'static str) -> LangVariant {
    LangVariant { name, fields: &[] }
}

const RANGE_ENDS: &[LangField] = &[
    LangField {
        name: "start",
        ty: LangTy::Param(0),
    },
    LangField {
        name: "end",
        ty: LangTy::Param(0),
    },
];

/// Each lang item's, in the order of [`LangItem`].
const SPECS: [LangSpec; LangItem::ALL.len()] = [
    LangSpec::enumeration(
        "option",
        "Option",
        &["T"],
        &[
            LangVariant {
                name: "Some",
                fields: &[unnamed(0)],
            },
            bare("None"),
        ],
    ),
    LangSpec::enumeration(
        "result",
        "Result",
        &["T", "E"],
        &[
            LangVariant {
                name: "Ok",
                fields: &[unnamed(0)],
            },
            LangVariant {
                name: "Err",
                fields: &[unnamed(1)],
            },
        ],
    ),
    LangSpec::traits("copy", "Copy", &[], &[]),
    LangSpec::traits("send", "Send", &[], &[]),
    LangSpec::traits("sync", "Sync", &[], &[]),
    LangSpec::traits(
        "destroy",
        "Destroy",
        &[],
        &[function(
            "destroy",
            &[("self", LangTy::Ref(Mutability::Mutable, &LangTy::SelfTy))],
            LangTy::Unit,
        )],
    ),
    LangSpec::traits("add", "Add", &["Rhs"], &[OUTPUT, operator("add")]),
    LangSpec::traits("sub", "Sub", &["Rhs"], &[OUTPUT, operator("sub")]),
    LangSpec::traits("mul", "Mul", &["Rhs"], &[OUTPUT, operator("mul")]),
    LangSpec::traits("div", "Div", &["Rhs"], &[OUTPUT, operator("div")]),
    LangSpec::traits("rem", "Rem", &["Rhs"], &[OUTPUT, operator("rem")]),
    LangSpec::traits("neg", "Neg", &[], &[OUTPUT, unary_operator("neg")]),
    LangSpec::traits(
        "add_assign",
        "AddAssign",
        &["Rhs"],
        &[assigning("add_assign")],
    ),
    LangSpec::traits(
        "sub_assign",
        "SubAssign",
        &["Rhs"],
        &[assigning("sub_assign")],
    ),
    LangSpec::traits(
        "mul_assign",
        "MulAssign",
        &["Rhs"],
        &[assigning("mul_assign")],
    ),
    LangSpec::traits(
        "div_assign",
        "DivAssign",
        &["Rhs"],
        &[assigning("div_assign")],
    ),
    LangSpec::traits(
        "rem_assign",
        "RemAssign",
        &["Rhs"],
        &[assigning("rem_assign")],
    ),
    LangSpec::traits(
        "bit_and",
        "BitAnd",
        &["Rhs"],
        &[OUTPUT, operator("bit_and")],
    ),
    LangSpec::traits("bit_or", "BitOr", &["Rhs"], &[OUTPUT, operator("bit_or")]),
    LangSpec::traits(
        "bit_xor",
        "BitXor",
        &["Rhs"],
        &[OUTPUT, operator("bit_xor")],
    ),
    LangSpec::traits("shl", "Shl", &["Rhs"], &[OUTPUT, operator("shl")]),
    LangSpec::traits("shr", "Shr", &["Rhs"], &[OUTPUT, operator("shr")]),
    LangSpec::traits("not", "Not", &[], &[OUTPUT, unary_operator("not")]),
    LangSpec::traits(
        "bit_and_assign",
        "BitAndAssign",
        &["Rhs"],
        &[assigning("bit_and_assign")],
    ),
    LangSpec::traits(
        "bit_or_assign",
        "BitOrAssign",
        &["Rhs"],
        &[assigning("bit_or_assign")],
    ),
    LangSpec::traits(
        "bit_xor_assign",
        "BitXorAssign",
        &["Rhs"],
        &[assigning("bit_xor_assign")],
    ),
    LangSpec::traits(
        "shl_assign",
        "ShlAssign",
        &["Rhs"],
        &[assigning("shl_assign")],
    ),
    LangSpec::traits(
        "shr_assign",
        "ShrAssign",
        &["Rhs"],
        &[assigning("shr_assign")],
    ),
    LangSpec::traits("eq", "Eq", &[], &[comparison("eq"), comparison("ne")]),
    LangSpec::traits(
        "ord",
        "Ord",
        &[],
        &[
            function(
                "cmp",
                &[
                    ("self", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
                    ("other", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
                ],
                LangTy::Item(LangItem::Ordering),
            ),
            comparison("lt"),
            comparison("le"),
            comparison("gt"),
            comparison("ge"),
        ],
    ),
    // What `Ord.cmp` of a number is made of.
    LangSpec::enumeration(
        "ordering",
        "Ordering",
        &[],
        &[bare("Less"), bare("Equal"), bare("Greater")],
    ),
    LangSpec::traits(
        "index",
        "Index",
        &["Idx"],
        &[
            OUTPUT,
            function(
                "index",
                &[
                    ("self", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
                    ("index", LangTy::Param(0)),
                ],
                LangTy::Ref(Mutability::Shared, &LangTy::Assoc("Output")),
            ),
        ],
    ),
    LangSpec::traits(
        "index_mut",
        "IndexMut",
        &["Idx"],
        &[function(
            "index_mut",
            &[
                ("self", LangTy::Ref(Mutability::Mutable, &LangTy::SelfTy)),
                ("index", LangTy::Param(0)),
            ],
            LangTy::Ref(Mutability::Mutable, &LangTy::Assoc("Output")),
        )],
    ),
    LangSpec::traits(
        "from",
        "From",
        &["T"],
        &[function(
            "from",
            &[("value", LangTy::Param(0))],
            LangTy::SelfTy,
        )],
    ),
    LangSpec::structure("range", "Range", &["T"], RANGE_ENDS),
    LangSpec::structure("range_inclusive", "RangeInclusive", &["T"], RANGE_ENDS),
    LangSpec::structure("range_from", "RangeFrom", &["T"], RANGE_ENDS.split_at(1).0),
    LangSpec::traits(
        "iterator",
        "Iterator",
        &[],
        &[
            assoc("Item"),
            function(
                "next",
                &[("self", LangTy::Ref(Mutability::Mutable, &LangTy::SelfTy))],
                LangTy::Option(&LangTy::Assoc("Item")),
            ),
        ],
    ),
    LangSpec::traits(
        "into_iterator",
        "IntoIterator",
        &[],
        &[
            assoc("IntoIter"),
            function(
                "into_iter",
                &[("self", LangTy::SelfTy)],
                LangTy::Assoc("IntoIter"),
            ),
        ],
    ),
    // The variants of `Arch` and `Os` are `target`'s, in its order.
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
            ty: LangTy::Unit,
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
    // What an executable's `copy_bytes` calls.
    LangSpec::function(
        "runtime_copy",
        "runtime_copy",
        "fn runtime_copy(from: *u8, to: *mut u8, size: usize)",
    ),
    // What an executable's `panic_text` calls.
    LangSpec::function(
        "runtime_panic",
        "runtime_panic",
        "fn runtime_panic(text: &Str)",
    ),
    // What an executable's `lock` and `unlock` call.
    LangSpec::function(
        "runtime_lock",
        "runtime_lock",
        "fn runtime_lock(word: *mut u64)",
    ),
    LangSpec::function(
        "runtime_unlock",
        "runtime_unlock",
        "fn runtime_unlock(word: *mut u64)",
    ),
    // What an executable's `start_thread` calls, and what the thread runs.
    LangSpec::function(
        "runtime_start_thread",
        "runtime_start_thread",
        "fn runtime_start_thread(thread: *mut u64, argument: *mut u8) -> bool",
    ),
    LangSpec::function(
        "runtime_thread",
        "runtime_thread",
        "fn runtime_thread(argument: *mut u8)",
    ),
    // What the system calls at a fault.
    LangSpec::function(
        "runtime_fault",
        "runtime_fault",
        "fn runtime_fault(info: *mut u8, context: *mut u8)",
    ),
    // What a child runs on Linux until it is another program.
    LangSpec::function(
        "runtime_child",
        "runtime_child",
        "fn runtime_child(argument: *mut u8)",
    ),
    // What a panic calls before it prints: it returns to the first thread that panics alone.
    LangSpec::function(
        "runtime_panic_lock",
        "runtime_panic_lock",
        "fn runtime_panic_lock()",
    ),
    // What an executable calls before its first function.
    LangSpec::function("runtime_start", "runtime_start", "fn runtime_start()"),
    // How a thread starts and is waited for.
    LangSpec::function(
        "start_thread",
        "start_thread",
        "fn start_thread(thread: *mut u64, argument: *mut u8) -> bool",
    ),
    LangSpec::function(
        "wait_thread",
        "wait_thread",
        "fn wait_thread(thread: *mut u64)",
    ),
    // What the compiler makes a `Box[dyn T]` and a `Box[fn(…)]` of.
    LangSpec::structure(
        "box",
        "Box",
        &["T", "A"],
        &[
            LangField {
                name: "pointer",
                ty: LangTy::Pointer(Mutability::Mutable, &LangTy::Param(0)),
            },
            LangField {
                name: "alloc",
                ty: LangTy::Param(1),
            },
        ],
    ),
    // How the value of a `Box` is reached, to read and to change.
    LangSpec::function(
        "box_get",
        "box_get",
        "fn box_get[@unsized T, A](of: &Box[T, A]) -> &T",
    ),
    LangSpec::function(
        "box_get_mut",
        "box_get_mut",
        "fn box_get_mut[@unsized T, A](of: &mut Box[T, A]) -> &mut T",
    ),
    // What may change behind a `&`, so no tag is hidden in it.
    LangSpec::structure(
        "shared",
        "Shared",
        &["T"],
        &[field("value", LangTy::Param(0))],
    ),
    LangSpec::traits(
        "show",
        "Show",
        &[],
        &[function(
            "show",
            &[
                ("self", LangTy::Ref(Mutability::Shared, &LangTy::SelfTy)),
                (
                    "out",
                    LangTy::Ref(Mutability::Mutable, &LangTy::Item(LangItem::Writer)),
                ),
            ],
            LangTy::Unit,
        )],
    ),
    LangSpec::structure(
        "writer",
        "Writer",
        &[],
        &[
            field("sink", LangTy::Ref(Mutability::Mutable, &LangTy::Fn(&STR))),
            field("is_inside", LangTy::Bool),
        ],
    ),
    // What the compiler makes a literal with substitutions of.
    LangSpec::structure(
        "fmt",
        "Fmt",
        &[],
        &[field(
            "pieces",
            LangTy::Ref(
                Mutability::Shared,
                &LangTy::Slice(&LangTy::Item(LangItem::Piece)),
            ),
        )],
    ),
    LangSpec::enumeration("piece", "Piece", &[], &PIECES),
    // How a number, a `bool` and a `char` are shown.
    LangSpec::function(
        "show_piece",
        "show_piece",
        "fn show_piece(piece: &Piece, out: &mut Writer)",
    ),
    // What a call of `panic` runs, given its place.
    LangSpec::function(
        "panic_at",
        "panic_at",
        "fn panic_at(place: &Str, message: Fmt) -> Never",
    ),
    // What tells of the error a `main` returns.
    LangSpec::function(
        "main_failed",
        "main_failed",
        "fn main_failed(error: &dyn Show)",
    ),
    // What an `assert` of a comparison runs where it does not hold, given its place.
    LangSpec::function(
        "assert_failed_at",
        "assert_failed_at",
        "fn assert_failed_at(place: &Str, comparison: &Str, left: &dyn Show, right: &dyn Show) -> Never",
    ),
    // What an executable of tests asks whether to run the one named.
    LangSpec::function("is_test", "is_test", "fn is_test(name: &Str) -> bool"),
    // What it calls where it ran none.
    LangSpec::function("no_test", "no_test", "fn no_test() -> u8"),
    LangSpec::traits(
        "parse",
        "Parse",
        &[],
        &[
            assoc("Error"),
            function(
                "parse",
                &[("text", STR)],
                LangTy::Result(&LangTy::SelfTy, &LangTy::Assoc("Error")),
            ),
        ],
    ),
    // What is wrong with the text of a number.
    LangSpec::enumeration(
        "parse_error",
        "ParseError",
        &[],
        &[
            bare("Empty"),
            LangVariant {
                name: "NotANumber",
                fields: &[field("at", LangTy::Int(IntType::Usize))],
            },
            bare("OutOfRange"),
        ],
    ),
    // How a number is read, whichever it is.
    LangSpec::function(
        "parse_number",
        "parse_number",
        "fn parse_number[T](text: &Str) -> Result[T, ParseError]",
    ),
    // What a backend may keep in registers of several numbers.
    LangSpec::structure(
        "simd",
        "Simd",
        &["T", "N"],
        &[field("parts", LangTy::Array(&LangTy::Param(0), 1))],
    ),
];

/// `Piece`'s variants, in the order of [`PieceKind`].
const PIECES: [LangVariant; 11] = [
    LangVariant {
        name: "Text",
        fields: &[field("value", STR), WIDTH],
    },
    LangVariant {
        name: "Signed",
        fields: &[field("value", bits_64(Signedness::Signed)), WIDTH],
    },
    LangVariant {
        name: "Unsigned",
        fields: &[field("value", bits_64(Signedness::Unsigned)), WIDTH],
    },
    LangVariant {
        name: "Hex",
        fields: &[field("value", bits_64(Signedness::Unsigned)), WIDTH],
    },
    // An `f16`, which only the compiler in Hype knows.
    LangVariant {
        name: "F16",
        fields: &[field("value", LangTy::Float(FloatType::F32)), WIDTH],
    },
    LangVariant {
        name: "F32",
        fields: &[field("value", LangTy::Float(FloatType::F32)), WIDTH],
    },
    LangVariant {
        name: "F64",
        fields: &[field("value", LangTy::Float(FloatType::F64)), WIDTH],
    },
    LangVariant {
        name: "Fixed",
        fields: &[
            field("value", LangTy::Float(FloatType::F64)),
            WIDTH,
            field("precision", LangTy::Int(IntType::Usize)),
        ],
    },
    LangVariant {
        name: "Bool",
        fields: &[field("value", LangTy::Bool), WIDTH],
    },
    LangVariant {
        name: "Char",
        fields: &[field("value", LangTy::Char), WIDTH],
    },
    LangVariant {
        name: "Value",
        fields: &[field(
            "value",
            LangTy::Ref(Mutability::Shared, &LangTy::Dyn(LangItem::Show)),
        )],
    },
];

impl LangItem {
    pub(crate) const ALL: [Self; 74] = [
        Self::Option,
        Self::Result,
        Self::Copy,
        Self::Send,
        Self::Sync,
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
        Self::BitAnd,
        Self::BitOr,
        Self::BitXor,
        Self::Shl,
        Self::Shr,
        Self::Not,
        Self::BitAndAssign,
        Self::BitOrAssign,
        Self::BitXorAssign,
        Self::ShlAssign,
        Self::ShrAssign,
        Self::Eq,
        Self::Ord,
        Self::Ordering,
        Self::Index,
        Self::IndexMut,
        Self::From,
        Self::Range,
        Self::RangeInclusive,
        Self::RangeFrom,
        Self::Iterator,
        Self::IntoIterator,
        Self::Arch,
        Self::Os,
        Self::Heap,
        Self::RuntimeAlloc,
        Self::RuntimeFree,
        Self::RuntimeCopy,
        Self::RuntimePanic,
        Self::RuntimeLock,
        Self::RuntimeUnlock,
        Self::RuntimeStartThread,
        Self::RuntimeThread,
        Self::RuntimeFault,
        Self::RuntimeChild,
        Self::RuntimePanicLock,
        Self::RuntimeStart,
        Self::StartThread,
        Self::WaitThread,
        Self::Box,
        Self::BoxGet,
        Self::BoxGetMut,
        Self::Shared,
        Self::Show,
        Self::Writer,
        Self::Fmt,
        Self::Piece,
        Self::ShowPiece,
        Self::PanicAt,
        Self::MainFailed,
        Self::AssertFailedAt,
        Self::IsTest,
        Self::NoTest,
        Self::Parse,
        Self::ParseError,
        Self::ParseNumber,
        Self::Simd,
    ];

    /// The functions a call of `panic` and of `assert` runs: a panic in one is where the program
    /// calls it.
    pub(crate) const PLACED: [Self; 2] = [Self::PanicAt, Self::AssertFailedAt];

    /// The position of the variant `name` of an enum the compiler knows.
    pub(crate) fn variant_position(self, name: &str) -> u32 {
        let found = self
            .variants()
            .iter()
            .position(|variant| variant.name == name);
        index::from_usize(found.expect("the enum has the variant"))
    }

    /// The item a marker names by `name`, as `option` in `@lang(option)`.
    pub(crate) fn from_marker(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| item.marker() == name)
    }

    /// Which of the two traits of threads it is.
    pub(crate) const fn thread_trait(self) -> Option<ThreadTrait> {
        match self {
            Self::Send => Some(ThreadTrait::Send),
            Self::Sync => Some(ThreadTrait::Sync),
            _ => None,
        }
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
    /// A function's; `None` for an associated type.
    pub(crate) signature: Option<LangSignature>,
}

/// What a function of a lang trait takes and gives, as the compiler calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangSignature {
    /// Each by the name its shape is told with, which the library need not give it.
    pub(crate) params: &'static [(&'static str, LangTy)],
    pub(crate) ret: LangTy,
}

/// A type in the signature of a lang trait's function, or of a lang struct's or variant's
/// field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LangTy {
    /// `Self`.
    SelfTy,
    /// The item's parameter of this position, a trait's `Self` not counted.
    Param(u32),
    /// The associated type of this name of `Self`.
    Assoc(&'static str),
    Ref(Mutability, &'static Self),
    /// The library's `Option` of the type.
    Option(&'static Self),
    /// The library's `Result` of the two.
    Result(&'static Self, &'static Self),
    /// Another lang item, of no parameter.
    Item(LangItem),
    /// A raw pointer to it.
    Pointer(Mutability, &'static Self),
    Slice(&'static Self),
    /// An array of as many values as the item's parameter at the position says.
    Array(&'static Self, u32),
    /// A `dyn` of a lang trait of no parameter but `Self`.
    Dyn(LangItem),
    /// A `fn` that takes one value and gives none.
    Fn(&'static Self),
    Int(IntType),
    Float(FloatType),
    Bool,
    Char,
    Str,
    Never,
    Unit,
}

impl LangTy {
    /// Writes the type as `item` declares it.
    fn write(self, item: LangItem, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SelfTy => f.write_str("Self"),
            Self::Param(nth) => f.write_str(item.params()[index::to_usize(nth)]),
            Self::Assoc(name) => write!(f, "Self.{name}"),
            Self::Ref(mutability, pointee) => {
                f.write_str(match mutability {
                    Mutability::Shared => "&",
                    Mutability::Mutable => "&mut ",
                })?;
                pointee.write(item, f)
            }
            Self::Option(value) => {
                f.write_str("Option[")?;
                value.write(item, f)?;
                f.write_str("]")
            }
            Self::Result(value, error) => {
                f.write_str("Result[")?;
                value.write(item, f)?;
                f.write_str(", ")?;
                error.write(item, f)?;
                f.write_str("]")
            }
            Self::Item(item) => f.write_str(item.name()),
            Self::Pointer(mutability, pointee) => {
                f.write_str(match mutability {
                    Mutability::Shared => "*",
                    Mutability::Mutable => "*mut ",
                })?;
                pointee.write(item, f)
            }
            Self::Slice(elem) => {
                f.write_str("[")?;
                elem.write(item, f)?;
                f.write_str("]")
            }
            Self::Array(elem, len) => {
                f.write_str("Array[")?;
                elem.write(item, f)?;
                write!(f, ", {}]", item.params()[index::to_usize(len)])
            }
            Self::Dyn(of) => write!(f, "dyn {}", of.name()),
            Self::Fn(param) => {
                f.write_str("fn(")?;
                param.write(item, f)?;
                f.write_str(")")
            }
            Self::Int(ty) => write!(f, "{ty}"),
            Self::Float(ty) => write!(f, "{ty}"),
            Self::Char => f.write_str("char"),
            Self::Str => f.write_str("Str"),
            Self::Never => f.write_str("Never"),
            Self::Bool => f.write_str("bool"),
            Self::Unit => f.write_str("()"),
        }
    }
}

/// A variant of `Piece`, by its position there: how a value of the language's own types is
/// shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PieceKind {
    Text,
    Signed,
    Unsigned,
    Hex,
    #[expect(dead_code, reason = "only the compiler in Hype knows an `f16`")]
    F16,
    F32,
    F64,
    Fixed,
    Bool,
    Char,
    Value,
}

impl PieceKind {
    /// The variant's position.
    pub(crate) const fn position(self) -> u32 {
        // The declaration's order, which `PIECES` follows.
        self as u32
    }

    /// The type the number a piece holds is first made one of, where it is a number.
    pub(crate) const fn number(self) -> Option<NumberType> {
        match PIECES[self as usize].fields[0].ty {
            LangTy::Int(ty) => Some(NumberType::Int(ty)),
            LangTy::Float(ty) => Some(NumberType::Float(ty)),
            _ => None,
        }
    }

    /// The piece a value of a type of the kind `ty` is shown by with no format, where the
    /// compiler gives the type `Show`.
    pub(crate) const fn of(ty: TyKind) -> Option<Self> {
        Some(match ty {
            TyKind::Int(ty) => match ty.signedness() {
                Signedness::Signed => Self::Signed,
                Signedness::Unsigned => Self::Unsigned,
            },
            TyKind::Float(FloatType::F32) => Self::F32,
            TyKind::Float(FloatType::F64) => Self::F64,
            TyKind::Bool => Self::Bool,
            TyKind::Char => Self::Char,
            _ => return None,
        })
    }
}

impl LangTraitItem {
    pub(crate) const fn kind(self) -> DefKind {
        match self.signature {
            Some(_) => DefKind::Fn,
            None => DefKind::AssocType,
        }
    }
}

/// A field of a struct that is a lang item, or of a variant of an enum that is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangField {
    /// Empty where a value of the variant is written with no name, as `Some(x)`: the library
    /// names the field as it likes.
    pub(crate) name: &'static str,
    pub(crate) ty: LangTy,
}

/// Writes `fields`, of `item`, as `` `start: T` and `end: T` ``.
fn write_fields(fields: &[LangField], item: LangItem, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (nth, field) in fields.iter().enumerate() {
        let before = match nth {
            0 => "",
            _ if nth + 1 == fields.len() => " and ",
            _ => ", ",
        };
        write!(f, "{before}`{}: ", field.name)?;
        field.ty.write(item, f)?;
        f.write_str("`")?;
    }
    Ok(())
}

/// A variant of an enum that is a lang item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LangVariant {
    pub(crate) name: &'static str,
    pub(crate) fields: &'static [LangField],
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
                let Some(LangSignature { params, ret }) = declared.signature else {
                    write!(f, "{before}the associated type `{}`", declared.name)?;
                    continue;
                };
                write!(f, "{before}the function `{}(", declared.name)?;
                for (nth, (name, ty)) in params.iter().enumerate() {
                    write!(f, "{}{name}: ", if nth == 0 { "" } else { ", " })?;
                    ty.write(item, f)?;
                }
                f.write_str(")")?;
                if ret != LangTy::Unit {
                    f.write_str(" -> ")?;
                    ret.write(item, f)?;
                }
                f.write_str("`")?;
            }
            // A number has the trait with no impl, which would state them.
            if LangOperator::is_trait(item) {
                f.write_str(", and any other item is a function with a default")?;
            }
            return Ok(());
        }
        if item.kind() == DefKind::Struct {
            write!(f, "`{}{params}` is a struct with the fields ", item.name())?;
            return write_fields(item.fields(), item, f);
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
            match variant.fields {
                [] => f.write_str("none")?,
                [LangField { name: "", ty }] => {
                    f.write_str("one field of type `")?;
                    ty.write(item, f)?;
                    f.write_str("`")?;
                }
                fields => write_fields(fields, item, f)?,
            }
        }
        Ok(())
    }
}

/// The library item each [`LangItem`] is, where a package declares it.
#[derive(Debug)]
pub(crate) struct LangItems {
    defs: [Option<DefId>; LangItem::ALL.len()],
}

impl Default for LangItems {
    fn default() -> Self {
        Self {
            defs: [None; LangItem::ALL.len()],
        }
    }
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

    use target::{Arch, Os};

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
    fn a_piece_s_position_is_its_variant_s() {
        for (kind, name) in [
            (PieceKind::Text, "Text"),
            (PieceKind::Hex, "Hex"),
            (PieceKind::Fixed, "Fixed"),
            (PieceKind::Value, "Value"),
        ] {
            assert_eq!(PIECES[index::to_usize(kind.position())].name, name);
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
             `add(self: Self, rhs: Rhs) -> Self.Output`, and any other item is a function with \
             a default"
        );
        assert_eq!(
            LangItem::Range.shape().to_string(),
            "`Range[T]` is a struct with the fields `start: T` and `end: T`"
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
            LangItem::Box.shape().to_string(),
            "`Box[T, A]` is a struct with the fields `pointer: *mut T` and `alloc: A`"
        );
        assert_eq!(
            LangItem::Shared.shape().to_string(),
            "`Shared[T]` is a struct with the fields `value: T`"
        );
        assert_eq!(
            LangItem::Writer.shape().to_string(),
            "`Writer` is a struct with the fields `sink: &mut fn(&Str)` and `is_inside: bool`"
        );
        assert_eq!(
            LangItem::Fmt.shape().to_string(),
            "`Fmt` is a struct with the fields `pieces: &[Piece]`"
        );
        assert_eq!(
            LangItem::Piece.shape().to_string(),
            "`Piece` has the variants `Text`, with `value: &Str` and `width: usize`, `Signed`, \
             with `value: i64` and `width: usize`, `Unsigned`, with `value: u64` and `width: \
             usize`, `Hex`, with `value: u64` and `width: usize`, `F16`, with `value: f32` and \
             `width: usize`, `F32`, with `value: f32` and `width: usize`, `F64`, with `value: \
             f64` and `width: usize`, `Fixed`, with `value: f64`, `width: usize` and \
             `precision: usize`, `Bool`, with `value: bool` and `width: usize`, `Char`, with \
             `value: char` and `width: usize`, and `Value`, with `value: &dyn Show`"
        );
        assert_eq!(
            LangItem::Iterator.shape().to_string(),
            "`Iterator` is a trait with the associated type `Item` and the function \
             `next(self: &mut Self) -> Option[Self.Item]`"
        );
        assert_eq!(
            LangItem::Ord.shape().to_string(),
            "`Ord` is a trait with the function `cmp(self: &Self, other: &Self) -> Ordering`, \
             the function `lt(self: &Self, other: &Self) -> bool`, the \
             function `le(self: &Self, other: &Self) -> bool`, the function \
             `gt(self: &Self, other: &Self) -> bool` and the function \
             `ge(self: &Self, other: &Self) -> bool`, and any other item is a function with a \
             default"
        );
        assert_eq!(
            LangItem::IndexMut.shape().to_string(),
            "`IndexMut[Idx]` is a trait with the function \
             `index_mut(self: &mut Self, index: Idx) -> &mut Self.Output`"
        );
    }
}
