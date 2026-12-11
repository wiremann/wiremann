use gpui::{
    App, AppContext, Context, ElementId, Entity, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    div, px,
};

use crate::settings::{KeyboardBindingsStore, SettingsStore};
use crate::ui::{
    animations::page_transition,
    global_keybinds::{self, SHORTCUTS},
    theme::Theme,
};
use wgpui_motion::prelude::MotionExt;

#[derive(Clone)]
pub struct KeybindsOverlay {
    pub visible: Entity<bool>,
    scroll_handle: ScrollHandle,
    mounted: bool,
    generation: u64,
    last_visible: bool,
}

#[derive(Clone)]
pub struct KeybindsOverlayHandle(pub Entity<KeybindsOverlay>);

impl Global for KeybindsOverlayHandle {}

impl KeybindsOverlay {
    pub fn new(cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            visible: cx.new(|_| false),
            scroll_handle: ScrollHandle::new(),
            mounted: false,
            generation: 0,
            last_visible: false,
        })
    }
}

impl KeybindsOverlay {
    pub fn toggle(&self, cx: &mut App) {
        self.visible.update(cx, |v, cx| {
            *v = !*v;
            cx.notify();
        });
    }
}

impl Render for KeybindsOverlay {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let visible = *self.visible.read(cx);

        if visible {
            if !self.last_visible {
                self.generation = self.generation.wrapping_add(1);
            }
            self.mounted = true;
        } else if !self.mounted {
            self.last_visible = false;
            return div().into_any_element();
        }

        self.last_visible = visible;
        let generation = self.generation;
        let overlay_entity = cx.entity();
        let seek_amount = cx
            .global::<SettingsStore>()
            .settings
            .playback
            .seek_amount_seconds;
        let binding_overrides = &cx
            .global::<KeyboardBindingsStore>()
            .settings
            .binding_overrides;
        let mut shortcuts = Vec::new();
        for &(id, action) in SHORTCUTS {
            let bindings = binding_overrides
                .get(id)
                .cloned()
                .unwrap_or_else(|| global_keybinds::default_bindings(id));
            let action = match id {
                "seek_back" => format!("Seek Back {seek_amount}s"),
                "seek_forward" => format!("Seek Forward {seek_amount}s"),
                "show_library" => "Library Page".to_string(),
                "show_player" => "Player Page".to_string(),
                "show_playlists" => "Playlists Page".to_string(),
                _ => action.to_string(),
            };
            shortcuts.extend(
                bindings
                    .into_iter()
                    .map(|binding| (format_binding(&binding), action.clone())),
            );
        }

        let platform = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        shortcuts.extend([
            (
                format_binding(&format!("{platform}-tab")),
                "Next Page".to_string(),
            ),
            (
                format_binding(&format!("{platform}-shift-tab")),
                "Previous Page".to_string(),
            ),
            ("?".to_string(), "Toggle This Help".to_string()),
        ]);

        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("keybinds_overlay_bg")
            .absolute()
            .size_full()
            .top_0()
            .left_0()
            .bg(theme.keyboard_shortcuts_overlay_bg)
            .flex()
            .items_center()
            .justify_center()
            .on_click({
                let visible = self.visible.clone();
                move |_, _, cx| {
                    visible.update(cx, |v, cx| {
                        *v = false;
                        cx.notify();
                    });
                }
            })
            .opacity(1.0)
            .motion(ElementId::NamedInteger(
                "keybinds_overlay".into(),
                generation,
            ))
            .transition(page_transition())
            .enter(|style| style.opacity(0.0))
            .exit_when(!visible, |style| style.opacity(0.0))
            .on_exit_complete(move |(), _, cx| {
                overlay_entity.update(cx, |this, cx| {
                    this.mounted = false;
                    cx.notify();
                });
            })
            .child(
                div()
                    .id("keybinds_overlay_modal")
                    .bg(theme.keyboard_shortcuts_dialog_bg)
                    .border_1()
                    .border_color(theme.border)
                    .rounded_xl()
                    .p_8()
                    .min_w(px(400.0))
                    .h(px(540.0))
                    .flex()
                    .flex_col()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .relative()
                    .top_0()
                    .opacity(1.0)
                    .motion(ElementId::NamedInteger("keybinds_modal".into(), generation))
                    .transition(page_transition())
                    .enter(|style| style.top(px(12.0)).opacity(0.0))
                    .variant_when(!visible, |style| style.top(px(12.0)).opacity(0.0))
                    .child(
                        div()
                            .id("keybinds_header")
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.keyboard_shortcuts_text)
                            .child("Keyboard Shortcuts"),
                    )
                    .child(
                        div()
                            .id("keybinds_sep_top")
                            .w_full()
                            .h(px(1.0))
                            .bg(theme.border),
                    )
                    .child(
                        div()
                            .id("keybinds_shortcuts_scroll")
                            .flex_1()
                            .flex()
                            .flex_col()
                            .overflow_scroll()
                            .track_scroll(&scroll_handle)
                            .children(shortcuts.into_iter().map(|(key, action)| {
                                div()
                                    .id(format!("shortcut_{action}"))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .py_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.keyboard_shortcuts_text)
                                            .child(action),
                                    )
                                    .child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(theme.keyboard_shortcuts_key_bg)
                                            .text_sm()
                                            .font_family("JetBrains Mono")
                                            .text_color(theme.keyboard_shortcuts_text)
                                            .child(key),
                                    )
                            })),
                    )
                    .child(
                        div()
                            .id("keybinds_sep_bot")
                            .w_full()
                            .h(px(1.0))
                            .bg(theme.border),
                    )
                    .child(
                        div()
                            .id("keybinds_close_hint")
                            .flex_shrink_0()
                            .text_sm()
                            .text_color(theme.keyboard_shortcuts_text)
                            .child("Click anywhere outside to close"),
                    ),
            )
            .into_any_element()
    }
}

fn format_binding(binding: &str) -> String {
    binding
        .split(['-', '+'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "shift" => "Shift".to_string(),
            "alt" => "Alt".to_string(),
            "cmd" | "command" | "meta" | "super" | "platform" => "Cmd".to_string(),
            "fn" => "Fn".to_string(),
            "space" => "Space".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            key if key.chars().count() == 1 => key.to_ascii_uppercase(),
            key => {
                let mut chars = key.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}
