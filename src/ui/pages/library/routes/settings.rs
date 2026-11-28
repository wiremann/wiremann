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
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{animations::page_transition, components::slider::SliderState, theme::Theme};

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

    fn page(
        self,
        settings: &SettingsSection,
        entity: Entity<SettingsSection>,
        theme: &Theme,
        text_size: f32,
        lyrics_sync: f32,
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
            .w_full()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_scroll()
            .px_6()
            .pt_8()
            .pb_10()
            .child(header)
            .children(content)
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
    outgoing: Option<SettingsCategory>,
    generation: u64,
    outgoing_generation: u64,
    toggles: HashMap<&'static str, bool>,
    dropdown_values: HashMap<&'static str, usize>,
    open_dropdown: Option<&'static str>,
    pub(super) text_size: Entity<SliderState>,
    pub(super) lyrics_sync: Entity<SliderState>,
    pub(super) search: String,
    recording_shortcut: Option<&'static str>,
}

impl SettingsSection {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            selected: SettingsCategory::General,
            outgoing: None,
            generation: 0,
            outgoing_generation: 0,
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let entity = cx.entity();
        let selected = self.selected;
        let generation = self.generation;
        let text_size = self.text_size.read(cx).value();
        let lyrics_sync = self.lyrics_sync.read(cx).value();
        let reduce_motion = self.toggle("reduce_motion");

        let incoming_page = selected.page(self, entity.clone(), &theme, text_size, lyrics_sync);
        let incoming = if reduce_motion {
            incoming_page.into_any_element()
        } else {
            incoming_page
                .motion(ElementId::NamedInteger(
                    "settings_incoming".into(),
                    generation,
                ))
                .transition(page_transition())
                .enter(|style| style.opacity(0.0))
                .base(|style| style.opacity(1.0))
                .into_any_element()
        };

        let outgoing = (!reduce_motion)
            .then_some(self.outgoing)
            .flatten()
            .map(|category| {
                let outgoing_generation = self.outgoing_generation;
                let entity_for_exit = entity.clone();
                category
                    .page(self, entity.clone(), &theme, text_size, lyrics_sync)
                    .motion(ElementId::NamedInteger(
                        "settings_outgoing".into(),
                        outgoing_generation,
                    ))
                    .transition(page_transition())
                    .exit_when(true, |style| style.opacity(0.0))
                    .on_exit_complete(move |_, _, cx| {
                        entity_for_exit.update(cx, |settings, cx| {
                            if settings.outgoing_generation == outgoing_generation {
                                settings.outgoing = None;
                                cx.notify();
                            }
                        });
                    })
                    .into_any_element()
            });

        div()
            .id("settings_page")
            .w_full()
            .h_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .text_color(theme.settings_text)
            .child(sidebar::render(entity.clone(), selected, &theme))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h_full()
                    .min_w_0()
                    .min_h_0()
                    .flex_1()
                    .overflow_hidden()
                    .when_some(outgoing, |this, outgoing| {
                        this.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .h_full()
                                .child(outgoing),
                        )
                    })
                    .child(incoming),
            )
    }
}
