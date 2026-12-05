use futures_lite::StreamExt;
use mirajazz::{
    device::{DeviceWatcher, list_devices},
    error::MirajazzError,
    types::{DeviceLifecycleEvent, HidDeviceInfo},
};
use openaction::device_plugin::unregister_device;
use tokio_util::sync::CancellationToken;

use crate::{
    DEVICES, TOKENS, TRACKER,
    device::device_task,
    config::CONFIG,
    mappings::{CandidateDevice, DEVICE_NAMESPACE, Kind, SS552_PID, SS552_VID, queries},
};

fn get_device_id(dev: &HidDeviceInfo) -> Option<String> {
    // Make sure it's a device we know about, then use its (unique) serial number as the id
    Kind::from_vid_pid(dev.vendor_id, dev.product_id)?;

    Some(format!("{}-{}", DEVICE_NAMESPACE, dev.serial_number.clone()?))
}

fn device_info_to_candidate(dev: HidDeviceInfo) -> Option<CandidateDevice> {
    let id = get_device_id(&dev)?;
    let kind = Kind::from_vid_pid(dev.vendor_id, dev.product_id)?;

    Some(CandidateDevice { id, dev, kind })
}

/// Returns devices that matches known pid/vid pairs
async fn get_candidates() -> Result<Vec<CandidateDevice>, MirajazzError> {
    log::info!("Looking for candidate devices");

    let mut candidates: Vec<CandidateDevice> = Vec::new();

    for dev in list_devices(&queries()).await? {
        if let Some(candidate) = device_info_to_candidate(dev.clone()) {
            candidates.push(candidate);
        } else {
            continue;
        }
    }

    Ok(candidates)
}

/// Logs every HID interface the SS-552 shows to the OS, so that if the device is not found
/// the log says why (usually: the usage page or usage id differs from what we look for)
async fn log_interfaces() {
    let backend = async_hid::HidBackend::default();

    let mut stream = match backend.enumerate().await {
        Ok(stream) => stream,
        Err(err) => {
            log::warn!("Could not list HID devices: {err}");
            return;
        }
    };

    let mut seen = 0;
    let mut matching = 0;

    while let Some(dev) = stream.next().await {
        if dev.vendor_id != SS552_VID || dev.product_id != SS552_PID {
            continue;
        }

        seen += 1;

        let is_match = dev.usage_page == CONFIG.usage_page && dev.usage_id == CONFIG.usage_id;
        if is_match {
            matching += 1;
        }

        log::info!(
            "SS-552 HID interface: usage_page={} usage_id={} serial={:?} name={:?}{}",
            dev.usage_page,
            dev.usage_id,
            dev.serial_number,
            dev.name,
            if is_match { "  <-- the plugin will use this one" } else { "" }
        );
    }

    if seen == 0 {
        log::warn!(
            "No HID interface with VID 0200 / PID 3001 is visible. Is the SS-552 plugged in, and is the Redragon software closed?"
        );
    } else if matching == 0 {
        log::warn!(
            "The SS-552 is visible but none of its interfaces has usage_page={} usage_id={}. Set `usage_page` and `usage_id` in ss552.conf to the control interface listed above.",
            CONFIG.usage_page,
            CONFIG.usage_id
        );
    }
}

pub async fn watcher_task(token: CancellationToken) -> Result<(), MirajazzError> {
    let tracker = TRACKER.lock().await.clone();

    log_interfaces().await;

    // Scans for connected devices that (possibly) we can use
    let candidates = get_candidates().await?;

    log::info!("Looking for connected devices");

    for candidate in candidates {
        log::info!("New candidate {:#?}", candidate);

        let token = CancellationToken::new();

        TOKENS.insert(candidate.id.clone(), token.clone());

        tracker.spawn(device_task(candidate, token));
    }

    let mut watcher = DeviceWatcher::new();
    let watched = queries();
    let mut watcher_stream = watcher.watch(&watched).await?;

    log::info!("Watcher is ready");

    loop {
        let ev = tokio::select! {
            v = watcher_stream.next() => v,
            _ = token.cancelled() => None
        };

        if let Some(ev) = ev {
            log::info!("New device event: {:?}", ev);

            match ev {
                DeviceLifecycleEvent::Connected(info) => {
                    if let Some(candidate) = device_info_to_candidate(info) {
                        // Don't add existing device again
                        if DEVICES.contains_key(&candidate.id) {
                            continue;
                        }

                        let token = CancellationToken::new();

                        TOKENS.insert(candidate.id.clone(), token.clone());

                        log::debug!("Spawning task for new device: {:?}", candidate);
                        tracker.spawn(device_task(candidate, token));
                        log::debug!("Spawned");
                    }
                }
                DeviceLifecycleEvent::Disconnected(info) => {
                    let id = get_device_id(&info).unwrap();

                    if let Some((_, token)) = TOKENS.remove(&id) {
                        log::info!("Sending cancel request for {}", id);
                        token.cancel();
                    }

                    DEVICES.remove(&id);

                    let _ = unregister_device(id.clone()).await;

                    log::debug!("Disconnected device {}", id);
                }
            }
        } else {
            log::info!("Watcher is shutting down");

            break Ok(());
        }
    }
}
