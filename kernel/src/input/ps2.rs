use x86_64::instructions::port::Port;

const DATA: u16 = 0x60;
const STATUS_CMD: u16 = 0x64;

const MOUSE_IDENTIFY: u8 = 0xF2;
const MOUSE_SAMPLE_RATE: u8 = 0xF3;
const MOUSE_REPORT: u8 = 0xF4;
const MOUSE_DEFAULTS: u8 = 0xF6;
const WHEEL_KNOCK: [u8; 3] = [200, 100, 80];
const WHEEL_MOUSE_ID: u8 = 3;
const MOUSE_READY: u8 = 0xAA;
const RESET_PATIENCE: usize = 8;

pub fn read_status() -> u8 {
    unsafe {
        let mut status: Port<u8> = Port::new(STATUS_CMD);
        status.read()
    }
}

pub fn read_data() -> u8 {
    unsafe {
        let mut data: Port<u8> = Port::new(DATA);
        data.read()
    }
}

pub fn init() {
    unsafe {
        let mut cmd: Port<u8> = Port::new(STATUS_CMD);
        let mut data: Port<u8> = Port::new(DATA);

        wait_write();
        cmd.write(0xAD);
        wait_write();
        cmd.write(0xA7);

        let mut drain = Port::<u8>::new(DATA);
        let mut status_in = Port::<u8>::new(STATUS_CMD);
        for _ in 0..32 {
            if status_in.read() & 0x01 == 0 { break; }
            let _ = drain.read();
        }

        wait_write();
        cmd.write(0x20);
        wait_read();
        let mut config = data.read();
        config |= 0b0100_0011;
        wait_write();
        cmd.write(0x60);
        wait_write();
        data.write(config);

        wait_write();
        cmd.write(0xAE);
        wait_write();
        cmd.write(0xA8);

        write_to_mouse(0xFF);
        for _ in 0..RESET_PATIENCE {
            if read_aux_with_timeout() == Some(MOUSE_READY) {
                let _ = read_aux_with_timeout();
                break;
            }
        }

        write_to_mouse(MOUSE_DEFAULTS);
        for rate in WHEEL_KNOCK {
            set_sample_rate(rate);
        }
        write_to_mouse(MOUSE_IDENTIFY);
        if read_aux_with_timeout() == Some(WHEEL_MOUSE_ID) {
            super::mouse::enable_wheel();
            crate::serial_println!("[ps2] mouse has a wheel");
        }
        set_sample_rate(200);
        write_to_mouse(MOUSE_REPORT);
    }
}

unsafe fn wait_write() {
    let mut status: Port<u8> = Port::new(STATUS_CMD);
    for _ in 0..100_000 {
        if status.read() & 0x02 == 0 { return; }
    }
    crate::serial_println!("[ps2] timeout waiting for controller write-ready");
}

unsafe fn wait_read() {
    let mut status: Port<u8> = Port::new(STATUS_CMD);
    for _ in 0..100_000 {
        if status.read() & 0x01 != 0 { return; }
    }
    crate::serial_println!("[ps2] timeout waiting for controller data");
}

unsafe fn read_aux_with_timeout() -> Option<u8> {
    let mut status: Port<u8> = Port::new(STATUS_CMD);
    let mut data: Port<u8> = Port::new(DATA);
    for _ in 0..100_000 {
        let st = status.read();
        if st & 0x01 != 0 {
            let byte = data.read();
            if st & 0x20 != 0 {
                return Some(byte);
            }
        }
    }
    None
}

unsafe fn set_sample_rate(rate: u8) {
    write_to_mouse(MOUSE_SAMPLE_RATE);
    write_to_mouse(rate);
}

unsafe fn write_to_mouse(byte: u8) {
    let mut cmd: Port<u8> = Port::new(STATUS_CMD);
    let mut data: Port<u8> = Port::new(DATA);
    wait_write();
    cmd.write(0xD4);
    wait_write();
    data.write(byte);
    let _ = read_aux_with_timeout();
}
