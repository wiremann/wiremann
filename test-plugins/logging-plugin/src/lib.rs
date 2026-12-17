use std::{fs::OpenOptions, io::Write, path::PathBuf, sync::Mutex, thread, time::Duration};

use wiremann_plugin_api::{
    Plugin, PluginAbiInfo, PluginError, PluginEvent, catch_plugin_panic,
    gpui::{
        App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, WeakEntity,
        Window,
    },
    ui::{PluginTextInput, PluginTextInputState, PluginUiContext, components},
};

struct LoggingPlugin {
    mode: String,
    log_path: Option<PathBuf>,
    view: Mutex<Option<WeakEntity<PluginDemoView>>>,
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
                    self.record(&format!("track changed: {}", hex_track(track.key.0)));
                }
                PluginEvent::PlaybackStateChanged { state } => {
                    self.record(&format!("playback state changed: {state:?}"));
                }
                PluginEvent::PlaybackProgress {
                    track, position, ..
                } => {
                    self.record(&format!(
                        "playback progress: {} at {}s",
                        hex_track(track.key.0),
                        position.as_secs()
                    ));
                }
                _ => {}
            }
        })
    }

    fn on_enable(
        &self,
        activation: wiremann_plugin_api::PluginActivation,
        _host: wiremann_plugin_api::PluginHost,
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
            _ => {
                self.record("disabled");
                Ok(())
            }
        })?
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
        _cx: &mut App,
    ) -> Result<Option<wiremann_plugin_api::gpui::AnyView>, PluginError> {
        Ok(None)
    }

    fn create_ui_with_context(
        &self,
        cx: &mut App,
        context: PluginUiContext,
    ) -> Result<Option<wiremann_plugin_api::gpui::AnyView>, PluginError> {
        catch_plugin_panic("view creation", || {
            let input = cx.new(PluginTextInputState::new);
            let view = cx.new(|_| PluginDemoView {
                clicks: 0,
                enabled: true,
                checked: false,
                expanded: false,
                selected: 0,
                theme_revision: 0,
                theme: context.theme,
                input,
                log_path: self.log_path.clone(),
            });
            *self.view.lock().unwrap() = Some(view.downgrade());
            Ok(Some(view.into()))
        })?
    }

    fn on_ui_context_changed(
        &self,
        cx: &mut App,
        context: PluginUiContext,
    ) -> Result<(), PluginError> {
        catch_plugin_panic("UI context update", || {
            let view = self.view.lock().unwrap().clone();
            if let Some(view) = view {
                let updated = view.update(cx, |view, cx| {
                    view.theme = context.theme;
                    view.theme_revision += 1;
                    view.record(&format!("theme changed: {}", view.theme_revision));
                    cx.notify();
                });
                if updated.is_err() {
                    *self.view.lock().unwrap() = None;
                }
            }
        })
    }
}

struct PluginDemoView {
    clicks: usize,
    enabled: bool,
    checked: bool,
    expanded: bool,
    selected: usize,
    theme_revision: usize,
    theme: wiremann_plugin_api::ui::PluginTheme,
    input: Entity<PluginTextInputState>,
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
        let theme = self.theme;
        let options = vec!["First".to_owned(), "Second".to_owned()];
        let entity = cx.entity();
        components::column()
            .p_4()
            .child(components::label(
                format!("Plugin view button clicks: {}", self.clicks),
                &theme,
            ))
            .child(components::muted_label(
                format!("Theme updates: {}", self.theme_revision),
                &theme,
            ))
            .child(components::button(
                "increment",
                "Click plugin button",
                &theme,
                cx.listener(|this, _, _, cx| {
                    this.clicks += 1;
                    this.record("view button clicked");
                    cx.notify();
                }),
            ))
            .child(components::checkbox(
                "enabled-flag",
                "Checkbox",
                self.checked,
                &theme,
                {
                    let entity = entity.clone();
                    move |checked, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.checked = checked;
                            cx.notify();
                        });
                    }
                },
            ))
            .child(components::toggle(
                "enabled-toggle",
                "Toggle",
                self.enabled,
                &theme,
                {
                    let entity = entity.clone();
                    move |enabled, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.enabled = enabled;
                            cx.notify();
                        });
                    }
                },
            ))
            .child(components::select(
                "choice",
                &options,
                self.selected,
                self.expanded,
                &theme,
                {
                    let entity = entity.clone();
                    move |_, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.expanded = !this.expanded;
                            cx.notify();
                        });
                    }
                },
                move |selected, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.selected = selected;
                        this.expanded = false;
                        cx.notify();
                    });
                },
            ))
            .child(
                PluginTextInput::new(&self.input, "plugin-name", theme).placeholder("Type here..."),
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
    std::panic::catch_unwind(|| {
        let plugin = Box::leak(Box::new(LoggingPlugin {
            mode: std::env::var("WIREMANN_TEST_PLUGIN_MODE").unwrap_or_default(),
            log_path: std::env::var_os("WIREMANN_TEST_PLUGIN_LOG").map(PathBuf::from),
            view: Mutex::new(None),
        }));
        plugin.record("created");
        plugin as &'static dyn Plugin
    })
    .ok()
}
