use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::file::File;
use crate::pdb::hash::hash;

/// How many buckets a table has, as every reader takes it: `IPHR_HASH`.
const BUCKET_COUNT: u32 = 4096;

/// A record of the symbols' stream, as a table finds it.
#[derive(Debug, Clone, Copy)]
pub(super) struct SymbolRecord<'n> {
    pub(super) name: &'n [u8],
    /// Where it starts in the stream.
    pub(super) offset: u32,
}

/// The hash table by which a debugger finds one of `records` by its name: a run of the
/// records' places, those of a bucket side by side, and where each bucket with any starts.
///
/// LLVM's [`GSIStreamBuilder`](https://github.com/llvm/llvm-project/blob/main/llvm/lib/DebugInfo/PDB/Native/GSIStreamBuilder.cpp)
/// is the only description of it.
pub(super) fn symbol_table(records: &[SymbolRecord<'_>]) -> File {
    let mut order: Vec<(u32, &SymbolRecord<'_>)> = records
        .iter()
        .map(|record| (hash(record.name) % BUCKET_COUNT, record))
        .collect();
    // A reader stops at the first name of a bucket past the one it looks for.
    order.sort_unstable_by(|(bucket, a), (other, b)| {
        let names = bucket.cmp(other).then_with(|| cmp_names(a.name, b.name));
        names.then(a.offset.cmp(&b.offset))
    });

    // A bit for each bucket, and one for the bucket past the last, which holds none.
    let mut bitmap = vec![0_u32; BUCKET_COUNT as usize / 32 + 1];
    let mut starts = File::default();
    let mut last = None;
    for (nth, &(bucket, _)) in (0..).zip(&order) {
        if last != Some(bucket) {
            bitmap[bucket as usize / 32] |= 1 << (bucket % 32);
            // The start as an offset in the reader's memory, where a record takes 12 bytes.
            starts.u32(12 * nth);
            last = Some(bucket);
        }
    }

    let mut file = File::default();
    // The table's mark and its version, then the bytes of the records and of the buckets.
    file.u32(u32::MAX);
    file.u32(0xeffe_0000 + 19_990_810);
    let bucket_bytes = 4 * bitmap.len() + starts.bytes.len();
    for bytes in [8 * order.len(), bucket_bytes] {
        file.u32(u32::try_from(bytes).expect("fewer bytes than the records'"));
    }
    for (_, record) in order {
        // Counted from 1, and how many refer to it.
        file.u32(record.offset + 1);
        file.u32(1);
    }
    for word in bitmap {
        file.u32(word);
    }
    file.bytes(&starts.bytes);
    file
}

/// The order of the names in a bucket: a shorter one first, then by their letters with no
/// regard to case, or by their bytes where one has more than ASCII.
fn cmp_names(a: &[u8], b: &[u8]) -> Ordering {
    a.len().cmp(&b.len()).then_with(|| {
        if a.is_ascii() && b.is_ascii() {
            let [a, b] = [a, b].map(|name| name.iter().map(u8::to_ascii_lowercase));
            a.cmp(b)
        } else {
            a.cmp(b)
        }
    })
}
