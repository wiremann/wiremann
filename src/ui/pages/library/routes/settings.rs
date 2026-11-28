mod advanced;
mod appearance;
mod artwork;
mod audio;
mod components;
mod general;
mod keyboard;
mod library;
mod lyrics;
mod playback;
mod privacy;
mod sidebar;

use std::collections::HashMap;

use gpui::{
    AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{
    animations::page_transition,
    components::{
        scrollbar::{RightPad, floating_scrollbar},
        slider::SliderState,
    },
    theme::Theme,
};

use self::components::page_header;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SettingsCategory {
    General,
    Appearance,
    Playback,
    Audio,
    Library,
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
            Self::Lyrics => Icons::SettingsLyrics,
            Self::Artwork => Icons::SettingsArtwork,
            Self::Privacy => Icons::SettingsPrivacy,
            Self::Keyboard => Icons::SettingsKeyboard,
            Self::Advanced => Icons::SettingsAdvanced,
        }
    }

    const ALL: [Self; 10] = [
        Self::General,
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
            Self::Lyrics => "Lyrics",
            Self::Artwork => "Artwork",
            Self::Privacy => "Privacy & Integration",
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
            Self::Lyrics => "lyrics",
            Self::Artwork => "artwork",
            Self::Privacy => "privacy",
            Self::Keyboard => "keyboard",
            Self::Advanced => "advanced",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::Appearance => 1,
            Self::Playback => 2,
            Self::Audio => 3,
            Self::Library => 4,
            Self::Lyrics => 5,
            Self::Artwork => 6,
            Self::Privacy => 7,
            Self::Keyboard => 8,
            Self::Advanced => 9,
        }
    }

    fn page(
        self,
        settings: &SettingsSection,
        entity: Entity<SettingsSection>,
        theme: &Theme,
        text_size: f32,
        lyrics_sync: f32,
        scroll_handle: ScrollHandle,
    ) -> gpui::Stateful<gpui::Div> {
        let header = page_header(self.title(), self.description(), theme);
        let content = match self {
            Self::General => general::render(settings, entity, theme),
            Self::Appearance => appearance::render(settings, entity, text_size, theme),
            Self::Playback => playback::render(settings, entity, theme),
            Self::Audio => audio::render(settings, entity, theme),
            Self::Library => library::render(settings, entity, theme),
            Self::Lyrics => lyrics::render(settings, entity, lyrics_sync, theme),
            Self::Artwork => artwork::render(settings, entity, theme),
            Self::Privacy => privacy::render(settings, entity, theme),
            Self::Keyboard => keyboard::render(settings, entity, theme),
            Self::Advanced => advanced::render(settings, entity, theme),
        };

        div()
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
                    .px_6()
                    .pt_8()
                    .pb_10()
                    .child(header)
                    .children(content),
            )
            .child(floating_scrollbar(
                format!("settings_scrollbar_{}", self.key()),
                scroll_handle,
                RightPad::Pad,
            ))
    }

    const fn description(self) -> &'static str {
        match self {
            Self::General => "Choose how Wiremann starts and remembers your workspace.",
            Self::Appearance => "Tune the look and feel of the player.",
            Self::Playback => "Adjust playback controls.",
            Self::Audio => "Choose where audio is sent.",
            Self::Library => "Manage library display and supported files.",
            Self::Lyrics => "Configure lyrics sources and synchronization.",
            Self::Artwork => "Configure online artwork lookup.",
            Self::Privacy => "Control online services and system integration.",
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
    pub(super) text_size: Entity<SliderState>,
    pub(super) lyrics_sync: Entity<SliderState>,
    pub(super) search: String,
    recording_shortcut: Option<&'static str>,
    scroll_handles: [ScrollHandle; 10],
}

impl SettingsSection {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            selected: SettingsCategory::General,
            settled_category: SettingsCategory::General,
            previous_category: SettingsCategory::General,
            target_category: SettingsCategory::General,
            generation: 0,
            toggles: HashMap::from([
                ("resume_playback", true),
                ("remember_window", true),
                ("remember_layout", true),
                ("album_art_colors", false),
                ("reduce_motion", false),
                ("high_contrast", false),
                ("remember_sorting", true),
                ("fetch_lyrics", true),
                ("provider_youly", true),
                ("provider_lrclib", true),
                ("fetch_artwork", true),
                ("online_lookups", true),
                ("listening_statistics", false),
                ("system_media", true),
                ("scan_mp3", true),
                ("scan_flac", true),
                ("scan_wav", true),
                ("scan_m4a", true),
                ("scan_ogg", true),
            ]),
            dropdown_values: HashMap::from([
                ("startup_location", 0),
                ("theme", 0),
                ("seek_amount", 1),
                ("output_device", 0),
                ("image_cache", 2),
            ]),
            open_dropdown: None,
            text_size: cx.new(|_| {
                SliderState::new()
                    .min(75.0)
                    .max(150.0)
                    .step(1.0)
                    .default_value(100.0)
            }),
            lyrics_sync: cx.new(|_| {
                SliderState::new()
                    .min(-500.0)
                    .max(500.0)
                    .step(10.0)
                    .default_value(80.0)
            }),
            search: String::new(),
            recording_shortcut: None,
            scroll_handles: std::array::from_fn(|_| ScrollHandle::new()),
        }
    }

    pub(super) fn toggle(&self, key: &'static str) -> bool {
        self.toggles.get(key).copied().unwrap_or(false)
    }

    pub(super) fn dropdown(&self, key: &'static str) -> usize {
        self.dropdown_values.get(key).copied().unwrap_or(0)
    }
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

        let is_transitioning = self.target_category != self.settled_category
            || self.previous_category != self.target_category;
        let direction = (self.target_category.index() as i32
            - self.previous_category.index() as i32)
            .signum() as f32;
        let scroll_handle = self.scroll_handles[selected.index()].clone();
        let incoming_page = selected.page(
            self,
            entity.clone(),
            &theme,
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
                .on_settle(move |_, _, cx| {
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

        div()
            .id("settings_page")
            .w_full()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .text_color(theme.settings_text)
            .child(sidebar::render(
                entity.clone(),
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
