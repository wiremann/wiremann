use gpui::{
    App, AppContext, Context, ElementId, Entity, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    div, px, rgb, rgba,
};

use crate::settings::SettingsStore;
use crate::ui::{animations::page_transition, theme::Theme};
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
        let shortcuts = vec![
            ("Space / K".to_string(), "Play / Pause".to_string()),
            ("Ctrl+Left".to_string(), "Previous Track".to_string()),
            ("Ctrl+Right".to_string(), "Next Track".to_string()),
            ("Left".to_string(), format!("Seek Back {seek_amount}s")),
            ("Right".to_string(), format!("Seek Forward {seek_amount}s")),
            ("Shift+S".to_string(), "Toggle Shuffle".to_string()),
            ("Shift+R".to_string(), "Toggle Repeat".to_string()),
            ("Ctrl+Tab".to_string(), "Next Page".to_string()),
            ("Ctrl+Shift+Tab".to_string(), "Previous Page".to_string()),
            ("Ctrl+1".to_string(), "Library Page".to_string()),
            ("Ctrl+2".to_string(), "Player Page".to_string()),
            ("Ctrl+3".to_string(), "Playlists Page".to_string()),
            ("?".to_string(), "Toggle This Help".to_string()),
        ];

        let scroll_handle = self.scroll_handle.clone();

        div()
            .id("keybinds_overlay_bg")
            .absolute()
            .size_full()
            .top_0()
            .left_0()
            .bg(rgba(0x000000B3))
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
            .on_exit_complete(move |_, _, cx| {
                overlay_entity.update(cx, |this, cx| {
                    this.mounted = false;
                    cx.notify();
                });
            })
            .child(
                div()
                    .id("keybinds_overlay_modal")
                    .bg(rgb(0x1A1A1A))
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
                            .text_color(theme.library_text)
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
                                            .text_color(theme.library_text)
                                            .child(action),
                                    )
                                    .child(
                                        div()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(rgba(0xFFFFFF14))
                                            .text_sm()
                                            .font_family("JetBrains Mono")
                                            .text_color(theme.library_text)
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
                            .text_color(theme.library_text)
                            .child("Click anywhere outside to close"),
                    ),
            )
            .into_any_element()
    }
}
