pub mod scanning_status;

use crate::controller::Controller;
use crate::controller::events::ScanResult;
use crate::ui::{
    components::{
        icons::{Icons, icon},
        toasts::scanning_status::ScanningStatusToast,
    },
    theme::Theme,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wgpui_motion::prelude::{DurationExt, MotionExt, Transition, quint_out};

#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub created_at: Instant,
    pub duration: Option<Duration>,
    pub phase: ToastPhase,
}

#[derive(Clone)]
pub enum ToastKind {
    Info(String),
    Success(String),
    Error(String),
    ScanProgress(Entity<ScanningStatusToast>),
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastPhase {
    Idle,
    Exiting,
}

#[derive(Clone)]
pub struct ToastManager {
    pub toasts: Entity<Vec<Toast>>,
    next_id: u64,
    scan_organization: VecDeque<ScanResult>,
    playlist_name: String,
    organizer_scroll: ScrollHandle,
}

impl Render for ToastManager {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        div()
            .id("toast_manager")
            .absolute()
            .h_full()
            .w_full()
            .flex()
            .flex_col()
            .gap_4()
            .pt_20()
            .pr_8()
            .items_end()
            .justify_start()
            .children({
                let toasts_vec = self.toasts.read(cx).clone();
                let mut elements = Vec::new();

                for toast in &toasts_vec {
                    let id = toast.id;
                    let phase = toast.phase;
                    let toasts = self.toasts.clone();

                    let base = match &toast.kind {
                        ToastKind::ScanProgress(el) => div()
                            .id(format!("toast_scan_{id}"))
                            .relative()
                            .child(el.clone())
                            .on_click(move |_, _, cx| {
                                toasts.update(cx, |list, cx| {
                                    for t in list.iter_mut() {
                                        if t.id == id {
                                            t.phase = ToastPhase::Exiting;
                                        }
                                    }
                                    cx.notify();
                                });
                            }),

                        ToastKind::Info(msg) | ToastKind::Success(msg) | ToastKind::Error(msg) => {
                            let (accent, icon) = match &toast.kind {
                                ToastKind::Info(_) => {
                                    (theme.toast_info_accent, icon(Icons::ToastInfo))
                                }
                                ToastKind::Success(_) => {
                                    (theme.toast_success_accent, icon(Icons::ToastSuccess))
                                }
                                ToastKind::Error(_) => {
                                    (theme.toast_error_accent, icon(Icons::ToastError))
                                }
                                ToastKind::ScanProgress(_) => unreachable!(),
                            };

                            div()
                                .id(format!("toast_msg_{id}"))
                                .relative()
                                .flex()
                                .items_center()
                                .gap_4()
                                .px_3()
                                .py_3()
                                .min_w_80()
                                .max_w_128()
                                .min_h_16()
                                .max_h_32()
                                .bg(theme.toast_bg)
                                .border_1()
                                .border_color(accent)
                                .rounded_xl()
                                .block_mouse_except_scroll()
                                .child(
                                    div()
                                        .size_8()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_lg()
                                        .child(icon.size_8().text_color(accent)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_color(theme.toast_text)
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(msg.clone()),
                                )
                                .on_click(move |_, _, cx| {
                                    toasts.update(cx, |list, cx| {
                                        for t in list.iter_mut() {
                                            if t.id == id {
                                                t.phase = ToastPhase::Exiting;
                                            }
                                        }
                                        cx.notify();
                                    });
                                })
                        }
                    };

                    let toasts = self.toasts.clone();
                    elements.push(
                        base.relative()
                            .left(px(0.0))
                            .opacity(1.0)
                            .motion(("toast", id))
                            .transition(Transition::new(250.ms()).curve(quint_out()))
                            .enter(|style| style.left(px(80.0)).opacity(0.0))
                            .exit_when(phase == ToastPhase::Exiting, |style| {
                                style.left(px(80.0)).opacity(0.0)
                            })
                            .on_exit_complete(move |_, _, cx| {
                                toasts.update(cx, |list, cx| {
                                    list.retain(|toast| toast.id != id);
                                    cx.notify();
                                });
                            })
                            .into_any_element(),
                    );
                }

                if let Some(result) = self.scan_organization.front().cloned() {
                    let controller = cx.global::<Controller>().clone();
                    let mut playlists = controller
                        .state
                        .read(cx)
                        .library
                        .playlists
                        .values()
                        .map(|playlist| (playlist.id, playlist.name.to_string()))
                        .collect::<Vec<_>>();
                    playlists.sort_by(|left, right| {
                        left.1
                            .to_lowercase()
                            .cmp(&right.1.to_lowercase())
                            .then_with(|| left.0.0.cmp(&right.0.0))
                    });
                    let manager = cx.entity();
                    let discovered_count = result.discovered_tracks.len();
                    let new_count = result.new_tracks.len();
                    let updated_count = result.updated_tracks.len();
                    let error_count = result.errors.len();
                    let has_discoveries = discovered_count > 0;
                    let playlist_name = self.playlist_name.clone();

                    let mut dialog = div()
                        .id("scan_organization_backdrop")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.scan_organizer_backdrop)
                        .block_mouse_except_scroll()
                        .child(
                            div()
                                .id("scan_organization_dialog")
                                .w_4_5()
                                .max_w(px(760.0))
                                .max_h(px(720.0))
                                .flex()
                                .flex_col()
                                .gap_4()
                                .p_5()
                                .rounded_xl()
                                .border_1()
                                .border_color(theme.scan_organizer_border)
                                .bg(theme.scan_organizer_surface)
                                .text_color(theme.settings_text)
                                .child(
                                    div().flex().flex_col().gap_1().child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child("Scan complete"),
                                    ),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .gap_3()
                                        .child(scan_count_card(
                                            discovered_count,
                                            "Discovered",
                                            theme,
                                        ))
                                        .child(scan_count_card(new_count, "New", theme))
                                        .child(scan_count_card(updated_count, "Updated", theme)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .child("Files not added"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.settings_muted)
                                                .child(format!("{error_count}")),
                                        ),
                                )
                                .child(if error_count == 0 {
                                    div()
                                        .h(px(48.0))
                                        .flex()
                                        .items_center()
                                        .text_sm()
                                        .text_color(theme.settings_muted)
                                        .child("No files failed during this scan.")
                                        .into_any_element()
                                } else {
                                    div()
                                        .id("scan_organization_errors")
                                        .h(px(176.0))
                                        .w_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.organizer_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .children(result.errors.iter().enumerate().map(
                                            |(index, error)| {
                                                let file_name = error
                                                    .path
                                                    .as_deref()
                                                    .and_then(|path| path.file_name())
                                                    .map_or_else(
                                                        || "Scan".to_string(),
                                                        |name| name.to_string_lossy().into_owned(),
                                                    );
                                                div()
                                                    .id(format!("scan_error_{index}"))
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_4()
                                                    .px_3()
                                                    .py_2()
                                                    .rounded_md()
                                                    .hover(|this| {
                                                        this.bg(theme.settings_control_bg)
                                                    })
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex_1()
                                                            .text_sm()
                                                            .truncate()
                                                            .child(file_name),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex_1()
                                                            .flex()
                                                            .justify_end()
                                                            .text_right()
                                                            .text_xs()
                                                            .text_color(theme.settings_muted)
                                                            .truncate()
                                                            .child(error.message.clone()),
                                                    )
                                                    .into_any_element()
                                            },
                                        ))
                                        .into_any_element()
                                }),
                        );

                    if has_discoveries {
                        let input_manager = manager.clone();
                        dialog = dialog.child(
                            div()
                                .id("scan_playlist_name")
                                .w_full()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(theme.settings_border)
                                .bg(theme.app_bg)
                                .text_sm()
                                .cursor_text()
                                .tab_index(0)
                                .on_key_down(move |event, _, cx| {
                                    if event.is_held {
                                        return;
                                    }
                                    let key = event.keystroke.key.as_str();
                                    input_manager.update(cx, |this, cx| {
                                        match key {
                                            "backspace" | "delete" => {
                                                this.playlist_name.pop();
                                            }
                                            key if key.chars().count() == 1 => {
                                                this.playlist_name.push_str(key);
                                            }
                                            _ => {}
                                        }
                                        cx.notify();
                                    });
                                })
                                .child(if playlist_name.is_empty() {
                                    "Playlist name…".to_string()
                                } else {
                                    playlist_name.clone()
                                }),
                        );

                        let create_enabled = !playlist_name.trim().is_empty();
                        let create_manager = manager.clone();
                        let create_tracks = result.discovered_tracks.clone();
                        let create_name = playlist_name.trim().to_string();
                        let create_controller = controller.clone();
                        dialog = dialog.child(
                            div()
                                .id("scan_create_playlist")
                                .w_full()
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(theme.library_playlists_section_create_button_bg)
                                .text_color(theme.library_playlists_section_create_button_text)
                                .when(create_enabled, |this| {
                                    this.cursor_pointer().hover(|this| {
                                        this.bg(
                                            theme.library_playlists_section_create_button_bg_hover
                                        )
                                    })
                                })
                                .when(!create_enabled, |this| this.opacity(0.5))
                                .on_click(move |_, _, cx| {
                                    if create_enabled {
                                        create_controller.create_playlist(
                                            create_name.clone(),
                                            create_tracks.clone(),
                                            cx,
                                        );
                                        create_manager.update(cx, |this, cx| {
                                            this.finish_scan_organization(cx);
                                        });
                                    }
                                })
                                .child("Create playlist"),
                        );

                        if playlists.is_empty() {
                            dialog = dialog.child(
                                div().text_sm().text_color(theme.settings_muted).child(
                                    "There are no existing playlists to add these tracks to.",
                                ),
                            );
                        } else {
                            dialog = dialog.child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .child("Add to an existing playlist"),
                            );
                            for (playlist_id, name) in playlists {
                                let add_manager = manager.clone();
                                let add_controller = controller.clone();
                                let add_tracks = result.discovered_tracks.clone();
                                dialog = dialog.child(
                                    div()
                                        .id(format!("scan_add_to_playlist_{}", playlist_id.0))
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .hover(|this| this.bg(theme.app_bg))
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            add_controller.add_tracks_to_playlist(
                                                playlist_id,
                                                add_tracks.clone(),
                                                cx,
                                            );
                                            add_manager.update(cx, |this, cx| {
                                                this.finish_scan_organization(cx);
                                            });
                                        })
                                        .child(name),
                                );
                            }
                        }
                    } else {
                        dialog = dialog.child(
                            div()
                                .text_sm()
                                .text_color(theme.settings_muted)
                                .child("No tracks were discovered in this scan."),
                        );
                    }

                    let finish_manager = manager;
                    dialog = dialog.child(
                        div()
                            .id("scan_organization_finish")
                            .self_end()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .hover(|this| this.bg(theme.app_bg))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                finish_manager.update(cx, |this, cx| {
                                    this.finish_scan_organization(cx);
                                });
                            })
                            .child("Finish without organizing"),
                    );
                    elements.push(dialog.into_any_element());
                }

                elements
            })
    }
}

fn scan_count_card(count: usize, label: &'static str, theme: Theme) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .py_3()
        .rounded_lg()
        .bg(theme.settings_control_bg)
        .child(
            div()
                .text_2xl()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(count.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.settings_muted)
                .child(label),
        )
}

impl ToastManager {
    pub fn notify_theme_changed(&mut self, cx: &mut Context<Self>) {
        let scan_toasts: Vec<_> = self
            .toasts
            .read(cx)
            .iter()
            .filter_map(|toast| match &toast.kind {
                ToastKind::ScanProgress(toast) => Some(toast.clone()),
                ToastKind::Info(_) | ToastKind::Success(_) | ToastKind::Error(_) => None,
            })
            .collect();
        for toast in scan_toasts {
            toast.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    pub fn new(cx: &mut App) -> Self {
        let toasts: Entity<Vec<Toast>> = cx.new(|_| Vec::new());

        let toasts_clone = toasts.clone();

        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(128))
                    .await;

                toasts_clone.update(cx, |toasts, cx| {
                    let mut changed = false;
                    toasts.retain_mut(|t| {
                        let now = Instant::now();

                        if let Some(duration) = t.duration
                            && now.duration_since(t.created_at) >= duration
                            && t.phase != ToastPhase::Exiting
                        {
                            t.phase = ToastPhase::Exiting;
                            changed = true;
                        }

                        true
                    });
                    if changed {
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        ToastManager {
            toasts,
            next_id: 0,
            scan_organization: VecDeque::new(),
            playlist_name: String::new(),
            organizer_scroll: ScrollHandle::new(),
        }
    }

    pub fn spawn(&mut self, kind: ToastKind, duration: Option<Duration>, cx: &mut Context<Self>) {
        let id = self.next_id;
        self.next_id += 1;

        self.toasts.update(cx, |toasts, cx| {
            toasts.push(Toast {
                id,
                kind,
                created_at: Instant::now(),
                duration,
                phase: ToastPhase::Idle,
            });
            cx.notify();
        });
    }

    pub fn info(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.spawn(
            ToastKind::Info(msg.into()),
            Some(Duration::from_secs(4)),
            cx,
        );
    }

    pub fn success(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.spawn(
            ToastKind::Success(msg.into()),
            Some(Duration::from_secs(4)),
            cx,
        );
    }

    pub fn error(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.spawn(
            ToastKind::Error(msg.into()),
            Some(Duration::from_secs(6)),
            cx,
        );
    }

    pub fn scanning_status(&mut self, cx: &mut Context<Self>) {
        self.spawn(
            ToastKind::ScanProgress(cx.new(|_| ScanningStatusToast::new())),
            None,
            cx,
        );
    }

    pub fn present_scan_result(&mut self, result: ScanResult, cx: &mut Context<Self>) {
        if self.scan_organization.is_empty() {
            self.playlist_name = "New Playlist".to_string();
        }
        self.scan_organization.push_back(result);
        cx.notify();
    }

    fn finish_scan_organization(&mut self, cx: &mut Context<Self>) {
        self.scan_organization.pop_front();
        self.playlist_name = if self.scan_organization.is_empty() {
            String::new()
        } else {
            "New Playlist".to_string()
        };
        cx.notify();
    }
}
