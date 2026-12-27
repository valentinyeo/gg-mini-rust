use crate::protocol::{
    color_report, parse_firmware, parse_shape, parse_switch, Command, Shape, Slot, COMMAND_PAGE,
    COMMAND_REPORT, EVENT_PAGE, PRODUCT_ID, TESTED_FIRMWARE, VENDOR_ID,
};
use hidapi::{HidApi, HidDevice};
use std::{
    error::Error,
    fs::{self, File},
    io::Write,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const RECONNECT_DELAY: Duration = Duration::from_secs(3);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// The keyboard starts its own lighting on a switch. A second frame wins if that
/// happens after the first one.
const REPAINT_DELAY_MS: i32 = 300;
const WAIT_FOREVER: i32 = -1;

pub fn run() {
    let mut log = Log::open();
    let mut slot = Slot::Office;
    let mut last_error = String::new();
    loop {
        if let Err(error) = follow_profiles(&mut slot, &mut log) {
            let error = error.to_string();
            if error != last_error {
                log.line(&format!("waiting for keyboard: {error}"));
                last_error = error;
            }
        }
        sleep(RECONNECT_DELAY);
    }
}

/// Runs until the keyboard goes away. `slot` survives a reconnect.
fn follow_profiles(slot: &mut Slot, log: &mut Log) -> Result<()> {
    let api = HidApi::new()?;
    let events = open(&api, EVENT_PAGE)?;
    let commands = open(&api, COMMAND_PAGE)?;

    let firmware = parse_firmware(&query(&commands, Command::Firmware)?);
    if firmware != TESTED_FIRMWARE {
        return Err(format!("firmware {firmware} is untested, expected {TESTED_FIRMWARE}").into());
    }
    let shape = parse_shape(&query(&commands, Command::Shape)?);

    // The keyboard cannot be asked which slot is active, so select one.
    query(&commands, Command::Activate(*slot))?;
    log.line(&format!("connected: firmware {firmware}, {shape:?}, {slot:?}"));
    paint(&commands, shape, *slot)?;

    let mut timeout = REPAINT_DELAY_MS;
    let mut event = [0; 64];
    loop {
        let length = events.read_timeout(&mut event, timeout)?;
        if length == 0 {
            paint(&commands, shape, *slot)?;
            timeout = WAIT_FOREVER;
            continue;
        }
        let event = &event[..length];
        log.line(&format!("event {:02x?}", &event[..length.min(4)]));
        if let Some(switched) = parse_switch(event) {
            *slot = switched;
            paint(&commands, shape, *slot)?;
            log.line(&format!("painted {slot:?}"));
            timeout = REPAINT_DELAY_MS;
        }
    }
}

fn open(api: &HidApi, usage_page: u16) -> Result<HidDevice> {
    let info = api
        .device_list()
        .find(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == PRODUCT_ID
                && info.usage_page() == usage_page
        })
        .ok_or("Apex Pro Mini not found")?;
    Ok(info.open_device(api)?)
}

fn paint(commands: &HidDevice, shape: Shape, slot: Slot) -> Result<()> {
    Ok(commands.send_feature_report(&color_report(shape, slot.color()))?)
}

/// Sends a command and returns the reply without its opcode and status bytes.
fn query(commands: &HidDevice, command: Command) -> Result<Vec<u8>> {
    if commands.write(&command.report())? != COMMAND_REPORT {
        return Err(format!("{command:?} was cut short").into());
    }
    let deadline = Instant::now() + REPLY_TIMEOUT;
    let mut reply = [0; 64];
    while Instant::now() < deadline {
        let length = commands.read_timeout(&mut reply, 100)?;
        match &reply[..length] {
            [opcode, 0, payload @ ..] if *opcode == command.opcode() => return Ok(payload.to_vec()),
            [opcode, status, ..] if *opcode == command.opcode() => {
                return Err(format!("{command:?} refused with status {status:02x}").into())
            }
            _ => {}
        }
    }
    Err(format!("{command:?} got no reply").into())
}

/// `%LOCALAPPDATA%\gg-mini\log.txt`, restarted on every launch. Logging never
/// stops the app.
struct Log {
    file: Option<File>,
    started: Instant,
}

impl Log {
    fn open() -> Log {
        let file = std::env::var_os("LOCALAPPDATA").and_then(|base| {
            let folder = PathBuf::from(base).join("gg-mini");
            fs::create_dir_all(&folder).ok()?;
            File::create(folder.join("log.txt")).ok()
        });
        Log { file, started: Instant::now() }
    }

    fn line(&mut self, text: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "{:>9.3}s {text}", self.started.elapsed().as_secs_f32());
        }
    }
}
