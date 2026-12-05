//! Publish one immutable snapshot to native surfaces and visible WebViews.
use super::runtime::{READING_EVENT, ResidentReading, ResidentState};
use cachepal_core::sysstatus::{MachineSample, publish_gpu_name, publish_machine_sample};
use cachepal_legacy_platform::system_resources::network::InterfaceKind;
use std::sync::{
    Arc, Mutex,
    atomic::Ordering,
    mpsc::{self, SyncSender},
};
use tauri::{Emitter, Manager};

/// 把常驻采样的真实机器级读数映射到概览页共用的 MachineSample。
/// 只发布确实取到的值；其余字段保持 -1，由前端显示「—」，不伪造。
fn publish_machine_reading(reading: &ResidentReading) {
    let r = &reading.resources;
    let mut sample = MachineSample {
        thermal: -1,
        fan_count: -1,
        fans: Vec::new(),
        perf_cpu: -1.0,
        eff_cpu: -1.0,
        gpu: -1.0,
        disk_read: -1.0,
        disk_write: -1.0,
        disk_temp: -1.0,
        net_down: -1.0,
        net_up: -1.0,
        ..MachineSample::default()
    };
    if let Some(value) = r.cpu_temperature.value.as_ref() {
        sample.chip_temp = value.celsius;
    }
    if let Some(name) = r
        .gpu_details
        .value
        .as_ref()
        .map(|v| v.adapter_name.as_str())
    {
        if !name.is_empty() {
            publish_gpu_name(name.to_string());
        }
    }
    if let Some(value) = r.gpu.value.as_ref() {
        sample.gpu = value.used_percent;
        sample.gpu_memory = value
            .details
            .as_ref()
            .and_then(|d| d.memory.as_ref())
            .and_then(|m| m.dedicated_used_bytes.or(m.shared_used_bytes))
            .unwrap_or(0);
    }
    if let Some(value) = r.disk_io.value.as_ref() {
        sample.disk_read = value.read_bytes_per_second;
        sample.disk_write = value.written_bytes_per_second;
    }
    if let Some(value) = r.disk_temperature.value.as_ref() {
        sample.disk_temp = value.celsius;
    }
    if let Some(value) = r.network.value.as_ref() {
        sample.net_down = value.received_bytes_per_second;
        sample.net_up = value.transmitted_bytes_per_second;
        sample.net_kind = match value.interface.kind {
            InterfaceKind::Wifi => "wifi",
            InterfaceKind::Ethernet => "ethernet",
            InterfaceKind::Virtual | InterfaceKind::Other => "",
        }
        .to_string();
    }
    if let Some(value) = r.fan_speed.value.as_ref() {
        sample.fan_count = value.fans.len() as i64;
        sample.fans = value
            .fans
            .iter()
            .filter_map(|f| f.rpm.map(|v| v as i64))
            .collect();
    }
    if let Some(value) = r.system_power.value.as_ref() {
        sample.power = value.watts;
    }
    publish_machine_sample(sample);
}

pub struct Presentation {
    wake: SyncSender<()>,
}

impl Presentation {
    pub fn start(app: tauri::AppHandle, state: Arc<ResidentState>) -> Self {
        let (wake, events) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut stalled = false;
            let mut panel_seeded = false;
            while events.recv().is_ok() {
                // A native tray call can wait for the main thread. Until bootstrap
                // finishes, taking DisplayState here could deadlock setup's first apply.
                if !state.display_initialized.load(Ordering::Acquire) {
                    continue;
                }
                let started = std::time::Instant::now();
                // Preference commits and publications share a gate. Sampling never waits
                // for this gate, and only the newest reading survives a blocked shell.
                let _update = state
                    .preference_update
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                let preferences = state
                    .preferences
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .clone();
                publish_snapshot(
                    &state.reading,
                    &state.published_reading,
                    |reading| super::tray_display::refresh(&app, &preferences, reading),
                    |reading| {
                        let has_cpu = reading.resources.cpu_processes.value.is_some();
                        if !has_cpu {
                            panel_seeded = false;
                        }
                        // Seed a prewarmed hidden panel once so its first visible frame
                        // can already contain rows. Hidden panels receive no periodic events.
                        let seed =
                            !panel_seeded && has_cpu && state.panel_ready.load(Ordering::Relaxed);
                        if (state.panel_open.load(Ordering::Relaxed) || seed)
                            && app
                                .emit_to(super::PANEL_LABEL, READING_EVENT, reading)
                                .is_ok()
                        {
                            panel_seeded = has_cpu;
                        }
                        if app
                            .get_webview_window(crate::MAIN_WINDOW_LABEL)
                            .is_some_and(|window| window.is_visible().unwrap_or(false))
                        {
                            // The main window only consumes overview metrics. Avoid serializing
                            // full process identities into a second WebView on every tick.
                            let mut overview = reading.clone();
                            overview.resources.gpu_details = Default::default();
                            overview.resources.gpu_detail_history = Default::default();
                            overview.resources.cpu_processes = Default::default();
                            overview.resources.memory_processes = Default::default();
                            let _ = app.emit_to(crate::MAIN_WINDOW_LABEL, READING_EVENT, &overview);
                        }
                    },
                );
                let elapsed_ms = started.elapsed().as_millis();
                let slow = elapsed_ms > 1000;
                if slow && !stalled {
                    log::warn!("resident_presentation_delayed elapsed_ms={elapsed_ms}");
                } else if stalled && !slow {
                    log::info!("resident_presentation_recovered");
                }
                stalled = slow;
            }
        });
        Self { wake }
    }

    pub fn publish(&self) {
        // A full slot already guarantees another publication of the latest reading.
        let _ = self.wake.try_send(());
    }
}

fn publish_snapshot(
    latest: &Mutex<ResidentReading>,
    published: &Mutex<ResidentReading>,
    display: impl FnOnce(&ResidentReading),
    notify: impl FnOnce(&ResidentReading),
) {
    let reading = latest
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    publish_machine_reading(&reading);
    display(&reading);
    *published.lock().unwrap_or_else(|error| error.into_inner()) = reading.clone();
    notify(&reading);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(revision: u64) -> ResidentReading {
        ResidentReading {
            revision,
            resources: Default::default(),
        }
    }

    #[test]
    fn native_event_and_reopen_cache_share_a_snapshot_while_sampling_advances() {
        let latest = Mutex::new(reading(1));
        let published = Mutex::new(reading(0));
        publish_snapshot(
            &latest,
            &published,
            |native| {
                assert_eq!(native.revision, 1);
                // A slow native call must neither block sampling nor reread its newer value.
                latest.lock().unwrap().revision = 2;
                assert_eq!(published.lock().unwrap().revision, 0);
            },
            |event| {
                assert_eq!(event.revision, 1);
                assert_eq!(published.lock().unwrap().revision, event.revision);
            },
        );
        publish_snapshot(
            &latest,
            &published,
            |native| assert_eq!(native.revision, 2),
            |event| assert_eq!(event.revision, 2),
        );
    }

    #[test]
    fn stalled_presentation_coalesces_requests_and_keeps_the_next_publication() {
        let (wake, events) = mpsc::sync_channel(1);
        let presentation = Presentation { wake };
        for _ in 0..10_000 {
            presentation.publish();
        }
        events.try_recv().unwrap();
        assert!(events.try_recv().is_err());
        presentation.publish();
        events.try_recv().unwrap();
    }
}
