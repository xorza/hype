use std::str;

/// The numbers of a file, read from a place in it on, low byte first: a panic past its end.
#[derive(Debug, Clone)]
pub(crate) struct ByteReader<'b> {
    bytes: &'b [u8],
}

impl<'b> ByteReader<'b> {
    pub(crate) fn at(bytes: &'b [u8], offset: u64) -> Self {
        Self {
            bytes: &bytes[usize::try_from(offset).unwrap()..],
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub(crate) const fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn bytes(&mut self, len: u64) -> &'b [u8] {
        let (bytes, rest) = self.bytes.split_at(usize::try_from(len).unwrap());
        self.bytes = rest;
        bytes
    }

    pub(crate) fn skip(&mut self, len: u64) {
        self.bytes(len);
    }

    pub(crate) fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }

    pub(crate) fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes(2).try_into().unwrap())
    }

    pub(crate) fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.bytes(4).try_into().unwrap())
    }

    pub(crate) fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.bytes(8).try_into().unwrap())
    }

    /// A number in groups of 7 bits, the lowest first.
    pub(crate) fn uleb(&mut self) -> u64 {
        let (value, _) = self.leb();
        value
    }

    /// As [`uleb`](Self::uleb), the highest bit of the last group the number's sign.
    pub(crate) fn sleb(&mut self) -> i64 {
        let (value, bits) = self.leb();
        let unused = 64_u32.saturating_sub(bits);
        value.cast_signed() << unused >> unused
    }

    /// A number, and how many bits its groups have.
    fn leb(&mut self) -> (u64, u32) {
        let (mut value, mut bits) = (0, 0);
        loop {
            let byte = self.u8();
            value |= u64::from(byte & 0x7f) << bits;
            bits += 7;
            if byte < 0x80 {
                return (value, bits);
            }
        }
    }

    /// A text up to the zero that ends it.
    pub(crate) fn text(&mut self) -> &'b str {
        let len = self.bytes.iter().position(|&byte| byte == 0).unwrap();
        let (text, rest) = self.bytes.split_at(len);
        self.bytes = &rest[1..];
        str::from_utf8(text).unwrap()
    }
}
