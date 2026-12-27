//! USB messages for the wired SteelSeries Apex Pro Mini (1038:161E, firmware 1.19.7).
//! Byte layouts come from PROTOCOL.md in github.com/riotw/websteel-pages (0BSD).
//!
//! `Command` is the full list of short commands this app can send. The commands
//! that rewrite saved profiles (0x02, 0x03, 0xb1) are left out on purpose.

pub const VENDOR_ID: u16 = 0x1038;
pub const PRODUCT_ID: u16 = 0x161e;
pub const COMMAND_PAGE: u16 = 0xffc0;
pub const EVENT_PAGE: u16 = 0xffc1;
pub const TESTED_FIRMWARE: &str = "1.19.7";

/// Report sizes include the leading report id, which is always 0.
pub const COMMAND_REPORT: usize = 65;
pub const FEATURE_REPORT: usize = 513;

pub type Rgb = [u8; 3];

// No color uses blue: the blue LEDs under eight keys of this keyboard are failing.
const ORANGE: Rgb = [255, 80, 0];
const GREEN: Rgb = [0, 255, 0];
const YELLOW: Rgb = [255, 200, 0];

/// The on-board profile slots, in the order SteelSeries + Z steps through them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Office,
    FnBuild,
    FnNoBuild,
    OfficeB,
    OfficeC,
}

impl Slot {
    pub const ALL: [Slot; 5] = [
        Slot::Office,
        Slot::FnBuild,
        Slot::FnNoBuild,
        Slot::OfficeB,
        Slot::OfficeC,
    ];

    fn from_index(index: u8) -> Option<Slot> {
        Slot::ALL.get(usize::from(index)).copied()
    }

    pub fn color(self) -> Rgb {
        match self {
            Slot::Office | Slot::OfficeB | Slot::OfficeC => ORANGE,
            Slot::FnBuild => GREEN,
            Slot::FnNoBuild => YELLOW,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Firmware,
    Shape,
    Activate(Slot),
}

impl Command {
    pub fn opcode(self) -> u8 {
        match self {
            Command::Firmware => 0x90,
            Command::Shape => 0xf2,
            Command::Activate(_) => 0xb2,
        }
    }

    pub fn report(self) -> [u8; COMMAND_REPORT] {
        let mut report = [0; COMMAND_REPORT];
        report[1] = self.opcode();
        if let Command::Activate(slot) = self {
            report[2] = slot as u8;
        }
        report
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Ansi,
    Iso,
}

/// Payload of a `Command::Firmware` reply.
pub fn parse_firmware(payload: &[u8]) -> String {
    let text = payload.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8_lossy(text).into_owned()
}

/// Payload of a `Command::Shape` reply.
pub fn parse_shape(payload: &[u8]) -> Shape {
    if payload.first() == Some(&1) {
        Shape::Iso
    } else {
        Shape::Ansi
    }
}

/// The slot the keyboard says it just switched to, or `None` for other events.
pub fn parse_switch(event: &[u8]) -> Option<Slot> {
    match event {
        [0x02, index, ..] => Slot::from_index(*index),
        _ => None,
    }
}

/// HID codes of every lit key.
pub fn lit_keys(shape: Shape) -> Vec<u8> {
    let mut keys: Vec<u8> = (0x04..=0x27)
        .chain(0x28..=0x30)
        .chain(0x33..=0x34)
        .chain(0x36..=0x39)
        .chain(0xe0..=0xe7)
        .chain([0xf0])
        .collect();
    match shape {
        Shape::Ansi => keys.push(0x31),
        Shape::Iso => keys.extend([0x32, 0x64]),
    }
    keys
}

/// Feature report that sets every key to one color. The keyboard holds it until
/// the next profile switch or power loss.
pub fn color_report(shape: Shape, color: Rgb) -> [u8; FEATURE_REPORT] {
    let keys = lit_keys(shape);
    let mut report = [0; FEATURE_REPORT];
    report[1] = 0x40;
    report[2] = keys.len() as u8;
    for (entry, key) in report[3..].as_chunks_mut::<4>().0.iter_mut().zip(keys) {
        entry[0] = key;
        entry[1..].copy_from_slice(&color);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn each_profile_gets_its_requested_color() {
        let colors = Slot::ALL.map(Slot::color);
        assert_eq!(colors, [ORANGE, GREEN, YELLOW, ORANGE, ORANGE]);
        assert!(colors.iter().all(|[_, _, blue]| *blue == 0));
    }

    #[test]
    fn switch_events_name_the_slot_in_keyboard_order() {
        for (index, slot) in Slot::ALL.into_iter().enumerate() {
            assert_eq!(parse_switch(&[0x02, index as u8, 0]), Some(slot));
        }
    }

    #[test]
    fn other_events_do_not_change_the_color() {
        for event in [&[0x01, 2][..], &[0x0e, 1], &[0x0f, 1], &[0x02, 5], &[0x02], &[]] {
            assert_eq!(parse_switch(event), None, "{event:?}");
        }
    }

    #[test]
    fn activate_names_its_slot() {
        let report = Command::Activate(Slot::FnNoBuild).report();
        assert_eq!(report[..4], [0, 0xb2, 2, 0]);
    }

    #[test]
    fn ansi_frame_lights_the_61_keys_from_the_capture() {
        let captured: BTreeSet<u8> = (0x04..=0x27)
            .chain(0x29..=0x30)
            .chain(0x33..=0x34)
            .chain(0x36..=0x39)
            .chain(0xe0..=0xe5)
            .chain([0xe7, 0xf0, 0x28, 0x31, 0xe6])
            .collect();
        let keys = lit_keys(Shape::Ansi);
        assert_eq!(keys.len(), 61);
        assert_eq!(keys.into_iter().collect::<BTreeSet<_>>(), captured);
    }

    #[test]
    fn frame_matches_the_documented_layout() {
        let report = color_report(Shape::Ansi, [1, 2, 3]);
        assert_eq!(report[..11], [0, 0x40, 61, 0x04, 1, 2, 3, 0x05, 1, 2, 3]);
        assert!(report[3 + 61 * 4..].iter().all(|byte| *byte == 0));
        assert_eq!(color_report(Shape::Iso, [1, 2, 3])[2], 62);
    }

    #[test]
    fn replies_are_decoded() {
        assert_eq!(parse_firmware(b"1.19.7\0\0"), TESTED_FIRMWARE);
        assert_eq!(parse_shape(&[0]), Shape::Ansi);
        assert_eq!(parse_shape(&[1]), Shape::Iso);
    }
}
