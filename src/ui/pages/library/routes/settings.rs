mod advanced;
mod appearance;
mod artwork;
mod audio;
mod components;
mod general;
mod keyboard;
mod library;
mod lyrics;
mod music_sources;
mod playback;
mod privacy;
mod sidebar;

use std::collections::{BTreeSet, HashMap};

use gpui::{
    AppContext, Bounds, Context, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement,
    IsZero, ParentElement, Pixels, Render, ScrollHandle, SmoothScrollState,
    StatefulInteractiveElement, Styled, Window, div, point, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::audio::{Audio, AudioOutputDevice};
use crate::controller::{Controller, MusicSourceScanState, commands::SystemIntegrationCommand};
use crate::settings::{
    AdvancedSettings, AudioFileType, IMAGE_CACHE_ITEM_CAPACITIES, KeyboardBindingsStore,
    LyricsProvider, Settings, SettingsStore, StartupDestination,
};
use crate::ui::pages::library::LibraryRoutes;
use crate::ui::{
    animations::page_transition,
    components::{
        Page,
        bounds_observer::observe_bounds,
        image_cache::ImageCache,
        scrollbar::{RightPad, floating_scrollbar},
        slider::{SliderEvent, SliderState},
        text_box::TextBoxState,
    },
    theme::Theme,
    theme_manager::ThemeManager,
};

use self::components::{dropdown_menu, page_header};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SettingsCategory {
    General,
    Appearance,
    Playback,
    Audio,
    Library,
    MusicSources,
    Lyrics,
    Artwork,
    Privacy,
    Keyboard,
    Advanced,
}

impl SettingsCategory {
    const fn icon(self) -> crate::ui::components::icons::Icons {
        use crate::ui::components::icons::Icons;
        match self {
            Self::General => Icons::SettingsGeneral,
            Self::Appearance => Icons::SettingsAppearance,
            Self::Playback => Icons::SettingsPlayback,
            Self::Audio => Icons::SettingsAudio,
            Self::Library => Icons::SettingsLibrary,
            Self::MusicSources => Icons::SettingsMusicSources,
            Self::Lyrics => Icons::SettingsLyrics,
            Self::Artwork => Icons::SettingsArtwork,
            Self::Privacy => Icons::SettingsPrivacy,
            Self::Keyboard => Icons::SettingsKeyboard,
            Self::Advanced => Icons::SettingsAdvanced,
        }
    }

    const ALL: [Self; 11] = [
        Self::General,
        Self::MusicSources,
        Self::Appearance,
        Self::Playback,
        Self::Audio,
        Self::Library,
        Self::Lyrics,
        Self::Artwork,
        Self::Privacy,
        Self::Keyboard,
        Self::Advanced,
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Playback => "Playback",
            Self::Audio => "Audio",
            Self::Library => "Library",
            Self::MusicSources => "Music Sources",
            Self::Lyrics => "Lyrics",
            Self::Artwork => "Artwork",
            Self::Privacy => "Privacy",
            Self::Keyboard => "Keyboard",
            Self::Advanced => "Advanced",
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Playback => "playback",
            Self::Audio => "audio",
            Self::Library => "library",
            Self::MusicSources => "music_sources",
            Self::Lyrics => "lyrics",
            Self::Artwork => "artwork",
            Self::Privacy => "privacy",
            Self::Keyboard => "keyboard",
            Self::Advanced => "advanced",
        }
    }

    pub(super) const fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::MusicSources => 1,
            Self::Appearance => 2,
            Self::Playback => 3,
            Self::Audio => 4,
            Self::Library => 5,
            Self::Lyrics => 6,
            Self::Artwork => 7,
            Self::Privacy => 8,
            Self::Keyboard => 9,
            Self::Advanced => 10,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn page(
        self,
        settings: &SettingsSection,
        entity: &Entity<SettingsSection>,
        theme: &Theme,
        active_theme_name: &str,
        text_size: f32,
        lyrics_sync: f32,
        scroll_handle: ScrollHandle,
    ) -> gpui::Stateful<gpui::Div> {
        let header = page_header(self.title(), self.description(), theme);
        let content = match self {
            Self::General => general::render(settings, entity, theme),
            Self::Appearance => {
                appearance::render(settings, entity, text_size, active_theme_name, theme)
            }
            Self::Playback => playback::render(settings, entity, theme),
            Self::Audio => audio::render(settings, entity, theme),
            Self::Library => library::render(settings, entity, theme),
            Self::MusicSources => music_sources::render(settings, entity, theme),
            Self::Lyrics => lyrics::render(settings, entity, lyrics_sync, theme),
            Self::Artwork => artwork::render(settings, entity, theme),
            Self::Privacy => privacy::render(settings, entity, theme),
            Self::Keyboard => keyboard::render(settings, entity, theme),
            Self::Advanced => advanced::render(settings, entity, theme),
        };

        let dropdown = settings.open_dropdown.and_then(|id| {
            let options = settings.dropdown_options(id)?;
            let anchor = settings.dropdown_bounds?;
            let page = settings.page_bounds?;
            Some(
                dropdown_menu(
                    id,
                    &options,
                    entity,
                    settings.dropdown(id),
                    anchor,
                    page,
                    theme,
                )
                .into_any_element(),
            )
        });

        let page_entity = entity.clone();
        let scroll_entity = entity.clone();
        let scroll_for_wheel = scroll_handle.clone();
        let category_index = self.index();
        let root = div()
            .id(format!("settings_page_{}", self.key()))
            .relative()
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .id(format!("settings_scroll_{}", self.key()))
                    .w_full()
                    .h_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_scroll()
                    .track_scroll(&scroll_handle)
                    .on_scroll_wheel(move |event, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height()).y;
                        if delta.is_zero() {
                            return;
                        }

                        let offset = scroll_for_wheel.offset().y;
                        let max_offset = scroll_for_wheel.max_offset().height;
                        let (start_animation, moved) = scroll_entity.update(cx, |state, cx| {
                            let smooth = &mut state.smooth_scroll[category_index];
                            let already_animating = smooth.animating;
                            let target_base = if smooth.animating {
                                smooth.target_offset
                            } else {
                                offset
                            };
                            let target = (target_base + delta).clamp(-max_offset, px(0.0));
                            if target == target_base {
                                return (false, false);
                            }
                            if !smooth.animating {
                                smooth.visual_offset = offset;
                            }
                            smooth.set_target(target);
                            cx.notify();
                            (!already_animating, true)
                        });

                        if moved {
                            cx.stop_propagation();
                            if start_animation {
                                window.request_animation_frame();
                                advance_settings_scroll(
                                    scroll_entity.clone(),
                                    scroll_for_wheel.clone(),
                                    category_index,
                                    window,
                                );
                            }
                        }
                    })
                    .px_6()
                    .pt_8()
                    .pb(px(120.0))
                    .child(header)
                    .children(content),
            )
            .child(floating_scrollbar(
                format!("settings_scrollbar_{}", self.key()),
                scroll_handle,
                RightPad::Pad,
            ))
            .child(observe_bounds(
                format!("settings_page_bounds_{}", self.key()),
                div().absolute().inset_0(),
                move |bounds, _, cx| {
                    page_entity.update(cx, |state, cx| {
                        if state.page_bounds != Some(bounds) {
                            state.page_bounds = Some(bounds);
                            cx.notify();
                        }
                    });
                },
            ));

        if let Some(dropdown) = dropdown {
            root.child(dropdown)
        } else {
            root
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::General => "Choose how Wiremann starts and remembers your workspace.",
            Self::Appearance => "Tune the look and feel of the player.",
            Self::Playback => "Adjust playback controls.",
            Self::Audio => "Choose where audio is sent.",
            Self::Library => "Manage library display and supported files.",
            Self::MusicSources => "Register folders to scan into your global library.",
            Self::Lyrics => "Configure lyrics sources and synchronization.",
            Self::Artwork => "Configure online artwork lookup.",
            Self::Privacy => "Control online services and optional listening data.",
            Self::Keyboard => "Review and customize keyboard shortcuts.",
            Self::Advanced => "Performance, diagnostics, and cache controls.",
        }
    }
}

pub struct SettingsSection {
    selected: SettingsCategory,
    settled_category: SettingsCategory,
    previous_category: SettingsCategory,
    target_category: SettingsCategory,
    generation: u64,
    toggles: HashMap<&'static str, bool>,
    dropdown_values: HashMap<&'static str, usize>,
    open_dropdown: Option<&'static str>,
    dropdown_bounds: Option<Bounds<Pixels>>,
    page_bounds: Option<Bounds<Pixels>>,
    smooth_scroll: [SmoothScrollState; 11],
    preferences: Settings,
    pub(super) text_size: Entity<SliderState>,
    pub(super) lyrics_sync: Entity<SliderState>,
    pub(super) search: String,
    pub(super) search_input: Entity<TextBoxState>,
    recording_shortcut: Option<&'static str>,
    recording_focus: FocusHandle,
    scroll_handles: [ScrollHandle; 11],
    preference_save_generation: u64,
    output_devices: Vec<AudioOutputDevice>,
    pub(super) source_error: Option<String>,
    pub(super) source_recovery_error: Option<String>,
    pub(super) music_sources: Vec<std::path::PathBuf>,
    pub(super) music_source_scan_states: HashMap<std::path::PathBuf, MusicSourceScanState>,
}

impl SettingsSection {
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.selected != SettingsCategory::Keyboard {
            return false;
        }
        self.search_input
            .update(cx, |search, cx| search.focus(window, cx));
        true
    }

    pub(in crate::ui::pages::library) fn scroll_offset(&self) -> gpui::Pixels {
        self.scroll_handles[self.selected.index()].offset().y
    }

    pub(in crate::ui::pages::library) fn set_scroll_offset(
        &self,
        offset: gpui::Point<gpui::Pixels>,
    ) {
        self.scroll_handles[self.selected.index()].set_offset(offset);
    }

    pub fn new(cx: &mut Context<Self>) -> Self {
        let scan_status = cx
            .global::<crate::ui::components::toasts::scanning_status::ScanningStatus>()
            .0
            .clone();
        let controller = cx.global::<Controller>().clone();
        cx.observe(&scan_status, |settings, _, cx| {
            settings.refresh_music_sources(cx);
            cx.notify();
        })
        .detach();
        let controller_state = controller.state.clone();
        cx.observe(&controller_state, |settings, _, cx| {
            settings.refresh_music_sources(cx);
            cx.notify();
        })
        .detach();
        cx.observe_global::<SettingsStore>(|settings, cx| {
            settings.refresh_music_sources(cx);
            cx.notify();
        })
        .detach();

        let preferences = cx.global::<SettingsStore>().settings.clone();
        let search_input = cx.new(TextBoxState::new);
        cx.observe(&search_input, |_, _, cx| cx.notify()).detach();
        let text_size = cx.new(|_| {
            SliderState::new()
                .min(75.0)
                .max(150.0)
                .step(1.0)
                .default_value(f32::from(preferences.appearance.text_size_percent))
        });
        let lyrics_sync = cx.new(|_| {
            SliderState::new()
                .min(-500.0)
                .max(500.0)
                .step(10.0)
                .default_value(f32::from(preferences.lyrics.sync_adjustment_ms))
        });
        cx.subscribe(&text_size, |settings, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event;
            settings.preferences.appearance.text_size_percent = value.round() as u16;
            settings.persist_preferences(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&lyrics_sync, |settings, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event;
            settings.preferences.lyrics.sync_adjustment_ms = value.round() as i16;
            settings.persist_preferences(cx);
            cx.notify();
        })
        .detach();
        let toggles = HashMap::from([
            ("resume_playback", preferences.general.resume_playback),
            (
                "remember_window",
                preferences.general.remember_window_size_and_position,
            ),
            ("remember_layout", preferences.general.remember_layout),
            ("system_media", preferences.general.system_media_integration),
            (
                "album_art_colors",
                preferences.appearance.use_album_art_colors,
            ),
            ("reduce_motion", preferences.appearance.reduce_motion),
            (
                "remember_sorting",
                preferences.library.remember_sorting_choices,
            ),
            ("fetch_lyrics", preferences.lyrics.fetch_online),
            (
                "provider_youly",
                provider_enabled(&preferences, LyricsProvider::Youly),
            ),
            (
                "provider_lrclib",
                provider_enabled(&preferences, LyricsProvider::Lrclib),
            ),
            ("fetch_artwork", preferences.artwork.fetch_online),
            ("online_lookups", preferences.privacy.allow_online_lookups),
            (
                "listening_statistics",
                preferences.privacy.collect_listening_statistics,
            ),
            (
                "scan_mp3",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Mp3),
            ),
            (
                "scan_flac",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Flac),
            ),
            (
                "scan_wav",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Wav),
            ),
            (
                "scan_m4a",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::M4a),
            ),
            (
                "scan_ogg",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Ogg),
            ),
            (
                "scan_aac",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Aac),
            ),
            (
                "scan_opus",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Opus),
            ),
            (
                "scan_aiff",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Aiff),
            ),
            (
                "scan_mp2",
                preferences
                    .library
                    .scan_file_types
                    .contains(&AudioFileType::Mp2),
            ),
        ]);
        let output_devices = Audio::output_devices().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not enumerate audio output devices");
            Vec::new()
        });
        cx.observe_global::<Page>(|settings, cx| {
            if *cx.global::<Page>() != Page::Library {
                settings.cancel_shortcut_recording(cx);
            }
        })
        .detach();
        cx.observe_global::<LibraryRoutes>(|settings, cx| {
            if *cx.global::<LibraryRoutes>() != LibraryRoutes::Settings {
                settings.cancel_shortcut_recording(cx);
            }
        })
        .detach();
        let dropdown_values = HashMap::from([
            (
                "startup_location",
                usize::from(
                    preferences.general.startup_destination == StartupDestination::LibraryHome,
                ),
            ),
            (
                "seek_amount",
                seek_amount_index(preferences.playback.seek_amount_seconds),
            ),
            (
                "output_device",
                output_device_index(
                    &output_devices,
                    preferences.audio.output_device_id.as_deref(),
                ),
            ),
            ("image_cache", preferences.advanced.cache_capacity_index()),
        ]);
        let music_sources = cx
            .global::<SettingsStore>()
            .registered_music_sources()
            .to_vec();
        let source_recovery_error = cx.global::<SettingsStore>().recovery_error.clone();
        let music_source_scan_states = music_sources
            .iter()
            .map(|path| (path.clone(), controller.music_source_scan_state(path, cx)))
            .collect();

        Self {
            selected: SettingsCategory::General,
            settled_category: SettingsCategory::General,
            previous_category: SettingsCategory::General,
            target_category: SettingsCategory::General,
            generation: 0,
            toggles,
            dropdown_values,
            open_dropdown: None,
            dropdown_bounds: None,
            page_bounds: None,
            smooth_scroll: std::array::from_fn(|_| SmoothScrollState::default()),
            preferences,
            text_size,
            lyrics_sync,
            search: String::new(),
            search_input,
            recording_shortcut: None,
            recording_focus: cx.focus_handle(),
            scroll_handles: std::array::from_fn(|_| ScrollHandle::new()),
            preference_save_generation: 0,
            output_devices,
            source_error: None,
            source_recovery_error,
            music_sources,
            music_source_scan_states,
        }
    }

    fn refresh_music_sources(&mut self, cx: &mut Context<Self>) {
        let store = cx.global::<SettingsStore>();
        self.music_sources = store.registered_music_sources().to_vec();
        self.source_recovery_error.clone_from(&store.recovery_error);
        let controller = cx.global::<Controller>().clone();
        self.music_source_scan_states = self
            .music_sources
            .iter()
            .map(|path| (path.clone(), controller.music_source_scan_state(path, cx)))
            .collect();
    }

    fn dropdown_options(&self, id: &'static str) -> Option<Vec<String>> {
        let options: Vec<String> = match id {
            "startup_location" => ["Player", "Library Home"].map(str::to_string).to_vec(),
            "seek_amount" => ["5 seconds", "10 seconds", "15 seconds", "30 seconds"]
                .map(str::to_string)
                .to_vec(),
            "output_device" => std::iter::once("System Default".to_string())
                .chain(self.output_devices.iter().map(|device| device.name.clone()))
                .collect(),
            "image_cache" => (0..IMAGE_CACHE_ITEM_CAPACITIES.len())
                .map(|index| AdvancedSettings::image_cache_capacity_label(index).to_string())
                .collect(),
            _ => return None,
        };
        Some(options)
    }

    pub(super) fn toggle(&self, key: &'static str) -> bool {
        self.toggles.get(key).copied().unwrap_or(false)
    }

    pub(super) fn dropdown(&self, key: &'static str) -> usize {
        self.dropdown_values.get(key).copied().unwrap_or(0)
    }

    pub(super) fn set_dropdown_value(
        &mut self,
        key: &'static str,
        value: usize,
        _cx: &mut Context<Self>,
    ) {
        self.dropdown_values.insert(key, value);
        if key == "output_device" {
            self.preferences.audio.output_device_id = value
                .checked_sub(1)
                .and_then(|index| self.output_devices.get(index))
                .map(|device| device.id.clone());
        }
    }

    pub(in crate::ui::pages::library) fn restore_output_device(
        &mut self,
        device_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.preferences
            .audio
            .output_device_id
            .clone_from(&device_id);
        self.dropdown_values.insert(
            "output_device",
            output_device_index(&self.output_devices, device_id.as_deref()),
        );
        let store = cx.global_mut::<SettingsStore>();
        store.settings.audio.output_device_id = device_id;
        if let Err(error) = store.save() {
            tracing::error!(
                path = %store.path().display(),
                %error,
                "failed to save active audio output device"
            );
        }
        cx.notify();
    }

    pub(super) fn persist_preferences(&mut self, cx: &mut Context<Self>) {
        let previous_system_media_enabled = cx
            .global::<SettingsStore>()
            .settings
            .general
            .system_media_integration;
        let previous_file_types = cx
            .global::<SettingsStore>()
            .settings
            .library
            .scan_file_types
            .clone();
        let previous_output_device_id = cx
            .global::<SettingsStore>()
            .settings
            .audio
            .output_device_id
            .clone();
        let previous_statistics_enabled = cx
            .global::<SettingsStore>()
            .settings
            .privacy
            .collect_listening_statistics;
        let previous_online_lookups_enabled = cx
            .global::<SettingsStore>()
            .settings
            .privacy
            .allow_online_lookups;
        let previous_lyrics_fetch_enabled =
            cx.global::<SettingsStore>().settings.lyrics.fetch_online;
        let previous_artwork_fetch_enabled =
            cx.global::<SettingsStore>().settings.artwork.fetch_online;
        let toggles = self.toggles.clone();
        let dropdown_values = self.dropdown_values.clone();
        let toggle = |key| toggles.get(key).copied().unwrap_or(false);
        let dropdown = |key| dropdown_values.get(key).copied().unwrap_or(0);

        self.preferences.general.resume_playback = toggle("resume_playback");
        self.preferences.general.remember_window_size_and_position = toggle("remember_window");
        self.preferences.general.remember_layout = toggle("remember_layout");
        self.preferences.general.system_media_integration = toggle("system_media");
        self.preferences.appearance.use_album_art_colors = toggle("album_art_colors");
        self.preferences.appearance.reduce_motion = toggle("reduce_motion");
        self.preferences.library.remember_sorting_choices = toggle("remember_sorting");
        self.preferences.lyrics.fetch_online = toggle("fetch_lyrics");
        set_provider_enabled(
            &mut self.preferences,
            LyricsProvider::Youly,
            toggle("provider_youly"),
        );
        set_provider_enabled(
            &mut self.preferences,
            LyricsProvider::Lrclib,
            toggle("provider_lrclib"),
        );
        self.preferences.artwork.fetch_online = toggle("fetch_artwork");
        self.preferences.privacy.allow_online_lookups = toggle("online_lookups");
        self.preferences.privacy.collect_listening_statistics = toggle("listening_statistics");
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Mp3,
            toggle("scan_mp3"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Flac,
            toggle("scan_flac"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Wav,
            toggle("scan_wav"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::M4a,
            toggle("scan_m4a"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Ogg,
            toggle("scan_ogg"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Aac,
            toggle("scan_aac"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Opus,
            toggle("scan_opus"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Aiff,
            toggle("scan_aiff"),
        );
        set_file_type(
            &mut self.preferences.library.scan_file_types,
            AudioFileType::Mp2,
            toggle("scan_mp2"),
        );
        self.preferences.general.startup_destination = if dropdown("startup_location") == 0 {
            StartupDestination::Player
        } else {
            StartupDestination::LibraryHome
        };
        self.preferences.playback.seek_amount_seconds =
            [5, 10, 15, 30][dropdown("seek_amount").min(3)];
        self.preferences.advanced.image_cache_capacity_items =
            AdvancedSettings::capacity_for_index(dropdown("image_cache"));
        let cache_capacity = usize::from(self.preferences.advanced.image_cache_capacity_items);
        let image_cache = cx.global_mut::<ImageCache>();
        if image_cache.images.cap().get() != cache_capacity {
            image_cache.resize(cache_capacity);
        }
        self.preferences.library.sort_choices = cx
            .global::<SettingsStore>()
            .settings
            .library
            .sort_choices
            .clone();
        self.preferences
            .appearance
            .theme_id
            .clone_from(&cx.global::<SettingsStore>().settings.appearance.theme_id);

        let store = cx.global_mut::<SettingsStore>();
        store.settings = self.preferences.clone();
        self.preference_save_generation = self.preference_save_generation.wrapping_add(1);
        let generation = self.preference_save_generation;
        cx.spawn(async move |settings, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(500))
                .await;
            let _ = settings.update(cx, |settings, cx| {
                if settings.preference_save_generation == generation {
                    let store = cx.global_mut::<SettingsStore>();
                    if let Err(error) = store.save() {
                        tracing::error!(
                            path = %store.path().display(),
                            %error,
                            "failed to save settings"
                        );
                    }
                }
            });
        })
        .detach();
        let system_media_enabled = self.preferences.general.system_media_integration;
        if previous_statistics_enabled && !self.preferences.privacy.collect_listening_statistics {
            let controller = cx.global::<Controller>().clone();
            controller.state.update(cx, |state, cx| {
                state.metrics_session = None;
                cx.notify();
            });
        }
        if previous_online_lookups_enabled != self.preferences.privacy.allow_online_lookups {
            let enabled = self.preferences.privacy.allow_online_lookups;
            let controller = cx.global::<Controller>();
            let _ = controller.image_processor_tx.send(
                crate::controller::commands::ImageProcessorCommand::SetOnlineLookupsEnabled(
                    enabled,
                ),
            );
        }
        if previous_lyrics_fetch_enabled != self.preferences.lyrics.fetch_online
            || previous_online_lookups_enabled != self.preferences.privacy.allow_online_lookups
        {
            let _ = cx.global::<Controller>().lyrics_manager_tx.send(
                crate::controller::commands::LyricsCommand::SetOnlineLookupsEnabled(
                    self.preferences.lyrics.fetch_online
                        && self.preferences.privacy.allow_online_lookups,
                ),
            );
        }
        if previous_artwork_fetch_enabled != self.preferences.artwork.fetch_online {
            let _ = cx.global::<Controller>().image_processor_tx.send(
                crate::controller::commands::ImageProcessorCommand::SetArtworkFetchEnabled(
                    self.preferences.artwork.fetch_online,
                ),
            );
        }
        if system_media_enabled != previous_system_media_enabled {
            let _ = cx
                .global::<Controller>()
                .system_integration_tx
                .send(SystemIntegrationCommand::SetEnabled(system_media_enabled));
        }
        if self.preferences.library.scan_file_types != previous_file_types {
            let _ = cx.global::<Controller>().scanner_tx.send(
                crate::controller::commands::ScannerCommand::SetFileTypes(
                    self.preferences.library.scan_file_types.clone(),
                ),
            );
        }
        if self.preferences.audio.output_device_id != previous_output_device_id {
            let _ = cx.global::<Controller>().audio_tx.send(
                crate::controller::commands::AudioCommand::SetOutputDevice(
                    self.preferences.audio.output_device_id.clone(),
                ),
            );
        }
    }

    pub(super) fn persist_keybindings(&mut self, cx: &mut Context<Self>) {
        let keyboard = self.preferences.keyboard.clone();
        let keybindings = cx.global_mut::<KeyboardBindingsStore>();
        keybindings.settings = keyboard.clone();
        if let Err(error) = keybindings.save() {
            tracing::error!(%error, "failed to save keyboard bindings");
        }
        cx.global_mut::<SettingsStore>().settings.keyboard = keyboard;
    }

    fn cancel_shortcut_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording_shortcut.take().is_some() {
            crate::ui::global_keybinds::set_shortcut_recording(false, cx);
            cx.notify();
        }
    }
}

fn canonical_keystroke(keystroke: &gpui::Keystroke) -> String {
    let modifiers = &keystroke.modifiers;
    let mut parts = Vec::new();
    if modifiers.control {
        parts.push("ctrl");
    }
    if modifiers.alt {
        parts.push("alt");
    }
    if modifiers.shift {
        parts.push("shift");
    }
    if modifiers.platform {
        parts.push("cmd");
    }
    if modifiers.function {
        parts.push("fn");
    }
    parts.push(keystroke.key.as_str());
    parts.join("-")
}

fn provider_enabled(settings: &Settings, provider: LyricsProvider) -> bool {
    settings
        .lyrics
        .providers
        .iter()
        .find(|preference| preference.provider == provider)
        .is_none_or(|preference| preference.enabled)
}

fn set_provider_enabled(settings: &mut Settings, provider: LyricsProvider, enabled: bool) {
    if let Some(preference) = settings
        .lyrics
        .providers
        .iter_mut()
        .find(|preference| preference.provider == provider)
    {
        preference.enabled = enabled;
    } else {
        settings
            .lyrics
            .providers
            .push(crate::settings::LyricsProviderPreference { provider, enabled });
    }
}

fn set_file_type(
    file_types: &mut BTreeSet<AudioFileType>,
    file_type: AudioFileType,
    enabled: bool,
) {
    if enabled {
        file_types.insert(file_type);
    } else {
        file_types.remove(&file_type);
    }
}

const fn seek_amount_index(seconds: u16) -> usize {
    match seconds {
        5 => 0,
        15 => 2,
        30 => 3,
        _ => 1,
    }
}

fn output_device_index(devices: &[AudioOutputDevice], device_id: Option<&str>) -> usize {
    device_id
        .and_then(|id| devices.iter().position(|device| device.id == id))
        .map_or(0, |index| index + 1)
}

fn advance_settings_scroll(
    settings: Entity<SettingsSection>,
    scroll_handle: ScrollHandle,
    category_index: usize,
    window: &mut Window,
) {
    window.on_next_frame(move |window, cx| {
        let (offset, animating) = settings.update(cx, |state, cx| {
            let smooth = &mut state.smooth_scroll[category_index];
            let animating = smooth.update();
            cx.notify();
            (smooth.current(), animating)
        });
        let current = scroll_handle.offset();
        scroll_handle.set_offset(point(current.x, offset));

        if animating {
            window.request_animation_frame();
            advance_settings_scroll(settings, scroll_handle, category_index, window);
        }
    });
}

impl Render for SettingsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let entity = cx.entity();
        let selected = self.selected;
        let generation = self.generation;
        let text_size = self.text_size.read(cx).value();
        let lyrics_sync = self.lyrics_sync.read(cx).value();
        let reduce_motion = self.toggle("reduce_motion");
        let active_theme_name = cx
            .global::<SettingsStore>()
            .settings
            .appearance
            .theme_id
            .as_str();
        let active_theme_name = cx
            .global::<ThemeManager>()
            .get(active_theme_name)
            .map_or("Unknown theme", |theme| theme.metadata.name.as_str())
            .to_string();

        let is_transitioning = self.target_category != self.settled_category
            || self.previous_category != self.target_category;
        let direction = match self
            .target_category
            .index()
            .cmp(&self.previous_category.index())
        {
            std::cmp::Ordering::Less => -1.0,
            std::cmp::Ordering::Equal => 0.0,
            std::cmp::Ordering::Greater => 1.0,
        };
        let scroll_handle = self.scroll_handles[selected.index()].clone();
        let incoming_page = selected.page(
            self,
            &entity,
            &theme,
            &active_theme_name,
            text_size,
            lyrics_sync,
            scroll_handle,
        );
        let incoming = if reduce_motion || !is_transitioning {
            incoming_page.into_any_element()
        } else {
            let entity_for_settle = entity.clone();
            incoming_page
                .motion(ElementId::NamedInteger(
                    "settings_incoming".into(),
                    generation,
                ))
                .transition(page_transition())
                .enter(move |style| style.left(px(24.0 * direction)).opacity(0.0))
                .base(|style| style.left(px(0.0)).opacity(1.0))
                .on_settle(move |(), _, cx| {
                    entity_for_settle.update(cx, |settings, cx| {
                        if settings.generation == generation
                            && settings.selected == selected
                            && settings.target_category == selected
                        {
                            settings.settled_category = selected;
                            settings.previous_category = selected;
                            cx.notify();
                        }
                    });
                })
                .into_any_element()
        };

        let recording_focus = self.recording_focus.clone();
        let recording_entity = entity.clone();

        div()
            .id("settings_page")
            .relative()
            .track_focus(&recording_focus)
            .on_key_down(move |event, _, cx| {
                if event.is_held {
                    return;
                }

                let key = event.keystroke.key.to_ascii_lowercase();
                if matches!(
                    key.as_str(),
                    "control" | "ctrl" | "shift" | "alt" | "meta" | "command"
                ) {
                    return;
                }

                let binding = canonical_keystroke(&event.keystroke);
                let recorded = recording_entity.update(cx, |settings, cx| {
                    let Some(action) = settings.recording_shortcut.take() else {
                        return false;
                    };
                    if key != "escape" {
                        settings
                            .preferences
                            .keyboard
                            .binding_overrides
                            .insert(action.to_string(), vec![binding]);
                        settings.persist_keybindings(cx);
                    }
                    cx.notify();
                    true
                });
                if recorded {
                    cx.stop_propagation();
                    crate::ui::global_keybinds::set_shortcut_recording(false, cx);
                }
            })
            .w_full()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .text_color(theme.settings_text)
            .child(sidebar::render(
                &entity,
                selected,
                if window.bounds().size.width < px(620.0) {
                    180.0
                } else {
                    220.0
                },
                &theme,
            ))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h_full()
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .overflow_hidden()
                    .child(incoming),
            )
    }
}
