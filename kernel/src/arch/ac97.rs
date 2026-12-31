use alloc::alloc::{alloc_zeroed, Layout};
use x86_64::instructions::port::Port;

use super::pci::Device;
use crate::mem;

const INTEL_82801AA: u32 = 0x2415_8086;
const MASTER_VOLUME: u16 = 0x02;
const PCM_VOLUME: u16 = 0x18;
const EXTENDED_CONTROL: u16 = 0x2A;
const DAC_RATE: u16 = 0x2C;
const VARIABLE_RATE: u16 = 1;
const LOUDEST: u16 = 0x0000;
const UNITY_GAIN: u16 = 0x0808;

const OUT_TABLE: u16 = 0x10;
const OUT_CURRENT: u16 = 0x14;
const OUT_LAST: u16 = 0x15;
const OUT_CONTROL: u16 = 0x1B;
const GLOBAL_CONTROL: u16 = 0x2C;
const RUN: u8 = 1;
const RESET: u8 = 2;
const OUT_OF_RESET: u32 = 2;

const BUFFERS: usize = 32;
const BUFFER_SAMPLES: usize = 512;
const BUFFER_BYTES: usize = BUFFER_SAMPLES * 2;
const LEAD: u8 = 5;
const PAGE: usize = 4096;
const RESET_PATIENCE: usize = 100_000;

#[repr(C)]
struct Descriptor {
    address: u32,
    samples: u16,
    flags: u16,
}

pub struct Ac97 {
    bus: u16,
    ring: *mut i16,
    table: u32,
    next: u8,
    running: bool,
}

unsafe impl Send for Ac97 {}

fn write8(port: u16, value: u8) {
    unsafe { Port::<u8>::new(port).write(value) };
}

fn write16(port: u16, value: u16) {
    unsafe { Port::<u16>::new(port).write(value) };
}

fn write32(port: u16, value: u32) {
    unsafe { Port::<u32>::new(port).write(value) };
}

fn read8(port: u16) -> u8 {
    unsafe { Port::<u8>::new(port).read() }
}

fn read16(port: u16) -> u16 {
    unsafe { Port::<u16>::new(port).read() }
}

fn low_address(at: *const u8) -> Option<u32> {
    mem::physical_of(at as u64).and_then(|address| u32::try_from(address).ok())
}

impl Ac97 {
    pub fn find(rate: u32) -> Option<Self> {
        let device = Device::find(INTEL_82801AA)?;
        device.wake();
        let (mixer, bus) = (device.port_base(0), device.port_base(1));
        write32(bus + GLOBAL_CONTROL, OUT_OF_RESET);
        write16(mixer, 1);
        write16(mixer + MASTER_VOLUME, LOUDEST);
        write16(mixer + PCM_VOLUME, UNITY_GAIN);
        write16(mixer + EXTENDED_CONTROL, read16(mixer + EXTENDED_CONTROL) | VARIABLE_RATE);
        write16(mixer + DAC_RATE, rate as u16);
        if read16(mixer + DAC_RATE) as u32 != rate {
            return None;
        }

        let layout = Layout::from_size_align(PAGE + BUFFERS * BUFFER_BYTES, PAGE).ok()?;
        let memory = unsafe { alloc_zeroed(layout) };
        if memory.is_null() {
            return None;
        }
        let table = low_address(memory)?;
        for i in 0..BUFFERS {
            let address = low_address(unsafe { memory.add(PAGE + i * BUFFER_BYTES) })?;
            let descriptor = Descriptor { address, samples: BUFFER_SAMPLES as u16, flags: 0 };
            unsafe { (memory as *mut Descriptor).add(i).write_volatile(descriptor) };
        }
        let ring = unsafe { memory.add(PAGE) } as *mut i16;
        Some(Self { bus, ring, table, next: 0, running: false })
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn stop(&mut self) {
        write8(self.bus + OUT_CONTROL, 0);
        self.running = false;
    }

    pub fn start(&mut self, fill: impl FnMut(&mut [i16])) {
        write8(self.bus + OUT_CONTROL, RESET);
        for _ in 0..RESET_PATIENCE {
            if read8(self.bus + OUT_CONTROL) & RESET == 0 {
                break;
            }
        }
        write32(self.bus + OUT_TABLE, self.table);
        self.next = 0;
        self.top_up(fill);
        write8(self.bus + OUT_CONTROL, RUN);
        self.running = true;
    }

    pub fn top_up(&mut self, mut fill: impl FnMut(&mut [i16])) {
        let playing = read8(self.bus + OUT_CURRENT);
        while (self.next.wrapping_sub(playing)) % (BUFFERS as u8) < LEAD {
            let buffer = unsafe {
                core::slice::from_raw_parts_mut(self.ring.add(self.next as usize * BUFFER_SAMPLES), BUFFER_SAMPLES)
            };
            fill(buffer);
            write8(self.bus + OUT_LAST, self.next);
            self.next = (self.next + 1) % BUFFERS as u8;
        }
    }
}
