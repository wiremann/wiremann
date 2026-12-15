use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    thread,
    time::Duration,
};

use wiremann_plugin_api::{
    Plugin, PluginAbiInfo, PluginError, PluginEvent, catch_plugin_panic,
    gpui::{
        App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
        StatefulInteractiveElement, Styled, Window, div,
    },
};

struct LoggingPlugin {
    mode: String,
    log_path: Option<PathBuf>,
}

impl LoggingPlugin {
    fn record(&self, message: &str) {
        eprintln!("[wiremann-test-plugin] {message}");
        if let Some(path) = &self.log_path
            && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = writeln!(file, "{message}");
            let _ = file.flush();
        }
    }
}

impl Plugin for LoggingPlugin {
    fn initialize(&self) -> Result<(), PluginError> {
        catch_plugin_panic("initialization", || match self.mode.as_str() {
            "initialize-error" => Err(PluginError::new("requested initialization failure")),
            "initialize-panic" => panic!("requested initialization panic"),
            _ => {
                self.record("initialized");
                Ok(())
            }
        })?
    }

    fn on_event(&self, event: PluginEvent) -> Result<(), PluginError> {
        catch_plugin_panic("event callback", || {
            if self.mode == "stuck-event" {
                self.record("blocking in event callback");
                loop {
                    thread::sleep(Duration::from_secs(60));
                }
            }
            if self.mode == "event-panic" {
                panic!("requested event callback panic");
            }
            match event {
                PluginEvent::TrackChanged { track } => {
                    self.record(&format!("track changed: {}", hex_track(track.0)));
                }
                PluginEvent::PlaybackStateChanged { state } => {
                    self.record(&format!("playback state changed: {state:?}"));
                }
            }
        })
    }

    fn on_enable(
        &self,
        activation: wiremann_plugin_api::PluginActivation,
    ) -> Result<(), PluginError> {
        catch_plugin_panic("enable", || match self.mode.as_str() {
            "enable-error" => Err(PluginError::new("requested enable failure")),
            "enable-panic" => panic!("requested enable panic"),
            _ => {
                if self.mode == "slow-enable" {
                    thread::sleep(Duration::from_millis(100));
                }
                self.record(&format!("enabled:{}", activation.generation()));
                Ok(())
            }
        })?
    }

    fn on_disable(&self) -> Result<(), PluginError> {
        catch_plugin_panic("disable", || match self.mode.as_str() {
            "disable-error" => Err(PluginError::new("requested disable failure")),
            "disable-panic" => panic!("requested disable panic"),
            "stuck-disable" => {
                self.record("blocking in disable");
                loop {
                    thread::sleep(Duration::from_secs(60));
                }
            }
            _ => self.record("disabled"),
        })
    }

    fn shutdown(&self) -> Result<(), PluginError> {
        catch_plugin_panic("shutdown", || {
            if self.mode == "stuck-shutdown" {
                self.record("blocking in shutdown");
                loop {
                    thread::sleep(Duration::from_secs(60));
                }
            }
            self.record("shutdown");
        })
    }

    fn create_ui(
        &self,
        cx: &mut App,
    ) -> Result<Option<wiremann_plugin_api::gpui::AnyView>, PluginError> {
        catch_plugin_panic("view creation", || {
            Some(
                cx.new(|_| PluginDemoView {
                    clicks: 0,
                    log_path: self.log_path.clone(),
                })
                .into(),
            )
        })
    }
}

struct PluginDemoView {
    clicks: usize,
    log_path: Option<PathBuf>,
}

impl PluginDemoView {
    fn record(&self, message: &str) {
        if let Some(path) = &self.log_path
            && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = writeln!(file, "{message}");
            let _ = file.flush();
        }
    }
}

impl Drop for PluginDemoView {
    fn drop(&mut self) {
        self.record("view dropped");
    }
}

impl Render for PluginDemoView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.record(&format!("view rendered clicks: {}", self.clicks));

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .child(format!("Plugin view button clicks: {}", self.clicks))
            .child(
                div()
                    .id("plugin-demo-button")
                    .debug_selector(|| "plugin-demo-button".to_owned())
                    .cursor_pointer()
                    .px_3()
                    .py_2()
                    .border_1()
                    .rounded_md()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        this.record("view button clicked");
                        cx.notify();
                    }))
                    .child("Click plugin button"),
            )
    }
}

fn hex_track(bytes: [u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[unsafe(no_mangle)]
#[cfg(not(feature = "missing-abi"))]
pub extern "C" fn wiremann_plugin_abi() -> PluginAbiInfo {
    #[cfg(feature = "abi-mismatch")]
    {
        let mut info = PluginAbiInfo::current();
        info.abi_revision += 1;
        info
    }

    #[cfg(not(feature = "abi-mismatch"))]
    PluginAbiInfo::current()
}

#[unsafe(no_mangle)]
#[cfg(not(feature = "missing-create"))]
#[allow(improper_ctypes_definitions)]
pub extern "C" fn wiremann_plugin_create() -> Option<&'static dyn Plugin> {
    match std::panic::catch_unwind(|| {
        let plugin = Box::leak(Box::new(LoggingPlugin {
            mode: std::env::var("WIREMANN_TEST_PLUGIN_MODE").unwrap_or_default(),
            log_path: std::env::var_os("WIREMANN_TEST_PLUGIN_LOG").map(PathBuf::from),
        }));
        plugin.record("created");
        plugin as &'static dyn Plugin
    }) {
        Ok(plugin) => Some(plugin),
        Err(_) => None,
    }
}
