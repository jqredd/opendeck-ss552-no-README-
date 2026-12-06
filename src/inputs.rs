use mirajazz::{error::MirajazzError, types::DeviceInput};

use crate::{
    config::{CONFIG, Input},
    mappings::{ENCODER_COUNT, KEY_COUNT},
};

/// Turns a raw (code, state) pair from the device into a [DeviceInput].
///
/// Every raw code is logged, which is how the mapping can be calibrated: press each key and
/// turn each knob, then read the "Raw input" lines in the plugin log.
pub fn process_input(input: u8, state: u8) -> Result<DeviceInput, MirajazzError> {
    log::info!("Raw input: code=0x{input:02X} state=0x{state:02X}");

    match CONFIG.inputs.get(&input) {
        Some(Input::Key(index)) => Ok(read_button_press(*index, state)),
        Some(Input::EncoderPress(index)) => Ok(read_encoder_press(*index, state)),
        Some(Input::EncoderTwist(index, direction)) => Ok(read_encoder_twist(*index, *direction)),
        None if matches!(input, 0x42 | 0x43) => {
            // Touch strip: release-only events, not supported yet
            Err(MirajazzError::BadData)
        }
        None => {
            log::warn!(
                "UNMAPPED INPUT: code=0x{input:02X} state=0x{state:02X} (add a `key`, `press` or `twist` line to ss552.conf)"
            );

            Err(MirajazzError::BadData)
        }
    }
}

fn read_button_press(index: usize, state: u8) -> DeviceInput {
    let mut buttons = vec![false; KEY_COUNT];
    buttons[index] = state != 0;

    DeviceInput::ButtonStateChange(buttons)
}

fn read_encoder_press(index: usize, state: u8) -> DeviceInput {
    let mut encoders = vec![false; ENCODER_COUNT];
    encoders[index] = state != 0;

    DeviceInput::EncoderStateChange(encoders)
}

fn read_encoder_twist(index: usize, direction: i8) -> DeviceInput {
    let mut values = vec![0i8; ENCODER_COUNT];
    values[index] = direction;

    DeviceInput::EncoderTwist(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_press_and_release() {
        match process_input(0x03, 1).unwrap() {
            DeviceInput::ButtonStateChange(b) => {
                assert_eq!(b.len(), KEY_COUNT);
                assert!(b[2]);
                assert_eq!(b.iter().filter(|x| **x).count(), 1);
            }
            other => panic!("unexpected {other:?}"),
        }

        match process_input(0x03, 0).unwrap() {
            DeviceInput::ButtonStateChange(b) => assert!(b.iter().all(|x| !x)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn last_key_and_last_knob_are_in_range() {
        assert!(matches!(
            process_input(KEY_COUNT as u8, 1).unwrap(),
            DeviceInput::ButtonStateChange(_)
        ));

        match process_input(0x71, 0).unwrap() {
            DeviceInput::EncoderTwist(v) => {
                assert_eq!(v, vec![0, 0, 0, 1]);
            }
            other => panic!("unexpected {other:?}"),
        }

        match process_input(0x36, 1).unwrap() {
            DeviceInput::EncoderStateChange(v) => assert_eq!(v, vec![false, false, false, true]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn unknown_codes_are_non_fatal_errors() {
        assert!(matches!(
            process_input(0xEE, 1),
            Err(MirajazzError::BadData)
        ));
        // Code 0 is not a key on these devices
        assert!(matches!(process_input(0x00, 0), Err(MirajazzError::BadData)));
    }
}
