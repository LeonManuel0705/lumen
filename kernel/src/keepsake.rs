use alloc::vec::Vec;

use crate::arch::ata::{Disk, CLUSTER, SECTOR};
use crate::pack::{Packer, Unpacker};
use crate::serial_println;

const SERIAL: &str = "LUMEN-MEMORY";
const MAGIC: &[u8; 8] = b"LUMENMEM";
const FIRST_VERSION: u32 = 1;
const VERSION: u32 = 2;
const HEADER_BYTES: usize = 28;
const PLACES: u32 = 2;
const STEPS_PER_FRAME: usize = 4;
const QUIET_FRAMES: u32 = 45;
const HURRIED_FRAMES: u32 = 6;
const LONGEST_WAIT: u32 = 300;
const MOST_REFUSALS: u32 = 5;
const MOST_SECTORS: u32 = 16_384;

#[derive(Copy, Clone)]
struct Header {
    version: u32,
    sequence: u32,
    length: u32,
    sum: u32,
}

impl Header {
    fn write(&self) -> [u8; SECTOR] {
        let mut into = Packer::default();
        into.bytes(MAGIC);
        for value in [self.version, self.sequence, self.length, self.sum] {
            into.word(value);
        }
        let mut sector = [0; SECTOR];
        let bytes = into.finish();
        sector[..bytes.len()].copy_from_slice(&bytes);
        sector[bytes.len()..HEADER_BYTES].copy_from_slice(&sum_of(&bytes).to_le_bytes());
        sector
    }

    fn read(sector: &[u8]) -> Option<Self> {
        let mut from = Unpacker::new(sector);
        let known = from.bytes(MAGIC.len())? == MAGIC;
        let header = Self { version: from.word()?, sequence: from.word()?, length: from.word()?, sum: from.word()? };
        let known = known && (FIRST_VERSION..=VERSION).contains(&header.version);
        (known && from.word()? == sum_of(&sector[..HEADER_BYTES - 4])).then_some(header)
    }
}

fn sum_of(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811C_9DC5, |sum: u32, byte| (sum ^ *byte as u32).wrapping_mul(0x0100_0193))
}

enum Step {
    Content(usize),
    Settle,
    Header,
    Finish,
    Confirm,
}

struct Writing {
    content: Vec<u8>,
    header: Header,
    step: Step,
    asked: bool,
}

pub struct Memory {
    pub content: Vec<u8>,
    pub counts_apps: bool,
}

pub struct Keepsake {
    disk: Option<Disk>,
    sequence: u32,
    last_sum: Option<u32>,
    writing: Option<Writing>,
    quiet: u32,
    waited: u32,
    stirred: bool,
    refusals: u32,
}

impl Keepsake {
    pub fn open() -> Self {
        let disk = Disk::find(SERIAL);
        if disk.is_none() {
            serial_println!("[keepsake] no memory disk, everything starts fresh");
        }
        Self { disk, sequence: 0, last_sum: None, writing: None, quiet: 0, waited: 0, stirred: false, refusals: 0 }
    }

    fn room(disk: &Disk) -> u32 {
        disk.sectors() / PLACES
    }

    fn fits(disk: &Disk, bytes: usize) -> bool {
        bytes.div_ceil(SECTOR) < Self::room(disk).min(MOST_SECTORS) as usize
    }

    fn load(disk: &Disk, place: u32, header: Header) -> Option<Vec<u8>> {
        let sectors = (header.length as usize).div_ceil(SECTOR);
        if !Self::fits(disk, header.length as usize) {
            return None;
        }
        let start = place * Self::room(disk) + 1;
        let mut content = Vec::with_capacity(sectors * SECTOR);
        for i in 0..sectors as u32 {
            content.extend_from_slice(&disk.read(start + i)?);
        }
        content.truncate(header.length as usize);
        (sum_of(&content) == header.sum).then_some(content)
    }

    pub fn recall(&mut self) -> Option<Memory> {
        let disk = self.disk.as_ref()?;
        let mut found: Vec<(u32, Header)> = (0..PLACES)
            .filter_map(|place| Some((place, Header::read(&disk.read(place * Self::room(disk))?)?)))
            .collect();
        found.sort_by(|(_, a), (_, b)| (a.sequence.wrapping_sub(b.sequence) as i32).cmp(&0).reverse());
        for (place, header) in found {
            let Some(content) = Self::load(disk, place, header) else {
                serial_println!("[keepsake] memory {} is damaged, trying the one before", header.sequence);
                continue;
            };
            serial_println!("[keepsake] recalled {} bytes from memory {}", content.len(), header.sequence);
            self.sequence = header.sequence;
            self.last_sum = Some(header.sum);
            return Some(Memory { content, counts_apps: header.version > FIRST_VERSION });
        }
        serial_println!("[keepsake] the memory is empty");
        None
    }

    pub fn tend(&mut self, stirred: bool, hurried: bool, compose: impl FnOnce() -> Option<Vec<u8>>) {
        if self.disk.is_none() {
            return;
        }
        self.stirred |= stirred;
        self.quiet = if stirred { 0 } else { self.quiet.saturating_add(1) };
        self.waited = if self.stirred { self.waited + 1 } else { 0 };
        if self.writing.is_some() {
            self.write_on();
            return;
        }
        let patience = if hurried { HURRIED_FRAMES } else { QUIET_FRAMES };
        if !self.stirred || self.quiet < patience && self.waited < LONGEST_WAIT {
            return;
        }
        self.stirred = false;
        self.waited = 0;
        if let Some(content) = compose() {
            self.begin(content);
        }
    }

    fn begin(&mut self, mut content: Vec<u8>) {
        let Some(disk) = self.disk.as_ref() else { return };
        let sum = sum_of(&content);
        if self.last_sum == Some(sum) {
            return;
        }
        if !Self::fits(disk, content.len()) {
            serial_println!("[keepsake] {} bytes do not fit, keeping the last memory", content.len());
            return;
        }
        let header = Header { version: VERSION, sequence: self.sequence.wrapping_add(1), length: content.len() as u32, sum };
        content.resize(content.len().next_multiple_of(SECTOR), 0);
        self.writing = Some(Writing { content, header, step: Step::Content(0), asked: false });
    }

    fn write_on(&mut self) {
        let (Some(disk), Some(writing)) = (self.disk.as_ref(), self.writing.as_mut()) else { return };
        let start = writing.header.sequence % PLACES * Self::room(disk);
        let mut fine = true;
        for _ in 0..STEPS_PER_FRAME {
            if !disk.is_ready() {
                return;
            }
            fine = !(writing.asked && disk.has_failed());
            if !fine {
                break;
            }
            writing.asked = true;
            writing.step = match writing.step {
                Step::Content(at) if at < writing.content.len() => {
                    let end = writing.content.len().min(at + CLUSTER * SECTOR);
                    fine = disk.write(start + 1 + (at / SECTOR) as u32, &writing.content[at..end]);
                    Step::Content(end)
                }
                Step::Content(_) => {
                    disk.flush();
                    Step::Settle
                }
                Step::Settle => Step::Header,
                Step::Header => {
                    fine = disk.write(start, &writing.header.write());
                    Step::Finish
                }
                Step::Finish => {
                    disk.flush();
                    Step::Confirm
                }
                Step::Confirm => {
                    serial_println!("[keepsake] saved {} bytes as memory {}", writing.header.length, writing.header.sequence);
                    self.sequence = writing.header.sequence;
                    self.last_sum = Some(writing.header.sum);
                    self.refusals = 0;
                    self.writing = None;
                    return;
                }
            };
        }
        if !fine {
            serial_println!("[keepsake] the memory disk refused a write");
            self.writing = None;
            self.refusals += 1;
            self.stirred |= self.refusals < MOST_REFUSALS;
            self.quiet = 0;
        }
    }
}
