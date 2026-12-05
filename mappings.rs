use mirajazz::{device::DeviceQuery, types::HidDeviceInfo};

use crate::config::CONFIG;

// Must be unique between all the plugins, 2 characters long and match `DeviceNamespace` field in `manifest.json`
pub const DEVICE_NAMESPACE: &str = "52";

// The SS-552 has 10 LCD keys in two rows of five, plus 4 knobs.
// It also has a touch strip, which is not supported yet.
pub const ROW_COUNT: usize = 2;
pub const COL_COUNT: usize = 5;
pub const KEY_COUNT: usize = ROW_COUNT * COL_COUNT;
pub const ENCODER_COUNT: usize = 4;

#[derive(Debug, Clone)]
pub enum Kind {
    SS552,
}

pub const SS552_VID: u16 = 0x0200;
pub const SS552_PID: u16 = 0x3001;

/// Devices to look for. Usage page 65440 (0xFFA0), usage id 1 is the vendor-defined interface
/// (MI_00) that all the devices in this family use for their control channel, but it can be
/// changed in ss552.conf in case the SS-552 turns out to use something else.
pub fn queries() -> [DeviceQuery; 1] {
    [DeviceQuery::new(
        CONFIG.usage_page,
        CONFIG.usage_id,
        SS552_VID,
        SS552_PID,
    )]
}

impl Kind {
    /// Matches devices VID+PID pairs to correct kinds
    pub fn from_vid_pid(vid: u16, pid: u16) -> Option<Self> {
        match (vid, pid) {
            (SS552_VID, SS552_PID) => Some(Kind::SS552),
            _ => None,
        }
    }

    pub fn protocol_version(&self) -> usize {
        CONFIG.protocol_version
    }

    /// There is no point relying on manufacturer/device names reported by the USB stack,
    /// so we return custom names for all the kinds of devices
    pub fn human_name(&self) -> String {
        match &self {
            Self::SS552 => "Redragon SS-552",
        }
        .to_string()
    }
}

#[derive(Debug, Clone)]
pub struct CandidateDevice {
    pub id: String,
    pub dev: HidDeviceInfo,
    pub kind: Kind,
}
