use dashmap::DashMap;
use device::{handle_error, handle_set_image};
use mirajazz::device::Device;
use openaction::{global_events::*, *};
use std::{collections::HashMap, process::exit, sync::LazyLock};
use tokio::sync::{Mutex, mpsc};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use watcher::watcher_task;

#[cfg(not(target_os = "windows"))]
use tokio::signal::unix::{SignalKind, signal};

#[cfg(target_os = "windows")]
use windows::{
    Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleA, UI::WindowsAndMessaging::*},
    core::s,
};

mod config;
mod device;
mod inputs;
mod mappings;
mod test_pattern;
mod watcher;

pub static DEVICES: LazyLock<DashMap<String, Device>> = LazyLock::new(DashMap::new);
pub static TOKENS: LazyLock<DashMap<String, CancellationToken>> = LazyLock::new(DashMap::new);
pub static TRACKER: LazyLock<Mutex<TaskTracker>> = LazyLock::new(|| Mutex::new(TaskTracker::new()));

pub static BUTTONS: LazyLock<DashMap<String, HashMap<u8, [u8; 32]>>> = LazyLock::new(DashMap::new);

pub static SUSPENSION_CHANNELS: LazyLock<DashMap<String, mpsc::Sender<()>>> =
    LazyLock::new(DashMap::new);

pub static FLUSH_CHANNELS: LazyLock<DashMap<String, mpsc::Sender<()>>> =
    LazyLock::new(DashMap::new);

struct GlobalEventHandler {}
#[async_trait]
impl global_events::GlobalEventHandler for GlobalEventHandler {
    async fn plugin_ready(&self) -> OpenActionResult<()> {
        let tracker = TRACKER.lock().await.clone();

        let token = CancellationToken::new();
        tracker.spawn(watcher_task(token.clone()));

        TOKENS.insert("_watcher_task".to_string(), token);

        log::info!("Plugin initialized");

        Ok(())
    }

    async fn device_plugin_set_image(&self, event: SetImageEvent) -> OpenActionResult<()> {
        let mut event = event;
        log::debug!(
            "Asked to set image: controller={:?} position={:?} has_image={}",
            event.controller,
            event.position,
            event.image.is_some()
        );

        // Pictures above the knobs go to the strip. Clearing them is ignored.
        if event.controller == Some("Encoder".to_string()) {
            match (event.position, event.image.is_some()) {
                (Some(knob), true) if (knob as usize) < mappings::ENCODER_COUNT => {
                    event.position = Some(config::STRIP_BASE + knob);
                }
                _ => return Ok(()),
            }
        }

        let id = event.device.clone();

        if let Some(device) = DEVICES.get(&event.device) {
            handle_set_image(&device, event)
                .await
                .map_err(async |err| handle_error(&id, err).await)
                .ok();
        } else {
            log::error!("Received event for unknown device: {}", event.device);
        }

        Ok(())
    }

    async fn device_plugin_set_brightness(
        &self,
        event: SetBrightnessEvent,
    ) -> OpenActionResult<()> {
        log::debug!("Asked to set brightness: {:#?}", event);

        let id = event.device.clone();

        if let Some(device) = DEVICES.get(&event.device) {
            if event.brightness == 0 {
                device
                    .sleep()
                    .await
                    .map_err(async |err| handle_error(&id, err).await)
                    .ok();
            } else {
                device
                    .set_brightness(event.brightness)
                    .await
                    .map_err(async |err| handle_error(&id, err).await)
                    .ok();
            }
        } else {
            log::error!("Received event for unknown device: {}", event.device);
        }

        Ok(())
    }

    async fn system_did_wake_up(&self, event: SystemDidWakeUpEvent) -> OpenActionResult<()> {
        log::debug!("System did wake up: {:#?}", event);

        for device in DEVICES.iter() {
            let mut buf = vec![0x00, 0x43, 0x52, 0x54, 0x00, 0x00, 0x44, 0x49, 0x53]; // Wake Screen command
            let _ = device.write_extended_data(&mut buf).await;
        }

        Ok(())
    }

    async fn device_did_disconnect(&self, event: DeviceDidDisconnectEvent) -> OpenActionResult<()> {
        log::debug!("Device did disconnect: {:#?}", event);

        if let Some((_, token)) = TOKENS.remove(&event.device) {
            token.cancel();
            if let Some((_, device)) = DEVICES.remove(&event.device) {
                let _ = device.shutdown().await;
            }
        } else {
            log::error!("Received event for unknown device: {}", event.device);
        }
        Ok(())
    }
}

async fn shutdown() {
    for entry in TOKENS.iter() {
        entry.value().cancel();
    }
}

async fn connect() {
    set_global_event_handler(&GlobalEventHandler {});
    if let Err(error) = run(std::env::args().collect()).await {
        log::error!("Failed to initialize plugin: {}", error);

        exit(1);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn sigterm() -> Result<(), Box<dyn std::error::Error>> {
    let mut sig = signal(SignalKind::terminate())?;

    sig.recv().await;

    Ok(())
}

#[cfg(target_os = "windows")]
async fn sigterm() -> Result<(), Box<dyn std::error::Error>> {
    tokio::task::spawn_blocking(|| {
        log::debug!("Creating dummy window to catch messages");
        let instance = unsafe { GetModuleHandleA(None).unwrap_or_default() };
        let window_class = s!("__ss552_event_listener");

        unsafe extern "system" fn wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            match msg {
                WM_DESTROY => {
                    log::debug!("Received WM_DESTROY");
                    unsafe { PostQuitMessage(0) };
                    LRESULT(0)
                }
                WM_ENDSESSION => {
                    log::debug!("Received WM_ENDSESSION");
                    unsafe { PostQuitMessage(0) };
                    LRESULT(0)
                }
                _ => unsafe { DefWindowProcA(hwnd, msg, wparam, lparam) },
            }
        }

        let wnd_class = WNDCLASSA {
            hInstance: instance.into(),
            lpszClassName: window_class,
            lpfnWndProc: Some(wnd_proc),
            ..Default::default()
        };

        unsafe {
            RegisterClassA(&wnd_class);

            CreateWindowExA(
                WINDOW_EX_STYLE::default(),
                window_class,
                s!("__ss552_dummy_window"),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .expect("Failed to create window");

            log::debug!("Starting message loop");
            let mut msg = MSG::default();
            while GetMessageA(&mut msg, None, 0, 0).into() {
                DispatchMessageA(&msg);
            }
            log::debug!("Message loop exited. Considering it as a sigterm");
        }
    })
    .await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    simplelog::TermLogger::init(
        simplelog::LevelFilter::Debug,
        simplelog::Config::default(),
        simplelog::TerminalMode::Stdout,
        simplelog::ColorChoice::Never,
    )
    .unwrap();

    // Load ss552.conf now, so that any problem with it shows up at the top of the log
    std::sync::LazyLock::force(&config::CONFIG);
    log::info!(
        "opendeck-ss552 v{} starting, image_order={:?}",
        env!("CARGO_PKG_VERSION"),
        config::CONFIG.image_order
    );

    tokio::select! {
        _ = connect() => {},
        _ = sigterm() => {},
    }

    log::info!("Shutting down");

    shutdown().await;

    let tracker = TRACKER.lock().await.clone();

    log::info!("Waiting for tasks to finish");

    tracker.close();
    tracker.wait().await;

    log::info!("Tasks are finished, exiting now");

    Ok(())
}
