use alloc::vec::Vec;

#[derive(Default)]
pub struct Packer(Vec<u8>);

impl Packer {
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub fn byte(&mut self, v: u8) {
        self.0.push(v);
    }

    pub fn flag(&mut self, v: bool) {
        self.byte(v as u8);
    }

    pub fn short(&mut self, v: i16) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn word(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    pub fn real(&mut self, v: f32) {
        self.word(v.to_bits());
    }

    pub fn parcel(&mut self, content: &[u8]) {
        self.word(content.len() as u32);
        self.bytes(content);
    }

    pub fn finish(self) -> Vec<u8> {
        self.0
    }
}

pub struct Unpacker<'a>(&'a [u8]);

impl<'a> Unpacker<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    pub fn byte(&mut self) -> Option<u8> {
        self.array::<1>().map(|b| b[0])
    }

    pub fn flag(&mut self) -> Option<bool> {
        self.byte().map(|b| b != 0)
    }

    pub fn short(&mut self) -> Option<i16> {
        self.array().map(i16::from_le_bytes)
    }

    pub fn word(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn real(&mut self, least: f32, most: f32) -> Option<f32> {
        let v = f32::from_bits(self.word()?);
        v.is_finite().then(|| v.clamp(least, most))
    }

    pub fn parcel(&mut self) -> Option<&'a [u8]> {
        let length = self.word()? as usize;
        self.bytes(length)
    }
}
