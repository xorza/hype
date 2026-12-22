use alloc::vec::Vec;

/// The bytes of a file, written from its start.
#[derive(Debug, Default)]
pub(crate) struct File {
    pub(crate) bytes: Vec<u8>,
}

/// A length as a file states one. Lossless: no host of the compiler has a `usize` wider
/// than 64 bits.
pub(crate) const fn len(bytes: &[u8]) -> u64 {
    bytes.len() as u64
}

/// A number low byte first, as each format here states its own, unless named `_be`: the high
/// byte first, as a Mach-O signature does.
impl File {
    pub(crate) fn len(&self) -> u64 {
        len(&self.bytes)
    }

    pub(crate) fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub(crate) fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    pub(crate) fn u32_be(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    pub(crate) fn u64_be(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_be_bytes());
    }

    /// A number in groups of 7 bits, the lowest first, each but the last with its high bit
    /// set, as DWARF has them.
    pub(crate) fn uleb(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.u8(value.to_le_bytes()[0] | 0x80);
            value >>= 7;
        }
        self.u8(value.to_le_bytes()[0]);
    }

    /// As [`uleb`](Self::uleb), the highest bit of the last group the number's sign.
    pub(crate) fn sleb(&mut self, mut value: i64) {
        while !(-0x40..0x40).contains(&value) {
            self.u8(value.to_le_bytes()[0] | 0x80);
            value >>= 7;
        }
        self.u8(value.to_le_bytes()[0] & 0x7f);
    }

    /// A text, and the zero that ends it.
    pub(crate) fn str(&mut self, text: &str) {
        debug_assert!(!text.contains('\0'), "{text:?}");
        self.bytes(text.as_bytes());
        self.u8(0);
    }

    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Zeros up to an offset, which is not before the end.
    pub(crate) fn pad_to(&mut self, offset: u64) {
        assert!(self.len() <= offset);
        let len = usize::try_from(offset).expect("a file a host builds fits its memory");
        self.bytes.resize(len, 0);
    }
}

/// The bytes of numbers low byte first, each given with how many bytes it takes: zeros
/// past the eighth.
#[cfg(test)]
pub(crate) fn le(fields: &[(u64, usize)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &(value, width) in fields {
        let value = value.to_le_bytes();
        let low = width.min(value.len());
        assert!(value[low..].iter().all(|&byte| byte == 0), "{value:?}");
        bytes.extend_from_slice(&value[..low]);
        bytes.resize(bytes.len() + width - low, 0);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of DWARF 5's figures C.1 and C.2.
    #[test]
    fn a_number_takes_the_groups_it_needs() {
        let mut file = File::default();
        for value in [2, 127, 128, 129, 12857] {
            file.uleb(value);
        }
        assert_eq!(file.bytes, [2, 127, 0x80, 1, 0x81, 1, 0xb9, 0x64]);

        let mut file = File::default();
        for value in [2, -2, 127, -127, 128, -128, 129, -129] {
            file.sleb(value);
        }
        let expected = [
            2, 0x7e, 0xff, 0, 0x81, 0x7f, 0x80, 1, 0x80, 0x7f, 0x81, 1, 0xff, 0x7e,
        ];
        assert_eq!(file.bytes, expected);
    }
}
