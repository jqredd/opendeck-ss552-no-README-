//! Runtime configuration for the SS-552 plugin.
//!
//! The SS-552's exact input codes and image format are not publicly documented, so the
//! defaults in this file are best guesses based on the Mirabox N4 family. Everything that
//! might need correcting can be overridden from a plain text file called `ss552.conf`
//! that sits next to the plugin executable, so no rebuild is needed to calibrate.

use std::{collections::HashMap, fs, sync::LazyLock};

use mirajazz::types::{ImageFormat, ImageMirroring, ImageMode, ImageRotation};

use crate::mappings::{ENCODER_COUNT, KEY_COUNT};

/// Number of image slots the device has (keys plus touch strip segments).
const MAX_SLOTS: usize = 15;

/// OpenDeck positions for the pictures above the knobs are sent as `STRIP_BASE` + knob number.
pub const STRIP_BASE: u8 = 100;

/// What a raw input code coming from the device means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A normal button (0-based OpenDeck key index)
    Key(usize),
    /// An encoder / knob being pressed (0-based encoder index)
    EncoderPress(usize),
    /// An encoder / knob being turned (0-based encoder index, direction -1 or 1)
    EncoderTwist(usize, i8),
}

#[derive(Debug, Clone)]
pub struct Config {
    /// HID usage page and usage id of the interface used to talk to the device
    pub usage_page: u16,
    pub usage_id: u16,
    pub protocol_version: usize,
    /// Seconds between "still here" heartbeats sent to the device, 0 to turn them off
    pub keep_alive_seconds: u64,
    /// Draw a numbered picture on every device slot shortly after connecting (for calibration)
    pub test_pattern: bool,
    pub image_size: usize,
    pub rotation: ImageRotation,
    pub mirror: ImageMirroring,
    /// `image_order[opendeck_key]` is the slot on the device that key's image is sent to
    pub image_order: [u8; KEY_COUNT],
    /// `strip_slots[knob]` is the slot on the device that the picture above that knob goes to
    pub strip_slots: [u8; ENCODER_COUNT],
    pub inputs: HashMap<u8, Input>,
}

pub static CONFIG: LazyLock<Config> = LazyLock::new(Config::load);

impl Default for Config {
    fn default() -> Self {
        let mut inputs = HashMap::new();

        // Ten LCD keys, two rows of five, reported as codes 1..=10 in reading order (guess)
        for i in 0..KEY_COUNT {
            inputs.insert(i as u8 + 1, Input::Key(i));
        }

        // Knob rotation, measured on the SS-552 (knobs left to right). Which code of each
        // pair is "left" follows the N3/AKP03 convention (lower code = left); if a dial
        // turns the wrong way in OpenDeck, swap the pair with `twist` lines in ss552.conf.
        for (encoder, (left, right)) in [(0xA0, 0xA1), (0x50, 0x51), (0x90, 0x91), (0x70, 0x71)]
            .into_iter()
            .enumerate()
        {
            inputs.insert(left, Input::EncoderTwist(encoder, -1));
            inputs.insert(right, Input::EncoderTwist(encoder, 1));
        }

        // Knob push, measured on the SS-552 (knobs left to right)
        for (encoder, code) in [0x37u8, 0x35, 0x33, 0x36].into_iter().enumerate() {
            inputs.insert(code, Input::EncoderPress(encoder));
        }

        // Measured with the test pattern: the top row is slots 10 11 12 13 14 and the
        // bottom row is slots 5 to 9. Slots 0 to 4 are the touch strip.
        let image_order: [u8; KEY_COUNT] = [10, 11, 12, 13, 14, 5, 6, 7, 8, 9];

        Self {
            usage_page: 65440,
            usage_id: 1,
            protocol_version: 3,
            keep_alive_seconds: 15,
            test_pattern: false,
            image_size: 112,
            rotation: ImageRotation::Rot180,
            mirror: ImageMirroring::None,
            image_order,
            strip_slots: [0, 1, 2, 3],
            inputs,
        }
    }
}

impl Config {
    pub fn image_format(&self) -> ImageFormat {
        ImageFormat {
            mode: ImageMode::JPEG,
            size: (self.image_size, self.image_size),
            rotation: self.rotation,
            mirror: self.mirror,
        }
    }

    /// Converts an OpenDeck key index to the slot on the device
    ///
    /// Keys at or above `STRIP_BASE` are the pictures above the knobs (`STRIP_BASE` + knob).
    pub fn opendeck_to_device(&self, key: u8) -> u8 {
        if key >= STRIP_BASE {
            let knob = (key - STRIP_BASE) as usize;
            return self.strip_slots.get(knob).copied().unwrap_or(0);
        }
        self.image_order.get(key as usize).copied().unwrap_or(key)
    }

    /// Loads `ss552.conf` from next to the executable, falling back to defaults
    fn load() -> Self {
        let path = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("ss552.conf")));

        let Some(path) = path else {
            log::warn!("Could not work out where the executable is, using default config");
            return Self::default();
        };

        match fs::read_to_string(&path) {
            Ok(text) => match Self::parse(&text) {
                Ok(config) => {
                    log::info!("Loaded config from {}", path.display());
                    log::info!("Config in use: {:?}", config);
                    config
                }
                Err(err) => {
                    log::error!(
                        "Bad config file {}: {}. Using defaults instead.",
                        path.display(),
                        err
                    );
                    Self::default()
                }
            },
            Err(_) => {
                log::info!("No config file at {}, using defaults", path.display());
                Self::default()
            }
        }
    }

    /// Parses the text of a config file on top of the defaults
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut config = Self::default();

        for (n, raw_line) in text.lines().enumerate() {
            let line_no = n + 1;
            let line = raw_line.split('#').next().unwrap_or("").trim();

            if line.is_empty() {
                continue;
            }

            // `ignore 0x40` has no value; every other setting is `name = value`
            let (name, value) = line.split_once('=').unwrap_or((line, ""));
            let name: Vec<&str> = name.split_whitespace().collect();
            let value: Vec<&str> = value.split_whitespace().collect();

            let err = |msg: &str| format!("line {line_no}: {msg}");

            match name.as_slice() {
                ["protocol_version"] => {
                    config.protocol_version = match value.as_slice() {
                        ["2"] => 2,
                        ["3"] => 3,
                        _ => return Err(err("protocol_version must be 2 or 3")),
                    };
                }
                ["keep_alive_seconds"] => {
                    config.keep_alive_seconds = parse_num(value.first().copied())
                        .filter(|n| *n <= 3600)
                        .ok_or_else(|| err("keep_alive_seconds must be 0 to 3600"))?
                        as u64;
                }
                ["test_pattern"] => {
                    config.test_pattern = match value.as_slice() {
                        ["on"] => true,
                        ["off"] => false,
                        _ => return Err(err("test_pattern must be on or off")),
                    };
                }
                ["usage_page"] => {
                    config.usage_page = parse_num(value.first().copied())
                        .and_then(|n| u16::try_from(n).ok())
                        .ok_or_else(|| err("usage_page must be a number up to 65535"))?;
                }
                ["usage_id"] => {
                    config.usage_id = parse_num(value.first().copied())
                        .and_then(|n| u16::try_from(n).ok())
                        .ok_or_else(|| err("usage_id must be a number up to 65535"))?;
                }
                ["image_size"] => {
                    let size = parse_num(value.first().copied())
                        .ok_or_else(|| err("image_size must be a number"))?;
                    if !(16..=512).contains(&size) {
                        return Err(err("image_size must be between 16 and 512"));
                    }
                    config.image_size = size as usize;
                }
                ["rotation"] => {
                    config.rotation = match value.as_slice() {
                        ["0"] => ImageRotation::Rot0,
                        ["90"] => ImageRotation::Rot90,
                        ["180"] => ImageRotation::Rot180,
                        ["270"] => ImageRotation::Rot270,
                        _ => return Err(err("rotation must be 0, 90, 180 or 270")),
                    };
                }
                ["mirror"] => {
                    config.mirror = match value.as_slice() {
                        ["none"] => ImageMirroring::None,
                        ["x"] => ImageMirroring::X,
                        ["y"] => ImageMirroring::Y,
                        ["both"] => ImageMirroring::Both,
                        _ => return Err(err("mirror must be none, x, y or both")),
                    };
                }
                ["strip_slots"] => {
                    if value.len() != ENCODER_COUNT {
                        return Err(err(&format!(
                            "strip_slots needs exactly {ENCODER_COUNT} numbers"
                        )));
                    }
                    let mut slots = [0u8; ENCODER_COUNT];
                    for (i, v) in value.iter().enumerate() {
                        let slot = parse_num(Some(v))
                            .filter(|s| (*s as usize) < MAX_SLOTS)
                            .ok_or_else(|| {
                                err(&format!("strip_slots values must be 0 to {}", MAX_SLOTS - 1))
                            })?;
                        slots[i] = slot as u8;
                    }
                    config.strip_slots = slots;
                }
                ["image_order"] => {
                    if value.len() != KEY_COUNT {
                        return Err(err(&format!(
                            "image_order needs exactly {KEY_COUNT} numbers"
                        )));
                    }
                    let mut order = [0u8; KEY_COUNT];
                    for (i, v) in value.iter().enumerate() {
                        let slot = parse_num(Some(v))
                            .filter(|s| (*s as usize) < MAX_SLOTS)
                            .ok_or_else(|| {
                                err(&format!("image_order values must be 0 to {}", MAX_SLOTS - 1))
                            })?;
                        order[i] = slot as u8;
                    }
                    config.image_order = order;
                }
                ["key", code] => {
                    let code = parse_code(code).ok_or_else(|| err("bad input code"))?;
                    let index = parse_num(value.first().copied())
                        .filter(|i| (*i as usize) < KEY_COUNT)
                        .ok_or_else(|| {
                            err(&format!("key index must be 0 to {}", KEY_COUNT - 1))
                        })?;
                    config.inputs.insert(code, Input::Key(index as usize));
                }
                ["press", code] => {
                    let code = parse_code(code).ok_or_else(|| err("bad input code"))?;
                    let index = parse_num(value.first().copied())
                        .filter(|i| (*i as usize) < ENCODER_COUNT)
                        .ok_or_else(|| {
                            err(&format!("encoder index must be 0 to {}", ENCODER_COUNT - 1))
                        })?;
                    config.inputs.insert(code, Input::EncoderPress(index as usize));
                }
                ["twist", code] => {
                    let code = parse_code(code).ok_or_else(|| err("bad input code"))?;
                    let index = parse_num(value.first().copied())
                        .filter(|i| (*i as usize) < ENCODER_COUNT)
                        .ok_or_else(|| {
                            err(&format!("encoder index must be 0 to {}", ENCODER_COUNT - 1))
                        })?;
                    let dir = match value.get(1).copied() {
                        Some("-1") => -1,
                        Some("1") | Some("+1") => 1,
                        _ => return Err(err("twist direction must be -1 or 1")),
                    };
                    config
                        .inputs
                        .insert(code, Input::EncoderTwist(index as usize, dir));
                }
                ["ignore", code] => {
                    let code = parse_code(code).ok_or_else(|| err("bad input code"))?;
                    config.inputs.remove(&code);
                }
                _ => return Err(err(&format!("unknown setting `{}`", name.join(" ")))),
            }
        }

        Ok(config)
    }
}

fn parse_num(s: Option<&str>) -> Option<u32> {
    let s = s?;
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

fn parse_code(s: &str) -> Option<u8> {
    parse_num(Some(s)).and_then(|n| u8::try_from(n).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_every_key_and_knob() {
        let c = Config::default();
        for i in 0..KEY_COUNT {
            assert_eq!(c.inputs.get(&(i as u8 + 1)), Some(&Input::Key(i)));
        }
        assert_eq!(c.inputs.get(&0xA0), Some(&Input::EncoderTwist(0, -1)));
        assert_eq!(c.inputs.get(&0x90), Some(&Input::EncoderTwist(2, -1)));
        assert_eq!(c.inputs.get(&0x37), Some(&Input::EncoderPress(0)));
        assert_eq!(c.inputs.get(&0x71), Some(&Input::EncoderTwist(3, 1)));
        assert_eq!(c.inputs.get(&0x36), Some(&Input::EncoderPress(3)));
        // No two inputs may share a code
        assert_eq!(c.inputs.len(), KEY_COUNT + 8 + 4);
    }

    #[test]
    fn shipped_config_file_parses_and_changes_nothing() {
        let shipped = Config::parse(include_str!("../ss552.conf")).unwrap();
        let default = Config::default();
        assert_eq!(shipped.protocol_version, default.protocol_version);
        assert_eq!(shipped.image_size, default.image_size);
        assert_eq!(shipped.keep_alive_seconds, default.keep_alive_seconds);
        assert_eq!(shipped.test_pattern, default.test_pattern);
        assert_eq!(shipped.usage_page, default.usage_page);
        assert_eq!(shipped.usage_id, default.usage_id);
        assert_eq!(shipped.image_order, default.image_order);
        assert_eq!(shipped.inputs, default.inputs);
    }

    #[test]
    fn empty_and_comment_only_files_keep_defaults() {
        let c = Config::parse("# nothing here\n\n   # still nothing\n").unwrap();
        assert_eq!(c.image_size, 112);
        assert_eq!((c.usage_page, c.usage_id), (65440, 1));
        assert_eq!(c.keep_alive_seconds, 15);
        assert!(!c.test_pattern);
        assert_eq!(c.protocol_version, 3);
    }

    #[test]
    fn overrides_apply() {
        let c = Config::parse(
            "image_size = 126  # bigger\nrotation = 90\nmirror = x\nprotocol_version = 2\n\
             key 0x20 = 4\ntwist 0xA0 = 2 -1\npress 0x40 = 1\nignore 0x01\n",
        )
        .unwrap();
        assert_eq!(c.image_size, 126);
        assert_eq!(c.protocol_version, 2);
        assert!(matches!(c.rotation, ImageRotation::Rot90));
        assert!(matches!(c.mirror, ImageMirroring::X));
        assert_eq!(c.inputs.get(&0x20), Some(&Input::Key(4)));
        assert_eq!(c.inputs.get(&0xA0), Some(&Input::EncoderTwist(2, -1)));
        assert_eq!(c.inputs.get(&0x40), Some(&Input::EncoderPress(1)));
        assert_eq!(c.inputs.get(&0x01), None);
    }

    #[test]
    fn strip_slots_default_and_validation() {
        let c = Config::default();
        assert_eq!(c.opendeck_to_device(STRIP_BASE + 2), 2);
        let custom = Config::parse("strip_slots = 1 2 3 4").unwrap();
        assert_eq!(custom.opendeck_to_device(STRIP_BASE), 1);
        assert!(Config::parse("strip_slots = 1 2 3").is_err());
        assert!(Config::parse("strip_slots = 1 2 3 15").is_err());
    }

    #[test]
    fn image_order_is_validated() {
        let ok = Config::parse("image_order = 5 6 7 8 9 0 1 2 3 4").unwrap();
        assert_eq!(ok.opendeck_to_device(0), 5);
        assert_eq!(ok.opendeck_to_device(9), 4);
        assert!(Config::parse("image_order = 0 1 2").is_err());
        assert!(Config::parse("image_order = 0 1 2 3 4 5 6 7 8 14").is_ok());
        assert!(Config::parse("image_order = 0 1 2 3 4 5 6 7 8 15").is_err());
    }

    #[test]
    fn bad_input_is_rejected_with_a_line_number() {
        let e = Config::parse("rotation = 45").unwrap_err();
        assert!(e.starts_with("line 1"), "{e}");
        let e = Config::parse("\nfoo = 1").unwrap_err();
        assert!(e.starts_with("line 2"), "{e}");
        assert!(Config::parse("key 0x1ff = 1").is_err());
        assert!(Config::parse("key 0x01 = 10").is_err());
        assert!(Config::parse("twist 0x90 = 0 2").is_err());
        assert!(Config::parse("image_size = 4").is_err());
        assert!(Config::parse("image_size").is_err());
        assert!(Config::parse("usage_page = 70000").is_err());
        assert!(Config::parse("test_pattern = maybe").is_err());
        assert!(Config::parse("test_pattern = on").unwrap().test_pattern);
        assert!(!Config::parse("test_pattern = off").unwrap().test_pattern);
        assert!(Config::parse("keep_alive_seconds = 99999").is_err());
        assert_eq!(Config::parse("keep_alive_seconds = 0").unwrap().keep_alive_seconds, 0);
        assert_eq!(Config::parse("keep_alive_seconds = 30").unwrap().keep_alive_seconds, 30);
        assert_eq!(Config::parse("usage_page = 0xFF00").unwrap().usage_page, 0xFF00);
        assert!(Config::parse("protocol_version =").is_err());
    }
}
