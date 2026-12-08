pub mod scanning_status;

use crate::controller::Controller;
use crate::controller::events::ScanResult;
use crate::controller::state::MusicSourceRemovalPreview;
use crate::ui::{
    animations::snappy_interaction_transition,
    components::{
        icons::{Icons, icon},
        image_cache::ImageCache,
        scrollbar::{RightPad, floating_scrollbar},
        toasts::scanning_status::ScanningStatusToast,
    },
    theme::Theme,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Entity, Global, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, px, relative,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wgpui_motion::prelude::{DurationExt, MotionExt};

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToastPhase {
    Idle,
    Exiting,
}

fn expire_toasts(toasts: &mut [Toast], now: Instant) -> bool {
    let mut changed = false;
    for toast in toasts {
        if let Some(duration) = toast.duration
            && now.duration_since(toast.created_at) >= duration
            && toast.phase != ToastPhase::Exiting
        {
            toast.phase = ToastPhase::Exiting;
            changed = true;
        }
    }
    changed
}

fn advance_scan_organization_queue(queue: &mut VecDeque<ScanResult>, exiting: &mut bool) -> bool {
    if !*exiting {
        return false;
    }

    queue.pop_front();
    *exiting = false;
    true
}

#[derive(Clone)]
pub struct ToastManager {
    pub toasts: Entity<Vec<Toast>>,
    next_id: u64,
    scan_organization: VecDeque<ScanResult>,
    scan_organization_exiting: bool,
    organizer_scroll: ScrollHandle,
    playlist_scroll: ScrollHandle,
    source_removal: Option<SourceRemovalDialog>,
    expiry_task_running: bool,
}

#[derive(Clone)]
struct SourceRemovalDialog {
    preview: MusicSourceRemovalPreview,
    error: Option<String>,
    exiting: bool,
}

#[derive(Clone)]
pub struct ToastManagerHandle(pub Entity<ToastManager>);

impl Global for ToastManagerHandle {}

#[cfg(test)]
mod tests {
    use super::{Toast, ToastKind, ToastPhase, advance_scan_organization_queue, expire_toasts};
    use crate::controller::events::{ScanId, ScanResult};
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};

    #[test]
    fn expiry_only_marks_elapsed_timed_toasts_for_exit() {
        let now = Instant::now();
        let mut toasts = vec![
            Toast {
                id: 1,
                kind: ToastKind::Info("expired".to_string()),
                created_at: now - Duration::from_secs(5),
                duration: Some(Duration::from_secs(4)),
                phase: ToastPhase::Idle,
            },
            Toast {
                id: 2,
                kind: ToastKind::Success("fresh".to_string()),
                created_at: now,
                duration: Some(Duration::from_secs(4)),
                phase: ToastPhase::Idle,
            },
            Toast {
                id: 3,
                kind: ToastKind::Error("persistent".to_string()),
                created_at: now - Duration::from_secs(30),
                duration: None,
                phase: ToastPhase::Idle,
            },
        ];

        assert!(expire_toasts(&mut toasts, now));
        assert_eq!(toasts[0].phase, ToastPhase::Exiting);
        assert_eq!(toasts[1].phase, ToastPhase::Idle);
        assert_eq!(toasts[2].phase, ToastPhase::Idle);
        assert!(!expire_toasts(&mut toasts, now));
    }

    #[test]
    fn completing_popup_exit_releases_the_next_queued_scan_result() {
        let first = ScanResult {
            scan_id: ScanId(uuid::Uuid::from_u128(1)),
            ..ScanResult::default()
        };
        let second = ScanResult {
            scan_id: ScanId(uuid::Uuid::from_u128(2)),
            ..ScanResult::default()
        };
        let mut queue = VecDeque::from([first, second]);
        let mut exiting = true;

        assert!(advance_scan_organization_queue(&mut queue, &mut exiting));
        assert_eq!(
            queue.front().map(|result| result.scan_id),
            Some(ScanId(uuid::Uuid::from_u128(2)))
        );
        assert!(!exiting);
        assert!(!advance_scan_organization_queue(&mut queue, &mut exiting));
    }

    #[test]
    fn completing_last_popup_exit_leaves_the_queue_idle() {
        let mut queue = VecDeque::from([ScanResult {
            scan_id: ScanId(uuid::Uuid::from_u128(1)),
            ..ScanResult::default()
        }]);
        let mut exiting = true;

        assert!(advance_scan_organization_queue(&mut queue, &mut exiting));
        assert!(queue.is_empty());
        assert!(!exiting);
        assert!(!advance_scan_organization_queue(&mut queue, &mut exiting));
    }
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
            .gap_2()
            .pt_16()
            .pr_6()
            .items_end()
            .justify_start()
            .children({
                let toasts_vec = self.toasts.read(cx).clone();
                let mut elements = Vec::new();

                for toast in &toasts_vec {
                    let id = toast.id;
                    let phase = toast.phase;
                    let base = match &toast.kind {
                        ToastKind::ScanProgress(el) => div()
                            .id(format!("toast_scan_{id}"))
                            .relative()
                            .child(el.clone()),

                        ToastKind::Info(msg) | ToastKind::Success(msg) | ToastKind::Error(msg) => {
                            let (accent, toast_icon) = match &toast.kind {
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
                                .gap_3()
                                .w(px(360.0))
                                .max_w(px(420.0))
                                .min_h(px(64.0))
                                .px_4()
                                .py_3()
                                .bg(theme.toast_bg)
                                .border_1()
                                .border_color(accent)
                                .rounded_xl()
                                .font_family("Space Grotesk")
                                .child(
                                    div()
                                        .size_7()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_lg()
                                        .child(toast_icon.size_6().text_color(accent)),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .text_color(theme.toast_text)
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_sm()
                                        .child(msg.clone()),
                                )
                                .child(
                                    div()
                                        .id(format!("toast_dismiss_{id}"))
                                        .size_7()
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_md()
                                        .text_color(theme.toast_text)
                                        .cursor_pointer()
                                        .child(icon(Icons::WinClose).size_3())
                                        .on_click({
                                            let toasts = self.toasts.clone();
                                            move |_, _, cx| {
                                                toasts.update(cx, |list, cx| {
                                                    if let Some(toast) =
                                                        list.iter_mut().find(|toast| toast.id == id)
                                                    {
                                                        toast.phase = ToastPhase::Exiting;
                                                        cx.notify();
                                                    }
                                                });
                                            }
                                        })
                                        .motion(("toast_dismiss", id))
                                        .transition(snappy_interaction_transition())
                                        .while_hovered(move |this| {
                                            this.bg(theme.toast_dismiss_hover)
                                        }),
                                )
                        }
                    };

                    let toasts = self.toasts.clone();
                    elements.push(
                        base.relative()
                            .left(px(0.0))
                            .opacity(1.0)
                            .motion(("toast", id))
                            .transition(snappy_interaction_transition())
                            .enter(|style| style.left(px(24.0)).opacity(0.0))
                            .exit_when(phase == ToastPhase::Exiting, |style| {
                                style.left(px(16.0)).opacity(0.0)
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
                        .map(|playlist| {
                            (
                                playlist.id,
                                playlist.name.to_string(),
                                playlist.tracks.len(),
                                playlist.image_id,
                            )
                        })
                        .collect::<Vec<_>>();
                    playlists.sort_by(|left, right| {
                        left.1
                            .to_lowercase()
                            .cmp(&right.1.to_lowercase())
                            .then_with(|| left.0.0.cmp(&right.0.0))
                    });
                    let playlist_ids = playlists.iter().map(|playlist| playlist.0).collect::<Vec<_>>();
                    controller.request_playlist_thumbnails(&playlist_ids, cx);
                    let playlists = playlists
                        .into_iter()
                        .map(|(id, name, track_count, image_id)| {
                            let thumbnail = image_id
                                .and_then(|image_id| cx.global_mut::<ImageCache>().get_playlist(&image_id));
                            (id, name, track_count, thumbnail)
                        })
                        .collect::<Vec<_>>();
                    let manager = cx.entity();
                    let discovered_count = result.discovered_tracks.len();
                    let files_found = result.files_found;
                    let files_processed = result.files_processed;
                    let files_sharing_track_ids = result.files_sharing_track_ids;
                    let new_count = result.new_tracks.len();
                    let updated_count = result.updated_tracks.len();
                    let error_count = result.errors.len();
                    let has_discoveries = discovered_count > 0;
                    let exiting = self.scan_organization_exiting;
                    let scan_id = result.scan_id;
                    let playlist_name = result
                        .source_path
                        .as_deref()
                        .and_then(|path| path.file_name())
                        .map(|name| name.to_string_lossy().trim().to_string())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| "New Playlist".to_string());

                    let mut dialog = div()
                        .id("scan_organization_dialog")
                        .w(relative(0.82))
                        .max_w(px(720.0))
                        .max_h(relative(0.9))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .rounded_xl()
                        .border_1()
                        .border_color(theme.scan_organizer_border)
                        .bg(theme.scan_organizer_surface)
                        .text_color(theme.scan_organizer_text)
                        .font_family("Space Grotesk")
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .motion(format!("scan_organizer_dialog_{}", result.scan_id.0))
                        .enter(|style| style.opacity(0.0).mt(px(12.0)).blur(6.0))
                        .base(|style| style.opacity(1.0).mt(px(0.0)).blur(0.0))
                        .transition(snappy_interaction_transition())
                        .exit_when(exiting, |style| {
                            style.opacity(0.0).mt(px(8.0)).blur(4.0)
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_shrink_0()
                                .gap_1()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.scan_organizer_heading)
                                        .child("Scan complete"),
                                )
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_shrink_0()
                                .gap_2()
                                .child(scan_count_card(
                                    discovered_count,
                                    "Unique tracks",
                                    theme.scan_organizer_discovered_value,
                                    format!("scan_count_{}_discovered", scan_id.0),
                                    theme,
                                ))
                                .child(scan_count_card(
                                    new_count,
                                    "New",
                                    theme.scan_organizer_new_value,
                                    format!("scan_count_{}_new", scan_id.0),
                                    theme,
                                ))
                                .child(scan_count_card(
                                    updated_count,
                                    "Updated",
                                    theme.scan_organizer_updated_value,
                                    format!("scan_count_{}_updated", scan_id.0),
                                    theme,
                                )),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(theme.scan_organizer_muted)
                                .child(format!(
                                    "{files_found} supported files found · {files_processed} processed · {discovered_count} unique tracks · {files_sharing_track_ids} files share a Track ID"
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_3()
                                .rounded_lg()
                                .border_1()
                                .border_color(theme.scan_organizer_error_border)
                                .bg(theme.scan_organizer_error_surface)
                                .when(error_count > 0, |this| {
                                    this.flex_1().min_h_0()
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.scan_organizer_heading)
                                                .child("Files not added or scanned"),
                                        )
                                        .child(organizer_count_badge(error_count, theme)),
                                )
                                .child(if error_count == 0 {
                            div()
                                .h(px(32.0))
                                .flex()
                                .items_center()
                                .text_sm()
                                .text_color(theme.scan_organizer_success)
                                .child("All files were added successfully.")
                                .into_any_element()
                        } else {
                            div()
                                        .relative()
                                        .flex_1()
                                        .min_h_0()
                                        .child(
                                            div()
                                                .id("scan_organization_errors")
                                                .w_full()
                                                .h_full()
                                                .min_h_0()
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
                                                                |name| {
                                                                    name.to_string_lossy().into_owned()
                                                                },
                                                            );
                                                        div()
                                                            .id(format!("scan_error_{index}"))
                                                            .w_full()
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_4()
                                                            .py_1()
                                                            .child(
                                                                div()
                                                                    .min_w_0()
                                                                    .flex_1()
                                                                    .text_sm()
                                                                    .text_color(theme.scan_organizer_text)
                                                                    .truncate()
                                                                    .child(file_name),
                                                            )
                                                            .child(
                                                                div()
                                                                    .min_w_0()
                                                                    .flex_1()
                                                                    .flex()
                                                                    .text_xs()
                                                                    .text_color(theme.scan_organizer_muted)
                                                                    .truncate()
                                                                    .child(error.message.clone()),
                                                            )
                                                            .motion(format!(
                                                                "scan_error_{}_{}",
                                                                scan_id.0, index
                                                            ))
                                                            .transition(snappy_interaction_transition())
                                                            .enter(|style| {
                                                                style.opacity(0.0).mt(px(4.0))
                                                            })
                                                            .base(|style| {
                                                                style.opacity(1.0).mt(px(0.0))
                                                            })
                                                            .into_any_element()
                                                    },
                                                )),
                                        )
                                        .child(floating_scrollbar(
                                            format!("scan_organization_errors_scrollbar_{}", scan_id.0),
                                            self.organizer_scroll.clone(),
                                            RightPad::Pad,
                                        ))
                                        .into_any_element()
                                }),
                        );

                    if has_discoveries {
                        dialog = dialog.child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_shrink_0()
                                .gap_2()
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.scan_organizer_heading)
                                                .child("Add to a playlist"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.scan_organizer_muted)
                                                .child("Choose an existing playlist for these tracks."),
                                        ),
                                )
                                .child(if playlists.is_empty() {
                                    div()
                                        .h(px(52.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .items_center()
                                        .px_3()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(theme.scan_organizer_playlist_border)
                                        .bg(theme.scan_organizer_playlist_surface)
                                        .text_sm()
                                        .text_color(theme.scan_organizer_muted)
                                        .child("No existing playlists yet.")
                                        .into_any_element()
                                } else {
                                    div()
                                        .id("scan_existing_playlists")
                                        .max_h(px(132.0))
                                        .w_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.playlist_scroll)
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .children(playlists.into_iter().map(
                                            |(playlist_id, name, track_count, thumbnail)| {
                                                let add_manager = manager.clone();
                                                let add_controller = controller.clone();
                                                let add_tracks = result.discovered_tracks.clone();
                                                div()
                                                    .id(format!(
                                                        "scan_add_to_playlist_{}",
                                                        playlist_id.0
                                                    ))
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .gap_3()
                                                    .px_2()
                                                    .py_2()
                                                    .rounded_md()
                                                    .border_1()
                                                    .border_color(theme.scan_organizer_playlist_border)
                                                    .bg(theme.scan_organizer_playlist_surface)
                                                    .cursor_pointer()
                                                    .on_click(move |_, _, cx| {
                                                        let should_add = add_manager
                                                            .update(cx, |this, cx| {
                                                                this.finish_scan_organization(cx)
                                                            });
                                                        if should_add {
                                                            add_controller.add_tracks_to_playlist(
                                                                playlist_id,
                                                                add_tracks.clone(),
                                                                cx,
                                                            );
                                                        }
                                                    })
                                                    .motion(format!(
                                                        "scan_organizer_playlist_{}_{}",
                                                        scan_id.0, playlist_id.0
                                                    ))
                                                    .transition(snappy_interaction_transition())
                                                    .enter(|style| {
                                                        style.opacity(0.0).mt(px(6.0))
                                                    })
                                                    .base(|style| {
                                                        style.opacity(1.0).mt(px(0.0))
                                                    })
                                                    .while_hovered(move |style| {
                                                        style
                                                            .bg(theme.scan_organizer_playlist_hover)
                                                            .border_color(theme.scan_organizer_playlist_border)
                                                    })
                                                    .child(
                                                        div()
                                                            .size(px(40.0))
                                                            .flex_shrink_0()
                                                            .rounded_sm()
                                                            .overflow_hidden()
                                                            .border_1()
                                                            .border_color(
                                                                theme.scan_organizer_playlist_border,
                                                            )
                                                            .child(match thumbnail {
                                                                Some(image) => img(
                                                                    ImageSource::Render(image),
                                                                )
                                                                .size_full()
                                                                .object_fit(ObjectFit::Cover),
                                                                None => img("icons/placeholder.svg")
                                                                    .size_full()
                                                                    .object_fit(ObjectFit::Cover)
                                                                    .bg(theme.scan_organizer_playlist_placeholder_surface)
                                                                    .text_color(theme.scan_organizer_playlist_placeholder_icon),
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .gap_1()
                                                            .child(
                                                                div()
                                                                    .text_sm()
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(theme.scan_organizer_text)
                                                                    .truncate()
                                                                    .child(name),
                                                            )
                                                            .child(
                                                                div().flex().items_center().gap_1().child(
                                                                    div()
                                                                        .text_xs()
                                                                        .font_family("JetBrains Mono")
                                                                        .text_color(theme.scan_organizer_muted)
                                                                        .child(track_count.to_string()),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .text_color(theme.scan_organizer_muted)
                                                                        .child(if track_count == 1 { "track" } else { "tracks" }),
                                                                ),
                                                            ),
                                                    )
                                                    .into_any_element()
                                            },
                                        ))
                                        .into_any_element()
                                }),
                        );
                    } else {
                        dialog = dialog.child(
                            div()
                                .h(px(52.0))
                                .flex()
                                .items_center()
                                .px_3()
                                .rounded_md()
                                .border_1()
                                .border_color(theme.scan_organizer_playlist_border)
                                .bg(theme.scan_organizer_playlist_surface)
                                .text_sm()
                                .text_color(theme.scan_organizer_muted)
                                .child("No tracks were found to organize.")
                        );
                    }

                    let finish_manager = manager.clone();
                    let mut actions = div()
                        .w_full()
                        .flex()
                        .flex_shrink_0()
                        .justify_between()
                        .gap_3()
                        .pt_1()
                        .child(
                            div()
                                .id("scan_organization_finish")
                                .px_4()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(theme.scan_organizer_secondary_action_border)
                                .bg(theme.scan_organizer_secondary_action_bg)
                                .text_color(theme.scan_organizer_secondary_action_text)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    finish_manager.update(cx, |this, cx| {
                                        this.finish_scan_organization(cx);
                                    });
                                })
                                .motion(format!("scan_organizer_skip_{}", scan_id.0))
                                .transition(snappy_interaction_transition())
                                .enter(|style| {
                                    style.opacity(0.0).mt(px(6.0))
                                })
                                .base(|style| {
                                    style.opacity(1.0).mt(px(0.0))
                                })
                                .while_hovered(move |style| {
                                    style
                                        .bg(theme.scan_organizer_secondary_action_hover)
                                        .text_color(theme.scan_organizer_secondary_action_hover_text)
                                })
                                .child("Skip"),
                        );

                    let create_manager = manager.clone();
                    let create_tracks = result.discovered_tracks.clone();
                    let create_name = playlist_name;
                    let create_controller = controller;
                    let create_button = div()
                        .id("scan_create_playlist")
                        .px_4()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.scan_organizer_primary_action_border)
                        .bg(theme.scan_organizer_primary_action_bg)
                        .text_color(theme.scan_organizer_primary_action_text)
                        .when(has_discoveries, |this| {
                            this.cursor_pointer().on_click(move |_, _, cx| {
                                let should_create = create_manager.update(cx, |this, cx| {
                                    this.finish_scan_organization(cx)
                                });
                                if should_create {
                                    create_controller.create_playlist(
                                        create_name.clone(),
                                        create_tracks.clone(),
                                        cx,
                                    );
                                }
                            })
                        })
                        .when(!has_discoveries, |this| this.opacity(0.5))
                        .child("Create new playlist")
                        .motion(format!("scan_organizer_create_{}", scan_id.0))
                        .transition(snappy_interaction_transition())
                        .enter(|style| style.opacity(0.0).mt(px(6.0)))
                        .base(|style| style.opacity(1.0).mt(px(0.0)))
                        .while_hovered(move |style| {
                            style
                                .bg(theme.scan_organizer_primary_action_hover)
                                .text_color(theme.scan_organizer_primary_action_hover_text)
                        });
                    actions = actions.child(create_button);
                    dialog = dialog.child(actions);

                    let exit_manager = manager.clone();
                    elements.push(
                        div()
                            .id(format!("scan_organization_backdrop_{}", scan_id.0))
                            .absolute()
                            .size_full()
                            .top_0()
                            .left_0()
                            .p_6()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme.scan_organizer_backdrop)
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(dialog)
                            .motion(format!("scan_organizer_backdrop_{}", result.scan_id.0))
                            .enter(|style| style.opacity(0.0))
                            .base(|style| style.opacity(1.0))
                            .duration(220.ms())
                            .curve(wgpui_motion::prelude::ease_out())
                            .exit_when(exiting, |style| style.opacity(0.0))
                            .on_exit_complete(move |_, _, cx| {
                                exit_manager.update(cx, |this, cx| {
                                    this.complete_scan_organization_exit(cx);
                                });
                            })
                            .into_any_element(),
                    );
                }

                if let Some(removal) = self.source_removal.clone() {
                    elements.push(
                        render_source_removal_dialog(removal, cx.entity(), theme).into_any_element(),
                    );
                }

                elements
            })
    }
}

fn scan_count_card(
    count: usize,
    label: &'static str,
    value_color: gpui::Rgba,
    motion_id: String,
    theme: Theme,
) -> impl IntoElement {
    div()
        .id(motion_id.clone())
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .py_2()
        .rounded_md()
        .bg(theme.scan_organizer_metric_surface)
        .motion(motion_id)
        .transition(snappy_interaction_transition())
        .enter(|style| style.opacity(0.0).mt(px(6.0)))
        .base(|style| style.opacity(1.0).mt(px(0.0)))
        .child(
            div()
                .text_xl()
                .font_weight(gpui::FontWeight::MEDIUM)
                .font_family("JetBrains Mono")
                .text_color(value_color)
                .child(count.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.scan_organizer_metric_label)
                .child(label),
        )
}

fn organizer_count_badge(count: usize, theme: Theme) -> impl IntoElement {
    div()
        .px_2()
        .py_1()
        .rounded_full()
        .bg(theme.scan_organizer_metric_surface)
        .text_xs()
        .font_family("JetBrains Mono")
        .text_color(theme.scan_organizer_metric_label)
        .child(count.to_string())
}

fn render_source_removal_dialog(
    dialog: SourceRemovalDialog,
    manager: Entity<ToastManager>,
    theme: Theme,
) -> impl IntoElement {
    let source = dialog.preview.source.clone();
    let preview = dialog.preview.clone();
    let manager_for_backdrop = manager.clone();
    let manager_for_exit = manager.clone();
    let manager_for_cancel = manager.clone();
    let manager_for_confirm = manager;
    let exiting = dialog.exiting;
    let source_label = source.display().to_string();
    let source_for_exit = source.clone();
    let source_for_confirm = source;

    div()
        .id("music_source_removal_overlay")
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .p_4()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.music_sources_backdrop)
        .on_click(move |_, _, cx| {
            manager_for_backdrop.update(cx, |manager, cx| manager.close_source_removal(cx));
        })
        .motion("music_source_removal_overlay")
        .transition(snappy_interaction_transition())
        .enter(|style| style.opacity(0.0))
        .base(|style| style.opacity(1.0))
        .exit_when(exiting, |style| style.opacity(0.0))
        .on_exit_complete(move |_, _, cx| {
            manager_for_exit.update(cx, |manager, cx| {
                manager.complete_source_removal_exit(&source_for_exit, cx);
            });
        })
        .child(
            div()
                .id("music_source_removal_dialog")
                .w_full()
                .min_w_0()
                .max_w(px(520.0))
                .flex()
                .flex_col()
                .gap_4()
                .p_5()
                .rounded_xl()
                .border_1()
                .border_color(theme.music_sources_dialog_border)
                .bg(theme.music_sources_dialog)
                .text_color(theme.music_sources_text)
                .font_family("Space Grotesk")
                .on_click(|_, _, cx| cx.stop_propagation())
                .motion("music_source_removal_dialog")
                .transition(snappy_interaction_transition())
                .enter(|style| style.opacity(0.0).mt(px(10.0)).blur(4.0))
                .base(|style| style.opacity(1.0).mt(px(0.0)).blur(0.0))
                .exit_when(exiting, |style| {
                    style.opacity(0.0).mt(px(8.0)).blur(3.0)
                })
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("Remove music source?"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.music_sources_muted)
                                .child(source_label),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .p_3()
                        .rounded_lg()
                        .bg(theme.music_sources_warning_surface)
                        .text_sm()
                        .text_color(theme.music_sources_warning_text)
                        .child(
                            div().w_full().min_w_0().child(
                                "Removing this source also removes its exclusively owned music from the library. Tracks covered by other registered folders are kept.",
                            ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .gap_2()
                        .child(removal_metric(
                            preview.file_sources_to_remove,
                            "File sources removed",
                            theme,
                        ))
                        .child(removal_metric(
                            preview.tracks_to_delete,
                            "Tracks deleted",
                            theme,
                        ))
                        .child(removal_metric(
                            preview.tracks_to_preserve,
                            "Tracks retained",
                            theme,
                        )),
                )
                .when_some(dialog.error, |this, error| {
                    this.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .bg(theme.music_sources_warning_surface)
                            .text_sm()
                            .text_color(theme.music_sources_warning_text)
                            .child(error),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap_2()
                        .pt_1()
                        .child(
                            div()
                                .id("music_source_remove_cancel")
                                .px_4()
                                .py_2()
                                .rounded_lg()
                                .border_1()
                                .border_color(theme.music_sources_border)
                                .bg(theme.music_sources_control)
                                .text_sm()
                                .cursor_pointer()
                                .child("Cancel")
                                .on_click(move |_, _, cx| {
                                    manager_for_cancel.update(cx, |manager, cx| {
                                        manager.close_source_removal(cx);
                                    });
                                })
                                .motion("source_removal_cancel")
                                .transition(snappy_interaction_transition())
                                .while_hovered(move |this| {
                                    this.bg(theme.music_sources_control_hover)
                                }),
                        )
                        .child(
                            div()
                                .id("music_source_remove_confirm")
                                .px_4()
                                .py_2()
                                .rounded_lg()
                                .border_1()
                                .border_color(theme.music_sources_unavailable)
                                .bg(theme.music_sources_warning_surface)
                                .text_color(theme.music_sources_warning_text)
                                .text_sm()
                                .font_family("Space Grotesk")
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .cursor_pointer()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_family("Space Grotesk")
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child("Remove source"),
                                )
                                .on_click(move |_, _, cx| {
                                    let controller = cx.global::<Controller>().clone();
                                    match controller.remove_music_source(&preview, cx) {
                                        Ok(_) => {
                                            manager_for_confirm.update(cx, |manager, cx| {
                                                manager.close_source_removal(cx);
                                            });
                                        }
                                        Err(error) => {
                                            let refreshed = controller
                                                .preview_music_source_removal(&source_for_confirm, cx);
                                            manager_for_confirm.update(cx, |manager, cx| {
                                                if let Some(dialog) = &mut manager.source_removal {
                                                    dialog.error = Some(format!(
                                                        "Could not remove {}: {error}. Review the updated preview before retrying.",
                                                        source_for_confirm.display()
                                                    ));
                                                    if let Ok(preview) = refreshed {
                                                        dialog.preview = preview;
                                                    }
                                                }
                                                cx.notify();
                                            });
                                        }
                                    }
                                })
                                .motion("source_removal_confirm")
                                .transition(snappy_interaction_transition())
                                .while_hovered(move |this| {
                                    this.bg(theme.music_sources_unavailable)
                                        .text_color(theme.music_sources_dialog)
                                        .text_sm()
                                        .font_family("Space Grotesk")
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                }),
                        ),
                ),
        )
}

fn removal_metric(value: usize, label: &'static str, theme: Theme) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .bg(theme.music_sources_metric_surface)
        .child(
            div()
                .text_lg()
                .font_family("JetBrains Mono")
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.music_sources_text)
                .child(value.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.music_sources_muted)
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

        ToastManager {
            toasts,
            next_id: 0,
            scan_organization: VecDeque::new(),
            scan_organization_exiting: false,
            organizer_scroll: ScrollHandle::new(),
            playlist_scroll: ScrollHandle::new(),
            source_removal: None,
            expiry_task_running: false,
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

        if duration.is_some() && !self.expiry_task_running {
            self.expiry_task_running = true;
            let toasts = self.toasts.clone();
            let manager = cx.entity();
            cx.spawn(async move |_, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;

                    let has_active_timed_toasts = toasts.update(cx, |toasts, cx| {
                        let now = Instant::now();
                        if expire_toasts(toasts, now) {
                            cx.notify();
                        }
                        toasts.iter().any(|toast| {
                            toast.duration.is_some() && toast.phase == ToastPhase::Idle
                        })
                    });

                    if !has_active_timed_toasts {
                        manager.update(cx, |manager, _| {
                            manager.expiry_task_running = false;
                        });
                        break;
                    }
                }
            })
            .detach();
        }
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
        self.scan_organization.push_back(result);
        cx.notify();
    }

    pub fn present_source_removal(
        &mut self,
        preview: MusicSourceRemovalPreview,
        cx: &mut Context<Self>,
    ) {
        self.source_removal = Some(SourceRemovalDialog {
            preview,
            error: None,
            exiting: false,
        });
        cx.notify();
    }

    fn close_source_removal(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.source_removal {
            dialog.exiting = true;
            cx.notify();
        }
    }

    fn complete_source_removal_exit(&mut self, source: &std::path::Path, cx: &mut Context<Self>) {
        if self
            .source_removal
            .as_ref()
            .is_some_and(|dialog| dialog.exiting && dialog.preview.source == source)
        {
            self.source_removal = None;
            cx.notify();
        }
    }

    fn finish_scan_organization(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.scan_organization_exiting && !self.scan_organization.is_empty() {
            self.scan_organization_exiting = true;
            cx.notify();
            return true;
        }
        false
    }

    fn complete_scan_organization_exit(&mut self, cx: &mut Context<Self>) {
        if advance_scan_organization_queue(
            &mut self.scan_organization,
            &mut self.scan_organization_exiting,
        ) {
            cx.notify();
        }
    }
}
