use crate::game::{Change, Watch, CHECK_INTERVAL};
use crate::log::Log;
use crate::protocol::{
    color_report, parse_firmware, parse_shape, parse_switch, Command, Shape, Slot, COMMAND_PAGE,
    COMMAND_REPORT, EVENT_PAGE, PRODUCT_ID, TESTED_FIRMWARE, VENDOR_ID,
};
use hidapi::{HidApi, HidDevice};
use std::{
    error::Error,
    thread::sleep,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const RECONNECT_DELAY: Duration = Duration::from_secs(3);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// The keyboard starts its own lighting on a switch. A second frame wins if that
/// happens after the first one.
const REPAINT_DELAY_MS: i32 = 300;

/// What must survive a reconnect.
struct State {
    slot: Slot,
    game: Watch,
}

pub fn run(log: Log) {
    let mut state = State { slot: Slot::Office, game: Watch::default() };
    let mut last_error = String::new();
    loop {
        if let Err(error) = follow_profiles(&mut state, &log) {
            let error = error.to_string();
            if error != last_error {
                log.line(&format!("waiting for keyboard: {error}"));
                last_error = error;
            }
        }
        sleep(RECONNECT_DELAY);
    }
}

/// Runs until the keyboard goes away.
fn follow_profiles(state: &mut State, log: &Log) -> Result<()> {
    let api = HidApi::new()?;
    let events = open(&api, EVENT_PAGE)?;
    let commands = open(&api, COMMAND_PAGE)?;

    let firmware = parse_firmware(&query(&commands, Command::Firmware)?);
    if firmware != TESTED_FIRMWARE {
        return Err(format!("firmware {firmware} is untested, expected {TESTED_FIRMWARE}").into());
    }
    let shape = parse_shape(&query(&commands, Command::Shape)?);

    // The keyboard cannot be asked which slot is active, so select one.
    query(&commands, Command::Activate(state.slot))?;
    log.line(&format!("connected: firmware {firmware}, {shape:?}, {:?}", state.slot));
    paint(&commands, shape, state.slot)?;

    let mut repaint = true;
    let mut next_game_check = Instant::now();
    let mut event = [0; 64];
    loop {
        if Instant::now() >= next_game_check {
            next_game_check = Instant::now() + CHECK_INTERVAL;
            if let Some(change) = state.game.check() {
                state.slot = match change {
                    Change::Started => Slot::FnBuild,
                    Change::Closed => Slot::Office,
                };
                query(&commands, Command::Activate(state.slot))?;
                paint(&commands, shape, state.slot)?;
                log.line(&format!("Fortnite {change:?}, selected {:?}", state.slot));
                repaint = true;
            }
        }

        let timeout = if repaint { REPAINT_DELAY_MS } else { CHECK_INTERVAL.as_millis() as i32 };
        let length = events.read_timeout(&mut event, timeout)?;
        if length == 0 {
            if repaint {
                paint(&commands, shape, state.slot)?;
                repaint = false;
            }
            continue;
        }
        let event = &event[..length];
        log.line(&format!("event {:02x?}", &event[..length.min(4)]));
        if let Some(slot) = parse_switch(event) {
            state.slot = slot;
            paint(&commands, shape, slot)?;
            log.line(&format!("painted {slot:?}"));
            repaint = true;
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
