use core::sync::atomic::Ordering::Relaxed;

use x86_64::instructions::port::Port;

use super::idt::TICKS;

pub const SECTOR: usize = 512;
pub const CLUSTER: usize = 16;

const DATA: u16 = 0x1F0;
const COUNT: u16 = 0x1F2;
const LBA_LOW: u16 = 0x1F3;
const LBA_MIDDLE: u16 = 0x1F4;
const LBA_HIGH: u16 = 0x1F5;
const DRIVE: u16 = 0x1F6;
const STATUS: u16 = 0x1F7;
const CONTROL: u16 = 0x3F6;

const SECOND_DRIVE: u8 = 0xB0;
const LINEAR: u8 = 0x40;
const NO_INTERRUPTS: u8 = 2;
const BUSY: u8 = 0x80;
const BROKEN: u8 = 0x21;
const WANTS_DATA: u8 = 0x08;
const NOBODY: u8 = 0xFF;

const IDENTIFY: u8 = 0xEC;
const READ: u8 = 0x20;
const WRITE_CLUSTER: u8 = 0xC5;
const SET_CLUSTER: u8 = 0xC6;
const FLUSH: u8 = 0xE7;

const SERIAL_WORDS: core::ops::Range<usize> = 10..20;
const PATIENCE_TICKS: u64 = 60;
const GLANCES: usize = 200;

pub struct Disk {
    sectors: u32,
}

fn write8(port: u16, value: u8) {
    unsafe { Port::<u8>::new(port).write(value) };
}

fn read8(port: u16) -> u8 {
    unsafe { Port::<u8>::new(port).read() }
}

fn status() -> u8 {
    (0..4).for_each(|_| {
        read8(CONTROL);
    });
    read8(STATUS)
}

fn outcome() -> Option<u8> {
    let started = TICKS.load(Relaxed);
    while TICKS.load(Relaxed) - started < PATIENCE_TICKS {
        let now = status();
        if now & BUSY == 0 {
            return (now & BROKEN == 0).then_some(now);
        }
    }
    None
}

fn wait_for_data() -> bool {
    outcome().is_some_and(|now| now & WANTS_DATA != 0)
}

fn read_sector() -> [u8; SECTOR] {
    let mut data = [0; SECTOR];
    let mut port = Port::<u32>::new(DATA);
    for four in data.chunks_exact_mut(4) {
        four.copy_from_slice(&unsafe { port.read() }.to_le_bytes());
    }
    data
}

impl Disk {
    pub fn find(serial: &str) -> Option<Self> {
        write8(CONTROL, NO_INTERRUPTS);
        write8(DRIVE, SECOND_DRIVE);
        if matches!(status(), 0 | NOBODY) {
            return None;
        }
        for port in [COUNT, LBA_LOW, LBA_MIDDLE, LBA_HIGH] {
            write8(port, 0);
        }
        write8(STATUS, IDENTIFY);
        if status() == 0 || !wait_for_data() || read8(LBA_MIDDLE) != 0 || read8(LBA_HIGH) != 0 {
            return None;
        }
        let about = read_sector();
        let word = |i: usize| u16::from_le_bytes([about[i * 2], about[i * 2 + 1]]);
        let mut letters = SERIAL_WORDS.flat_map(|i| word(i).to_be_bytes()).filter(|c| *c > b' ');
        if !serial.bytes().all(|c| letters.next() == Some(c)) || letters.next().is_some() {
            return None;
        }
        write8(COUNT, CLUSTER as u8);
        write8(STATUS, SET_CLUSTER);
        outcome()?;
        Some(Self { sectors: word(60) as u32 | (word(61) as u32) << 16 })
    }

    pub fn sectors(&self) -> u32 {
        self.sectors
    }

    fn ask(&self, lba: u32, count: u8, command: u8) {
        write8(DRIVE, SECOND_DRIVE | LINEAR | (lba >> 24) as u8 & 0x0F);
        write8(COUNT, count);
        write8(LBA_LOW, lba as u8);
        write8(LBA_MIDDLE, (lba >> 8) as u8);
        write8(LBA_HIGH, (lba >> 16) as u8);
        write8(STATUS, command);
    }

    pub fn read(&self, lba: u32) -> Option<[u8; SECTOR]> {
        if lba >= self.sectors {
            return None;
        }
        self.ask(lba, 1, READ);
        wait_for_data().then(read_sector)
    }

    pub fn write(&self, lba: u32, data: &[u8]) -> bool {
        let count = data.len() / SECTOR;
        if lba + count as u32 > self.sectors || data.len() % SECTOR != 0 || !(1..=CLUSTER).contains(&count) {
            return false;
        }
        self.ask(lba, count as u8, WRITE_CLUSTER);
        if !wait_for_data() {
            return false;
        }
        let mut port = Port::<u32>::new(DATA);
        for four in data.chunks_exact(4) {
            unsafe { port.write(u32::from_le_bytes([four[0], four[1], four[2], four[3]])) };
        }
        true
    }

    pub fn flush(&self) {
        write8(STATUS, FLUSH);
    }

    pub fn is_ready(&self) -> bool {
        (0..GLANCES).any(|_| read8(CONTROL) & BUSY == 0)
    }

    pub fn has_failed(&self) -> bool {
        status() & BROKEN != 0
    }
}
