mod events;
pub mod layout;
mod paths;
mod window;
mod workers;

use crate::cacher::Cacher;
use crate::image_processor::ImageProcessor;
use crate::lyrics_manager::LyricsManager;
use crate::plugins::{PluginManager, PluginManagerHandle, plugin_roots};
use crate::system_integration::SystemIntegration;
use crate::{
    audio::Audio,
    controller::{Controller, state::AppState},
    errors::AppError,
    scanner::Scanner,
    settings::{KeyboardBindingsStore, SettingsStore},
    ui::{
        assets::Assets, popout::PopOutHandle, res_handler::ResHandler, theme_manager::ThemeManager,
        wiremann::Wiremann,
    },
};
use layout::{LayoutStore, WindowGeometry};
pub use paths::*;

use gpui::{AppContext, Application, Result};
use raw_window_handle::HasWindowHandle;
use std::sync::Arc;
use tracing::info;

use events::{spawn_event_loop, subscribe_controller_events};
use window::build_window_options;
use workers::{WorkerConfig, calculate_worker_config, spawn_worker};

static ICON_PNG: &[u8] = include_bytes!("../../assets/logos/logo.png");

pub fn run(app_paths: AppPaths) -> Result<(), AppError> {
    let assets = Assets {};
    let mut settings =
        SettingsStore::load(app_paths.config.join("settings.ron")).map_err(anyhow::Error::from)?;
    let plugin_manager = Arc::new(PluginManager::load_from_roots_with_disabled(
        &plugin_roots(&app_paths.data),
        &settings.settings.plugins.disabled,
    ));
    let plugin_events = plugin_manager.publisher();
    info!(
        loaded_plugins = plugin_manager.loaded_plugin_count(),
        "initialized native plugin manager"
    );
    let theme_manager =
        ThemeManager::load(app_paths.data.join("themes")).map_err(anyhow::Error::from)?;
    let active_theme =
        if let Some(theme) = theme_manager.get(&settings.settings.appearance.theme_id) {
            theme.theme
        } else {
            tracing::warn!(
                theme_id = %settings.settings.appearance.theme_id,
                "saved theme is unavailable; using the built-in default theme"
            );
            let default_theme = theme_manager.default_theme();
            settings
                .settings
                .appearance
                .theme_id
                .clone_from(&default_theme.metadata.id);
            if let Err(error) = settings.save() {
                tracing::error!(
                    path = %settings.path().display(),
                    %error,
                    "failed to save fallback theme selection"
                );
            }
            default_theme.theme
        };
    let keyboard_bindings = KeyboardBindingsStore::load(
        app_paths.config.join("keybindings.ron"),
        settings.settings.keyboard.clone(),
    )
    .map_err(anyhow::Error::from)?;
    settings.settings.keyboard = keyboard_bindings.settings.clone();
    let layout_store = LayoutStore::load(app_paths.config.join("layout.ron"));

    Application::new()
        .with_assets(assets.clone())
        .run(move |cx| {
            assets.load_fonts(cx).expect("Could not load fonts");
            cx.set_global(app_paths.clone());
            cx.set_global(theme_manager.clone());
            cx.set_global(active_theme);
            cx.set_global(keyboard_bindings.clone());
            cx.set_global(PluginManagerHandle(plugin_manager.clone()));

            let WorkerConfig {
                metadata: metadata_workers,
                thumbnail: thumbnail_workers,
                cacher: cacher_workers,
            } = calculate_worker_config();

            println!(
                "Worker configuration: \nMetadata: {metadata_workers:?}\nThumbnail: {thumbnail_workers:?}\nCacher: {cacher_workers:?}"
            );
            let app_icon = gpui::WindowIcon::from_png_bytes(ICON_PNG).ok();
            let window_options = build_window_options(
                app_icon,
                cx,
                settings.settings.general.remember_window_size_and_position,
                layout_store.window_geometry(),
            );

            info!("Spawning application window...");

            let plugin_manager = Arc::clone(&plugin_manager);
            let plugin_events = plugin_events.clone();
            cx.open_window(window_options, move |window, cx| {
                info!("Initializing engines...");

                let (mut audio, audio_tx, audio_rx) =
                    Audio::new(settings.settings.audio.output_device_id.as_deref());

                let (mut scanner, scanner_tx, scanner_rx) = Scanner::new(
                    app_paths.clone(),
                    settings.settings.library.scan_file_types.clone(),
                );

                let (cacher, cacher_tx, cacher_rx) = Cacher::new(app_paths.clone());

                let (mut image_processor, image_processor_tx, image_processor_rx) =
                    ImageProcessor::new(
                        app_paths.clone(),
                        settings.settings.privacy.allow_online_lookups,
                        settings.settings.artwork.fetch_online,
                    );

                let raw_window_handle = window.window_handle().ok().map(|this| this.as_raw());

                let (mut system_integration, system_integration_tx, system_integration_rx) =
                    SystemIntegration::new(
                        raw_window_handle,
                        app_paths.clone(),
                        settings.settings.general.system_media_integration,
                    );

                let (mut lyrics_manager, lyrics_manager_tx, lyrics_manager_rx) =
                    LyricsManager::new(
                        settings.settings.privacy.allow_online_lookups
                            && settings.settings.lyrics.fetch_online,
                    );

                let controller = Controller::new(
                    cx.new(|_| AppState::default()),
                    audio_tx,
                    audio_rx,
                    scanner_tx,
                    scanner_rx,
                    cacher_tx,
                    cacher_rx,
                    image_processor_tx,
                    image_processor_rx,
                    system_integration_tx,
                    system_integration_rx,
                    lyrics_manager_tx,
                    lyrics_manager_rx,
                    settings
                        .pending_music_source_removals()
                        .iter()
                        .map(|operation| operation.source.clone())
                        .collect(),
                );

                spawn_worker("audio", move || audio.run());

                spawn_worker("scanner", move || scanner.run(metadata_workers));

                spawn_worker("cacher", move || cacher.run(cacher_workers));

                spawn_worker("image processor", move || {
                    image_processor.run(thumbnail_workers)
                });

                spawn_worker("system integration", move || system_integration.run());

                spawn_worker("lyrics manager", move || lyrics_manager.run());

                cx.set_global(controller.clone());
                cx.set_global(settings.clone());
                cx.set_global(layout_store.clone());

                let view = cx.new(Wiremann::new);
                let close_view = view.clone();
                let close_plugins = Arc::clone(&plugin_manager);
                window.on_window_should_close(cx, move |window, cx| {
                    close_plugins.shutdown();
                    close_view.update(cx, |wiremann, cx| {
                        let bounds = window.window_bounds().get_bounds();
                        let geometry = WindowGeometry::from_bounds(bounds, window.is_maximized());
                        let layout = wiremann.layout_state(cx);
                        let remember_window = cx
                            .global::<SettingsStore>()
                            .settings
                            .general
                            .remember_window_size_and_position;
                        let remember_layout = cx
                            .global::<SettingsStore>()
                            .settings
                            .general
                            .remember_layout;
                        let store = cx.global_mut::<SettingsStore>();
                        if let Err(error) = store.save() {
                            tracing::error!(
                                path = %store.path().display(),
                                %error,
                                "failed to save settings on window close"
                            );
                        }
                        let store = cx.global_mut::<LayoutStore>();
                        if let Err(error) =
                            store.save(Some(geometry), layout, remember_window, remember_layout)
                        {
                            tracing::error!(
                                path = %store.path().display(),
                                %error,
                                "failed to save window layout"
                            );
                        }
                    });
                    true
                });

                cx.set_global(PopOutHandle(view.clone()));

                let res_handler = cx.new(|_| ResHandler {});
                let arc_res = Arc::new(res_handler.clone());

                info!("Spawning event loop...");
                spawn_event_loop(
                    cx,
                    controller.clone(),
                    arc_res.clone(),
                    plugin_events,
                );

                subscribe_controller_events(cx, &res_handler, controller.clone(), view.clone());

                view
            })
            .expect("Application panicked.");

            cx.activate(true);
        });

    Ok(())
}
