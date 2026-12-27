use crate::game::GameState;
use crate::log::Log;
use crate::profiles::Profiles;
use crate::protocol::{
    color_report, parse_firmware, parse_shape, parse_switch, Command, Shape, Slot, COMMAND_PAGE,
    COMMAND_REPORT, EVENT_PAGE, PRODUCT_ID, TESTED_FIRMWARE, VENDOR_ID,
};
use hidapi::{HidApi, HidDevice};
use std::{
    error::Error,
    sync::{
        mpsc::{Receiver, RecvTimeoutError, Sender},
        Arc, Weak,
    },
    thread::{sleep, spawn},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const RECONNECT_DELAY: Duration = Duration::from_secs(3);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// The keyboard starts its own lighting on a switch. A second frame wins if that
/// happens after the first one.
const REPAINT_DELAY: Duration = Duration::from_millis(300);

/// Everything the app reacts to.
pub enum Message {
    Game(GameState),
    Event(Vec<u8>),
    Disconnected(String),
}

/// What must survive a reconnect.
struct State {
    slot: Slot,
    profiles: Profiles,
}

pub fn run(sender: &Sender<Message>, messages: &Receiver<Message>, log: &Log) {
    let mut state = State { slot: Slot::Office, profiles: Profiles::new() };
    let mut last_error = String::new();
    loop {
        if let Err(error) = follow_profiles(&mut state, sender, messages, log) {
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
fn follow_profiles(
    state: &mut State,
    sender: &Sender<Message>,
    messages: &Receiver<Message>,
    log: &Log,
) -> Result<()> {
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

    // Dropped when this function returns, which ends the reader too.
    let connection = Arc::new(());
    let (reader_connection, sender) = (Arc::downgrade(&connection), sender.clone());
    spawn(move || forward_events(&events, &reader_connection, &sender));

    let mut repaint = true;
    loop {
        let message = if repaint {
            messages.recv_timeout(REPAINT_DELAY)
        } else {
            messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match message {
            Ok(Message::Game(game)) => {
                log.line(&format!("Fortnite {game:?}"));
                if let Some(slot) = state.profiles.game_changed(game) {
                    state.slot = slot;
                    query(&commands, Command::Activate(slot))?;
                    paint(&commands, shape, slot)?;
                    log.line(&format!("selected {slot:?}"));
                    repaint = true;
                }
            }
            Ok(Message::Event(event)) => {
                log.line(&format!("event {:02x?}", &event[..event.len().min(4)]));
                if let Some(slot) = parse_switch(&event) {
                    state.slot = slot;
                    state.profiles.picked(slot);
                    paint(&commands, shape, slot)?;
                    log.line(&format!("painted {slot:?}"));
                    repaint = true;
                }
            }
            Ok(Message::Disconnected(error)) => return Err(error.into()),
            Err(RecvTimeoutError::Timeout) => {
                paint(&commands, shape, state.slot)?;
                repaint = false;
            }
            Err(error @ RecvTimeoutError::Disconnected) => return Err(error.into()),
        }
    }
}

/// Sleeps until the keyboard sends something. Ends with the connection.
fn forward_events(events: &HidDevice, connection: &Weak<()>, sender: &Sender<Message>) {
    let mut event = [0; 64];
    loop {
        let message = match events.read(&mut event) {
            Ok(length) => Message::Event(event[..length].to_vec()),
            Err(error) => Message::Disconnected(error.to_string()),
        };
        let ended = matches!(message, Message::Disconnected(_));
        if connection.upgrade().is_none() || sender.send(message).is_err() || ended {
            return;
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
