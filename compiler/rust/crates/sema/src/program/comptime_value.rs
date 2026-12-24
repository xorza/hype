use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;
use core::ops::Range;

use collections::{Id, index};
use syntax::{BitWidth, IntType, Signedness};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::instance::InstanceId;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};
use crate::value::layout::Layout;
use crate::value::scalar::Repr;
use crate::value::{Value, ValueId, ValueText};

pub type GlobalId = Id<Global>;

/// What a `comptime` binding, the condition of a `comptime if`, or a `comptime match`, which
/// picks an arm, computes, of the type `ty`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Comptime {
    pub(crate) ty: TyId,
    pub(crate) value: ComptimeValue,
}

/// What is computed as the program is compiled, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComptimeOf {
    /// A `comptime` binding, a condition or the arm a match picks.
    Def(DefId),
    /// A constant of an `impl` block with parameters, for the arguments of an instance.
    Instance(InstanceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComptimeValue {
    /// A number, a `bool`, `()` or a string literal's `&Str`: a value a type can name.
    Value(ValueId),
    /// A struct, a tuple, an enum or an array.
    Global(GlobalId),
}

/// A value the program holds as data for as long as it runs: what a `comptime` binding computed,
/// or a constant a reference is taken to where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    /// The binding, where it is one's.
    pub(crate) def: Option<DefId>,
    pub(crate) ty: TyId,
    /// Its run of the program's `global_bytes`, padding as zeros.
    bytes: Range<u32>,
    /// Its run of the program's `global_links`.
    links: Range<u32>,
}

/// A reference in data, eight of its bytes, which are zeros there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalLink {
    /// Where the eight bytes are in the data.
    pub at: u64,
    pub target: LinkTarget,
    /// How far into the target it points.
    pub offset: u64,
}

/// What a reference in data refers to: data too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTarget {
    Text(Symbol),
    Global(GlobalId),
}

/// The bytes of a value that is data, padding and references as zeros, and the references in
/// the order of their places.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Constant {
    pub(crate) bytes: Vec<u8>,
    pub(crate) links: Vec<GlobalLink>,
}

impl Constant {
    /// `size` bytes that are zeros, and no reference.
    pub(crate) fn zeroed(size: u64) -> Self {
        let size = usize::try_from(size).expect("data fits the memory of the machine");
        Self {
            bytes: vec![0; size],
            links: Vec::new(),
        }
    }

    /// Writes `value`, one a type can name, `at` bytes into the data.
    pub(crate) fn write_value(&mut self, program: &Program, at: u64, value: Value) {
        match value {
            Value::Str(text) => {
                self.reference(at, LinkTarget::Text(text));
                self.len(at, program.text_len(text));
            }
            value => self.put(at, value.scalar().size(), value.bits()),
        }
    }

    /// Writes a reference to the start of `target`.
    pub(crate) fn reference(&mut self, at: u64, target: LinkTarget) {
        self.links.push(GlobalLink {
            at,
            target,
            offset: 0,
        });
    }

    /// Writes the second word of the reference `at`, the number of values it refers to.
    pub(crate) fn len(&mut self, at: u64, len: u64) {
        self.put(at + Repr::PAIR_SECOND, Layout::POINTER.size, len);
    }

    /// Writes the low `size` bytes of `bits`, the low byte first.
    pub(crate) fn put(&mut self, at: u64, size: u64, bits: u64) {
        for (at, byte) in (at..at + size).zip(bits.to_le_bytes()) {
            self.bytes[usize::try_from(at).expect("inside the value's bytes")] = byte;
        }
    }
}

/// The data of a [`Global`].
#[derive(Debug, Clone, Copy)]
pub struct GlobalData<'a> {
    pub ty: TyId,
    pub bytes: &'a [u8],
    /// In the order of their places.
    pub links: &'a [GlobalLink],
}

impl Program {
    pub(crate) fn push_global(
        &mut self,
        def: Option<DefId>,
        ty: TyId,
        value: &Constant,
    ) -> GlobalId {
        let bytes_start = index::from_usize(self.global_bytes.len());
        self.global_bytes.extend_from_slice(&value.bytes);
        let links_start = index::from_usize(self.global_links.len());
        self.global_links.extend_from_slice(&value.links);
        self.globals.push(Global {
            def,
            ty,
            bytes: bytes_start..index::from_usize(self.global_bytes.len()),
            links: links_start..index::from_usize(self.global_links.len()),
        })
    }

    /// What a block of the heap held, as data: an array of numbers of the size it is aligned to.
    pub(crate) fn push_block(&mut self, align: u64, data: &Constant) {
        let width = u8::try_from(align * 8).ok().and_then(BitWidth::new);
        let int = IntType::Bits {
            signedness: Signedness::Unsigned,
            width: width.expect("a value is aligned to 8 bytes at most"),
        };
        let elem = self.types.intern(TyKind::Int(int));
        let size = u64::from(index::from_usize(data.bytes.len()));
        self.push_list(elem, size / align, data);
    }

    /// `len` values of the type `elem` as data, one after another.
    fn push_list(&mut self, elem: TyId, len: u64, values: &Constant) -> GlobalId {
        let len = self.types.values.intern(Value::Int {
            ty: IntType::Usize,
            bits: len,
        });
        let array = self.types.intern(TyKind::Array { elem, len });
        self.fill(array);
        self.push_global(None, array, values)
    }

    /// A slice of `texts` as data, of the type `ty`, a `&[&Str]`.
    pub(crate) fn push_texts(&mut self, ty: TyId, texts: &[String]) -> GlobalId {
        /// The bytes of a reference to a text or a slice: where it is, and its length.
        const REFERENCE: usize = 16;
        let text = match self.types[self.pointee(ty)] {
            TyKind::Slice(text) => text,
            other => unreachable!("{other:?} is no slice"),
        };
        let mut value = Constant::default();
        for text in texts {
            value.links.push(GlobalLink {
                at: u64::from(index::from_usize(value.bytes.len())),
                target: LinkTarget::Text(self.symbols.intern(text)),
                offset: 0,
            });
            value.bytes.extend([0; REFERENCE / 2]);
            value
                .bytes
                .extend(u64::from(index::from_usize(text.len())).to_le_bytes());
        }
        let count = u64::from(index::from_usize(texts.len()));
        let array = self.push_list(text, count, &value);
        let mut bytes = vec![0; REFERENCE / 2];
        bytes.extend(count.to_le_bytes());
        let links = vec![GlobalLink {
            at: 0,
            target: LinkTarget::Global(array),
            offset: 0,
        }];
        self.fill(ty);
        self.push_global(None, ty, &Constant { bytes, links })
    }

    pub fn global(&self, global: GlobalId) -> GlobalData<'_> {
        let Global {
            ty,
            ref bytes,
            ref links,
            ..
        } = self.globals[global];
        GlobalData {
            ty,
            bytes: &self.global_bytes[index::to_usize(bytes.start)..index::to_usize(bytes.end)],
            links: &self.global_links[index::to_usize(links.start)..index::to_usize(links.end)],
        }
    }

    /// Appends a binding's data as its path, and a constant's as its type and its bytes, then what
    /// each reference in it refers to, by its place.
    pub(crate) fn dump_global(&self, global: GlobalId, out: &mut String) {
        let written = "a `String` takes every write";
        out.push_str("const ");
        if let Some(def) = self.globals[global].def {
            write!(out, "{}", self.def_path(def)).expect(written);
            return;
        }
        let GlobalData { ty, bytes, links } = self.global(global);
        write!(out, "{} \"", self.ty_name(ty)).expect(written);
        for byte in bytes {
            write!(out, "{byte:02x}").expect(written);
        }
        out.push('"');
        for (nth, link) in links.iter().enumerate() {
            let before = if nth == 0 { " (" } else { ", " };
            write!(out, "{before}{}: ", link.at).expect(written);
            match link.target {
                LinkTarget::Text(text) => {
                    let text = ValueText {
                        value: Value::Str(text),
                        texts: &self.symbols,
                    };
                    write!(out, "{text}").expect(written);
                }
                LinkTarget::Global(global) => self.dump_global(global, out),
            }
            if link.offset > 0 {
                write!(out, " + {}", link.offset).expect(written);
            }
        }
        if !links.is_empty() {
            out.push(')');
        }
    }
}
