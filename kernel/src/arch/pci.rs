use x86_64::instructions::port::Port;

const ADDRESS: u16 = 0xCF8;
const DATA: u16 = 0xCFC;
const ENABLED: u32 = 1 << 31;
const NOBODY: u32 = 0xFFFF_FFFF;
const COMMAND: u8 = 0x04;
const FIRST_BAR: u8 = 0x10;
const PORTS_AND_BUS_MASTER: u32 = 0b101;
const SLOTS: u8 = 32;

#[derive(Copy, Clone)]
pub struct Device {
    slot: u8,
}

impl Device {
    pub fn find(id: u32) -> Option<Self> {
        (0..SLOTS).map(|slot| Device { slot }).find(|device| {
            let found = device.read(0);
            found != NOBODY && found == id
        })
    }

    fn select(&self, register: u8) {
        let mut address: Port<u32> = Port::new(ADDRESS);
        unsafe { address.write(ENABLED | (self.slot as u32) << 11 | (register & !3) as u32) };
    }

    pub fn read(&self, register: u8) -> u32 {
        self.select(register);
        let mut data: Port<u32> = Port::new(DATA);
        unsafe { data.read() }
    }

    fn write(&self, register: u8, value: u32) {
        self.select(register);
        let mut data: Port<u32> = Port::new(DATA);
        unsafe { data.write(value) };
    }

    pub fn port_base(&self, bar: u8) -> u16 {
        (self.read(FIRST_BAR + bar * 4) & !3) as u16
    }

    pub fn wake(&self) {
        self.write(COMMAND, self.read(COMMAND) | PORTS_AND_BUS_MASTER);
    }
}
