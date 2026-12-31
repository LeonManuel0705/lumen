pub mod ac97;
pub mod ata;
pub mod gdt;
pub mod idt;
pub mod pci;
pub mod pic;
pub mod pit;
pub mod rtc;

use core::sync::atomic::{AtomicU64, Ordering};

pub const TICK_HZ: u32 = 60;
const CALIBRATION_TICKS: u64 = 4;

static CYCLES_PER_TICK: AtomicU64 = AtomicU64::new(0);

pub fn cycles_per_tick() -> u64 {
    CYCLES_PER_TICK.load(Ordering::Relaxed)
}

fn wait_for_tick(after: u64) -> u64 {
    loop {
        let now = idt::TICKS.load(Ordering::Relaxed);
        if now > after {
            return now;
        }
        x86_64::instructions::hlt();
    }
}

fn calibrate() {
    let first = wait_for_tick(idt::TICKS.load(Ordering::Relaxed));
    let started = cycles();
    let last = wait_for_tick(first + CALIBRATION_TICKS - 1);
    CYCLES_PER_TICK.store((cycles() - started) / (last - first), Ordering::Relaxed);
}

#[inline(always)]
pub fn cycles() -> u64 {
    unsafe { core::arch::x86_64::_rdtsc() }
}

pub fn init() {
    gdt::init();
    idt::init();
    unsafe {
        let mut pics = pic::PICS.lock();
        pics.initialize();
        pics.write_masks(0b1111_1000, 0b1110_1111);
    }
    pit::set_frequency(TICK_HZ);
    crate::input::init();
    x86_64::instructions::interrupts::enable();
    calibrate();
}
