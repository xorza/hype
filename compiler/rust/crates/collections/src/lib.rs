//! Typed ids and the flat containers they index. Every form of a program the compiler holds is rows
//! in these tables: a reference from one row to another is an [`Id`], never a pointer.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod bit_set;
mod fx_hasher;
mod id;
mod id_table;
pub mod index;
mod index_map;
mod interner;
mod list_pool;
mod runs;
pub mod sha256;
mod side_table;
mod slice_interner;
mod sparse_map;
mod sparse_maps;
mod str_interner;
mod table;

pub use crate::bit_set::BitSet;
pub use crate::id::Id;
pub use crate::index_map::IndexMap;
pub use crate::interner::Interner;
pub use crate::list_pool::{IdList, ListPool};
pub use crate::side_table::SideTable;
pub use crate::slice_interner::SliceInterner;
pub use crate::sparse_map::SparseMap;
pub use crate::sparse_maps::SparseMaps;
pub use crate::str_interner::StrInterner;
pub use crate::table::Table;
