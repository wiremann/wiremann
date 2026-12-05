use super::navbar::NavBar;
use crate::controller::Controller;
use crate::controller::state::PlaybackStatus;
use crate::settings::SettingsStore;
use crate::ui::components::{
    Page,
    icons::{Icons, icon},
};
use crate::ui::popout::PopOutHandle;
use crate::ui::popout::{PopOutState, toggle_pop_out};
use crate::ui::theme::Theme;
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Render, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};
use std::time::Duration;
use wgpui_motion::prelude::{MotionExt, Params, SpacingParams, Timeline, linear};

#[derive(Clone)]
pub struct Titlebar {
    pub navbar: Entity<NavBar>,
}

impl Render for Titlebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let popout_enabled = cx.global::<PopOutState>().enabled;
        let page = *cx.global::<Page>();
        let is_maximized = window.is_maximized();

        div()
            .id("titlebar")
            .h_12()
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.titlebar_bg)
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                window.start_window_move();
            })
            .on_click(|event, window, _| {
                if event.click_count() >= 2 {
                    window.zoom_window();
                }
            })
            .child(
                div()
                    .id("titlebar_left")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_start()
                    .pl_4()
                    .when(!popout_enabled && page == Page::Library, |this| {
                        this.child(
                            div()
                                .id("titlebar_add_music")
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .bg(theme.library_playlists_section_create_button_bg)
                                .text_color(theme.library_playlists_section_create_button_text)
                                .cursor_pointer()
                                .hover(|this| {
                                    this.bg(theme.library_playlists_section_create_button_bg_hover)
                                })
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click(|_, _, cx| pick_and_scan_music_folder(cx))
                                .child(icon(Icons::FolderPlus).size_4())
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child("Add Music"),
                                ),
                        )
                    }),
            )
            .when(!popout_enabled, |this| {
                this.child(
                    div()
                        .id("titlebar_nav")
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .px_4()
                        .py_1()
                        .text_color(theme.titlebar_text)
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            })
                        .child(self.navbar.clone()),
                )
            })
            .child(
                div()
                    .id("titlebar_right")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .px_4()
                    .text_color(theme.titlebar_text)
                    .child(
                        div()
                            .id("popout_btn")
                            .h_8()
                            .w_8()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                            .text_color(theme.titlebar_window_icons_text)
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            })
                            .on_click(|_, window, cx| toggle_pop_out(window, cx))
                            .child(icon(Icons::PopOut)),
                    )
                    .when(!popout_enabled, |this| {
                        this.child(
                            div()
                                .id("help_btn")
                                .h_8()
                                .w_8()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                                .text_color(theme.titlebar_window_icons_text)
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click({
                                    move |_, _, cx| {
                                        let handle = cx
                                            .global::<
                                                crate::ui::components::keybinds_overlay::KeybindsOverlayHandle,
                                            >()
                                            .clone();
                                        handle.0.update(cx, |overlay, cx| overlay.toggle(cx));
                                    }
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("?"),
                                ),
                        )
                    })
                    .when(!popout_enabled, |this| {
                        this.child(
                            div()
                                .id("win_min_btn")
                                .h_8()
                                .w_8()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                                .text_color(theme.titlebar_window_icons_text)
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| window.minimize_window())
                                .child(icon(Icons::WinMin)),
                        )
                    })
                    .when(!popout_enabled, |this| {
                        this.child(
                            div()
                                .id("win_max_btn")
                                .h_8()
                                .w_8()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                                .text_color(theme.titlebar_window_icons_text)
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| window.zoom_window())
                                .child(if is_maximized {
                                    icon(Icons::WinRes)
                                } else {
                                    icon(Icons::WinMax)
                                }),
                        )
                    })
                    .when(!popout_enabled, |this| {
                        this.child(
                            div()
                                .id("win_close_btn")
                                .h_8()
                                .w_8()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                                .text_color(theme.titlebar_window_icons_text)
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                })
                                .on_click(|_, window, _| window.remove_window())
                                .child(icon(Icons::WinClose)),
                        )
                    }),
            )
    }
}

pub(crate) fn pick_and_scan_music_folder(cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    let root = cx.global::<PopOutHandle>().0.clone();
    cx.spawn(async move |cx| {
        if let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await {
            let path = folder.path().to_path_buf();
            let result = cx.update(|cx| match controller.register_music_source(&path, cx) {
                Ok(true) => Ok(()),
                Ok(false) => controller.rescan_music_source(&path, cx),
                Err(error) => Err(error),
            });
            if let Err(error) = result {
                root.update(cx, |wiremann, cx| {
                    wiremann.toast_manager.update(cx, |toasts, cx| {
                        toasts.error(
                            format!("Could not add music from {}: {error}", path.display()),
                            cx,
                        );
                    });
                });
            }
        }
    })
    .detach();
}

#[allow(dead_code)]
fn mini_player(
    theme: &Theme,
    track: &crate::controller::state::Track,
    current_image: Option<&std::sync::Arc<gpui::RenderImage>>,
    is_playing: bool,
    controller: &Controller,
    artist: &str,
) -> impl IntoElement {
    let title = track.title.to_string();
    let char_w = 8.5_f32;
    let container_w = 100.0_f32;
    let est_text_w = title.len() as f32 * char_w;
    let scroll_range = (est_text_w - container_w).max(0.0);

    div()
        .id("mini_player")
        .h_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .child(
            div()
                .id("mini_album_art")
                .size_8()
                .flex_shrink_0()
                .rounded_md()
                .overflow_hidden()
                .child(if let Some(img_src) = current_image {
                    img(img_src.clone())
                        .object_fit(gpui::ObjectFit::Contain)
                        .size_full()
                        .into_any_element()
                } else {
                    let text_color = theme.titlebar_window_icons_text;
                    icon(Icons::Music)
                        .size_full()
                        .text_color(text_color)
                        .into_any_element()
                }),
        )
        .child(
            div()
                .id("mini_track_info")
                .flex_col()
                .gap_0()
                .min_w_0()
                .child({
                    if scroll_range > 0.0 {
                        let scroll_dur = Duration::from_secs_f32(1.5 + title.len() as f32 * 0.12);
                        let total_width = container_w + scroll_range;
                        div()
                            .id("mini_title_scroll_container")
                            .w(px(container_w))
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("mini_title_scroll_text")
                                    .flex()
                                    .flex_row()
                                    .text_color(theme.titlebar_text)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .whitespace_nowrap()
                                    .child(title.clone())
                                    .child(title)
                                    .relative()
                                    .motion("mini_title_scroll")
                                    .timeline(
                                        Timeline::new(scroll_dur)
                                            .curve(linear())
                                            .looping()
                                            .key(0.0, Params::new().inset_left(0.0))
                                            .key(1.0, Params::new().inset_left(-total_width)),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .id("mini_title_static")
                            .w(px(container_w))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_color(theme.titlebar_text)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .into_any_element()
                    }
                })
                .child(
                    div()
                        .text_color(theme.titlebar_window_icons_text)
                        .text_xs()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(artist.to_string()),
                ),
        )
        .child(
            div()
                .id("mini_controls")
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("mini_seek_back")
                        .h_8()
                        .w_8()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme.titlebar_window_icons_text)
                        .text_xs()
                        .cursor_pointer()
                        .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click({
                            let controller = controller.clone();
                            move |_, _, cx| {
                                let state = controller.state.read(cx);
                                let pos = state.playback.position;
                                let seconds = cx
                                    .global::<SettingsStore>()
                                    .settings
                                    .playback
                                    .seek_amount_seconds;
                                let new_pos =
                                    pos.saturating_sub(Duration::from_secs(u64::from(seconds)));
                                controller.seek(new_pos);
                            }
                        })
                        .child(icon(Icons::Prev)),
                )
                .child(
                    div()
                        .id("mini_play_pause")
                        .h_8()
                        .w_8()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme.titlebar_window_icons_text)
                        .cursor_pointer()
                        .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(move |_, _, cx| {
                            let controller = cx.global::<Controller>().clone();
                            let status = controller.state.read(cx).playback.status;
                            if status == PlaybackStatus::Playing {
                                controller.pause();
                            } else {
                                controller.play();
                            }
                        })
                        .child(if is_playing {
                            icon(Icons::Pause)
                        } else {
                            icon(Icons::Play)
                        }),
                )
                .child(
                    div()
                        .id("mini_seek_forward")
                        .h_8()
                        .w_8()
                        .rounded_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme.titlebar_window_icons_text)
                        .text_xs()
                        .cursor_pointer()
                        .hover(|this| this.bg(theme.titlebar_window_icons_bg_hover))
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click({
                            let controller = controller.clone();
                            move |_, _, cx| {
                                let state = controller.state.read(cx);
                                let pos = state.playback.position;
                                let track = state
                                    .playback
                                    .current
                                    .and_then(|id| state.library.tracks.get(&id));
                                let max_dur = track.map_or(Duration::ZERO, |t| t.duration);
                                let seconds = cx
                                    .global::<SettingsStore>()
                                    .settings
                                    .playback
                                    .seek_amount_seconds;
                                let new_pos =
                                    (pos + Duration::from_secs(u64::from(seconds))).min(max_dur);
                                controller.seek(new_pos);
                            }
                        })
                        .child(icon(Icons::Next)),
                ),
        )
}

impl Titlebar {
    pub fn new(cx: &mut App) -> Titlebar {
        let navbar = cx.new(|_| NavBar::new());
        Titlebar { navbar }
    }
}
