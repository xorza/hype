/// The hash of a name, one for all cases of its letters, as each table of a PDB takes it:
/// LLVM's [`hashStringV1`](https://github.com/llvm/llvm-project/blob/main/llvm/lib/DebugInfo/PDB/Native/Hash.cpp).
pub(super) fn hash(name: &[u8]) -> u32 {
    let (words, rest) = name.as_chunks::<4>();
    let mut hash = words
        .iter()
        .fold(0, |hash, &word| hash ^ u32::from_le_bytes(word));
    let (halves, rest) = rest.as_chunks::<2>();
    for &half in halves {
        hash ^= u32::from(u16::from_le_bytes(half));
    }
    for &byte in rest {
        hash ^= u32::from(byte);
    }
    hash |= 0x2020_2020;
    hash ^= hash >> 11;
    hash ^ (hash >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_hashed_by_its_words() {
        // `ab`: 0x6261 | 0x2020_2020 = 0x2020_6261, ^ >> 11 (0x0004_040c) = 0x2024_666d,
        // ^ >> 16 (0x2024) = 0x2024_4649.
        assert_eq!(hash(b"ab"), 0x2024_4649);
        assert_eq!(hash(b"AB"), hash(b"ab"));
        // Two equal words are nothing, and what remains is a half and a byte.
        assert_eq!(hash(b"mainmainab"), hash(b"ab"));
        assert_ne!(hash(b"mainmainabc"), hash(b"ab"));
        assert_eq!(hash(b""), hash(b" "));
    }
}
