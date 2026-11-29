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
    AppContext, Bounds, Context, ElementId, Entity, InteractiveElement, IntoElement, IsZero,
    ParentElement, Pixels, Render, ScrollHandle, SmoothScrollState, StatefulInteractiveElement,
    Styled, Window, div, point, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{
    animations::page_transition,
    components::{
        bounds_observer::observe_bounds,
        scrollbar::{RightPad, floating_scrollbar},
        slider::SliderState,
    },
    theme::Theme,
};

use self::components::{dropdown_menu, page_header};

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
            Self::General => general::render(settings, entity.clone(), theme),
            Self::Appearance => appearance::render(settings, entity.clone(), text_size, theme),
            Self::Playback => playback::render(settings, entity.clone(), theme),
            Self::Audio => audio::render(settings, entity.clone(), theme),
            Self::Library => library::render(settings, entity.clone(), theme),
            Self::Lyrics => lyrics::render(settings, entity.clone(), lyrics_sync, theme),
            Self::Artwork => artwork::render(settings, entity.clone(), theme),
            Self::Privacy => privacy::render(settings, entity.clone(), theme),
            Self::Keyboard => keyboard::render(settings, entity.clone(), theme),
            Self::Advanced => advanced::render(settings, entity.clone(), theme),
        };

        let dropdown = settings.open_dropdown.and_then(|id| {
            let options = SettingsSection::dropdown_options(id)?;
            let anchor = settings.dropdown_bounds?;
            let page = settings.page_bounds?;
            Some(
                dropdown_menu(
                    id,
                    options,
                    entity.clone(),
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
    smooth_scroll: [SmoothScrollState; 10],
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
            dropdown_bounds: None,
            page_bounds: None,
            smooth_scroll: std::array::from_fn(|_| SmoothScrollState::default()),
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

    fn dropdown_options(id: &'static str) -> Option<&'static [&'static str]> {
        match id {
            "startup_location" => Some(&["Player", "Library Home"]),
            "theme" => Some(&["Dark", "Light", "System"]),
            "seek_amount" => Some(&["5 seconds", "10 seconds", "15 seconds", "30 seconds"]),
            "output_device" => Some(&[
                "System Default",
                "Built-in Speakers",
                "USB Audio Device",
                "Bluetooth Headphones",
            ]),
            "image_cache" => Some(&["64 MB", "128 MB", "256 MB", "512 MB", "1 GB"]),
            _ => None,
        }
    }

    pub(super) fn toggle(&self, key: &'static str) -> bool {
        self.toggles.get(key).copied().unwrap_or(false)
    }

    pub(super) fn dropdown(&self, key: &'static str) -> usize {
        self.dropdown_values.get(key).copied().unwrap_or(0)
    }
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
