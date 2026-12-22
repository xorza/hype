use alloc::vec::Vec;

use crate::error::LinkError;
use crate::file::{File, len};

const MAGIC: &[u8; 32] = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\0\0\0";
const BLOCK_SIZE: u32 = 4096;
/// Where the directory's blocks are listed: the first past the header and the two maps of the
/// free blocks.
const DIRECTORY_MAP_BLOCK: u32 = 3;

/// The bytes of a file of streams, Microsoft's
/// [multi-stream file](https://llvm.org/docs/PDB/MsfFile.html): blocks of 4 KiB, a directory of
/// which each stream takes, and in every 4096 blocks the second and the third for a map of the
/// blocks that are free. None is: a program's file is written once.
pub(super) fn write(streams: &[Vec<u8>]) -> Result<Vec<u8>, LinkError> {
    let block_size = u64::from(BLOCK_SIZE);
    let block_count = |size: u64| size.div_ceil(block_size);
    let stream_blocks: u64 = streams.iter().map(|it| block_count(len(it))).sum();
    let directory_len = 4 * (1 + streams.len() as u64 + stream_blocks);
    let directory_blocks = block_count(directory_len);
    // The list of the directory's blocks is one block, which holds the file under 4 GiB.
    if directory_blocks * 4 > block_size {
        return Err(LinkError::TooLarge);
    }

    let mut next = DIRECTORY_MAP_BLOCK;
    let mut take = |count: u64| -> Vec<u32> {
        (0..count)
            .map(|_| {
                next += 1;
                if is_free_map(next) {
                    next += 2;
                }
                next
            })
            .collect()
    };
    let directory_places = take(directory_blocks);
    let mut directory = File::default();
    directory.u32(u32::try_from(streams.len()).expect("a dozen streams"));
    for stream in streams {
        let len = u32::try_from(stream.len()).map_err(|_| LinkError::TooLarge)?;
        directory.u32(len);
    }
    let stream_places: Vec<Vec<u32>> = streams
        .iter()
        .map(|stream| take(block_count(len(stream))))
        .collect();
    for &place in stream_places.iter().flatten() {
        directory.u32(place);
    }
    debug_assert_eq!(directory.len(), directory_len);
    let mut end = next + 1;
    if is_free_map(end) {
        // The two maps of the blocks the last one begins.
        end += 2;
    }

    let mut file = File::default();
    file.bytes(MAGIC);
    file.u32(BLOCK_SIZE);
    // The first of the two maps is the one in use.
    file.u32(1);
    file.u32(end);
    file.u32(u32::try_from(directory_len).expect("1024 blocks at most"));
    file.u32(0);
    file.u32(DIRECTORY_MAP_BLOCK);
    file.pad_to(u64::from(end) * block_size);

    let mut write_at = |block: u32, bytes: &[u8]| {
        let start = usize::try_from(u64::from(block) * block_size);
        let start = start.expect("a file a host builds fits its memory");
        file.bytes[start..start + bytes.len()].copy_from_slice(bytes);
    };
    // A bit a block, set where it is free, as what is past the file's end is, and every one of
    // the map not in use.
    let mut free = Vec::new();
    free.resize(BLOCK_SIZE as usize, 0xff);
    for (nth, first) in (0..end).step_by(BLOCK_SIZE as usize).enumerate() {
        write_at(first + 2, &free);
        // The map is one run of bits, cut among its blocks, each of which has eight times the
        // bits its place in the file would need.
        let start = nth as u64 * block_size * 8;
        let used = u64::from(end).saturating_sub(start).min(block_size * 8);
        let mut map = free.clone();
        for block in 0..used {
            let byte = usize::try_from(block / 8).expect("a byte of a block");
            map[byte] &= !(1 << (block % 8));
        }
        write_at(first + 1, &map);
    }
    let mut map = File::default();
    for &place in &directory_places {
        map.u32(place);
    }
    write_at(DIRECTORY_MAP_BLOCK, &map.bytes);
    let whole = [(&directory_places, &directory.bytes)];
    for (places, bytes) in whole.into_iter().chain(stream_places.iter().zip(streams)) {
        for (&place, part) in places.iter().zip(bytes.chunks(BLOCK_SIZE as usize)) {
            write_at(place, part);
        }
    }
    Ok(file.bytes)
}

/// Whether a block is the first of the two maps of the free blocks.
const fn is_free_map(block: u32) -> bool {
    block % BLOCK_SIZE == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The block a file of one stream of `blocks` blocks ends before.
    fn end(blocks: usize) -> u32 {
        let mut stream = Vec::new();
        stream.resize(blocks * BLOCK_SIZE as usize, 1);
        let file = write(&[stream]).unwrap();
        let end = u32::from_le_bytes(file[40..44].try_into().unwrap());
        assert_eq!(file.len(), end as usize * BLOCK_SIZE as usize);
        end
    }

    #[test]
    fn the_maps_of_the_free_blocks_are_stepped_over() {
        // The header, two maps, the directory's list, and the directory of 4 words.
        assert_eq!(end(1), 6);
        // A directory of 4095 words takes four blocks, so 4088 blocks more end at 4096.
        assert_eq!(end(4088), 4096);
        // One more is the block 4096, whose two maps are after it, and the next is past them.
        assert_eq!(end(4089), 4099);
        assert_eq!(end(4090), 4100);
    }
}
