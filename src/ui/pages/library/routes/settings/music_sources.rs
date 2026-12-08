use gpui::{
    AnyElement, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use wgpui_motion::prelude::MotionExt;

use crate::controller::{Controller, MusicSourceScanState};
use crate::ui::{
    animations::snappy_interaction_transition, components::toasts::ToastManagerHandle, theme::Theme,
};

use super::SettingsSection;

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let sources = settings.music_sources.clone();
    let rescan_all_disabled = sources.is_empty()
        || settings
            .music_source_scan_states
            .values()
            .any(|state| *state != MusicSourceScanState::Idle);
    let another_scan_active = settings
        .music_source_scan_states
        .values()
        .any(|state| matches!(state, MusicSourceScanState::Scanning { .. }));
    let any_scan_busy = settings.music_source_scan_states.values().any(|state| {
        matches!(
            state,
            MusicSourceScanState::Queued | MusicSourceScanState::Scanning { .. }
        )
    });
    let entity_for_add = entity.clone();
    let entity_for_rescan_all = entity.clone();
    let add_hover_bg = theme.music_sources_primary_hover;
    let add_hover_text = theme.music_sources_primary_hover_text;

    let mut content = div()
        .id("music_sources_settings")
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .font_family("Space Grotesk")
        .child(
            div().flex().items_center().justify_between().gap_2().child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("music_sources_add")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme.music_sources_primary_text)
                            .bg(theme.music_sources_primary)
                            .text_color(theme.music_sources_primary_text)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_pointer()
                            .on_click({
                                let entity = entity_for_add.clone();
                                move |_, _, cx| {
                                    let entity = entity.clone();
                                    let controller = cx.global::<Controller>().clone();
                                    cx.spawn(async move |cx| {
                                        if let Some(folder) =
                                            rfd::AsyncFileDialog::new().pick_folder().await
                                        {
                                            let path = folder.path().to_path_buf();
                                            let (result, sources, scan_states) = cx.update(|cx| {
                                                let result =
                                                    controller.register_music_source(&path, cx);
                                                let sources =
                                                    controller.registered_music_sources(cx);
                                                let scan_states = sources
                                                    .iter()
                                                    .map(|source| {
                                                        (
                                                            source.clone(),
                                                            controller.music_source_scan_state(
                                                                source, cx,
                                                            ),
                                                        )
                                                    })
                                                    .collect::<std::collections::HashMap<_, _>>();
                                                (result, sources, scan_states)
                                            });
                                            let _ = entity.update(cx, |settings, cx| {
                                                settings.source_error = result.err().map(|error| {
                                                    format!(
                                                        "Could not register {}: {error}",
                                                        path.display()
                                                    )
                                                });
                                                settings.music_sources = sources;
                                                settings.music_source_scan_states = scan_states;
                                                cx.notify();
                                            });
                                        }
                                    })
                                    .detach();
                                }
                            })
                            .child(
                                crate::ui::components::icons::icon(
                                    crate::ui::components::icons::Icons::FolderPlus,
                                )
                                .size_4(),
                            )
                            .child("Add folder")
                            .motion("music_sources_add")
                            .transition(snappy_interaction_transition())
                            .while_hovered(move |this| {
                                this.bg(add_hover_bg).text_color(add_hover_text).text_sm()
                            }),
                    )
                    .child(
                        div()
                            .id("music_sources_rescan_all")
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme.music_sources_border)
                            .bg(theme.music_sources_control)
                            .text_color(theme.music_sources_text)
                            .text_sm()
                            .when(!rescan_all_disabled, |this| {
                                this.cursor_pointer()
                                    .hover(|this| this.bg(theme.music_sources_control_hover))
                            })
                            .when(rescan_all_disabled, |this| this.opacity(0.5))
                            .on_click(move |_, _, cx| {
                                if rescan_all_disabled {
                                    return;
                                }
                                let result = cx
                                    .global::<Controller>()
                                    .clone()
                                    .rescan_all_music_sources(cx);
                                let sources = entity_for_rescan_all.read(cx).music_sources.clone();
                                let scan_states = sources
                                    .iter()
                                    .map(|source| {
                                        (
                                            source.clone(),
                                            cx.global::<Controller>()
                                                .music_source_scan_state(source, cx),
                                        )
                                    })
                                    .collect();
                                entity_for_rescan_all.update(cx, |settings, cx| {
                                    settings.source_error = result.err().map(|error| {
                                        format!("Could not rescan registered folders: {error}")
                                    });
                                    settings.music_source_scan_states = scan_states;
                                    cx.notify();
                                });
                            })
                            .child("Rescan all"),
                    ),
            ),
        );

    if let Some(error) = &settings.source_error {
        content = content.child(
            div()
                .id("music_sources_error")
                .w_full()
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.music_sources_unavailable)
                .bg(theme.music_sources_warning_surface)
                .text_sm()
                .text_color(theme.music_sources_warning_text)
                .child(error.clone()),
        );
    }

    if let Some(error) = &settings.source_recovery_error {
        content = content.child(
            div()
                .id("music_sources_recovery_error")
                .w_full()
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.music_sources_unavailable)
                .bg(theme.music_sources_warning_surface)
                .text_sm()
                .text_color(theme.music_sources_warning_text)
                .child(format!(
                    "Source actions are paused while removal recovery is pending: {error}"
                )),
        );
    }

    if sources.is_empty() {
        content = content.child(
            div()
                .id("music_sources_empty")
                .w_full()
                .px_5()
                .py_5()
                .rounded_xl()
                .border_1()
                .border_color(theme.music_sources_border)
                .bg(theme.music_sources_card)
                .text_sm()
                .text_color(theme.music_sources_muted)
                .child("No music folders yet. Add one to start building your library."),
        );
    } else {
        for source in sources {
            let scan_state = settings
                .music_source_scan_states
                .get(&source)
                .copied()
                .unwrap_or(MusicSourceScanState::Idle);
            let available = source.is_dir();
            let source_busy = scan_state != MusicSourceScanState::Idle;
            let removal_disabled =
                any_scan_busy || scan_state == MusicSourceScanState::RemovalPending;
            let rescan_disabled = source_busy;
            let source_label = source.display().to_string();
            let entity_for_rescan = entity.clone();
            let entity_for_remove = entity.clone();
            let source_for_rescan = source.clone();
            let source_for_remove = source.clone();
            let mut row = div()
                .id(format!("music_source_{}", source_label))
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(theme.music_sources_border)
                .bg(theme.music_sources_card)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_base()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.music_sources_text)
                                .child(source_label.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .px_2()
                                .py_1()
                                .rounded_full()
                                .bg(theme.music_sources_control)
                                .text_color(if available {
                                    theme.music_sources_available
                                } else {
                                    theme.music_sources_unavailable
                                })
                                .child(if available {
                                    "Available"
                                } else {
                                    "Folder unavailable"
                                }),
                        ),
                );

            let scan_message = match scan_state {
                MusicSourceScanState::Idle => None,
                MusicSourceScanState::Queued => Some(if another_scan_active {
                    "Queued · scans run one at a time".to_string()
                } else {
                    "Queued · waiting for the scanner".to_string()
                }),
                MusicSourceScanState::RemovalPending => {
                    Some(if settings.source_recovery_error.is_some() {
                        "Removal recovery is pending".to_string()
                    } else {
                        "Removal is being finalized".to_string()
                    })
                }
                MusicSourceScanState::Scanning {
                    discovering,
                    discovered,
                    processed,
                    total,
                } => Some(if discovering {
                    format!("Scanning… {discovered} files found")
                } else {
                    format!("Processing {processed} of {total} tracks")
                }),
            };
            if let Some(message) = scan_message {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(theme.music_sources_muted)
                        .child(message),
                );
            } else if !available {
                row = row.child(div().text_xs().text_color(theme.music_sources_muted).child(
                    "This folder remains registered. Restore it or rescan to see scan errors.",
                ));
            }
            if any_scan_busy && scan_state == MusicSourceScanState::Idle {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(theme.music_sources_muted)
                        .child("Source removal is unavailable until queued scans finish."),
                );
            }

            row = row.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .id(format!("music_source_rescan_{}", source.display()))
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme.music_sources_border)
                            .bg(theme.music_sources_control)
                            .text_color(theme.music_sources_text)
                            .text_xs()
                            .when(!rescan_disabled, |this| {
                                this.cursor_pointer()
                                    .hover(|this| this.bg(theme.music_sources_control_hover))
                            })
                            .when(rescan_disabled, |this| this.opacity(0.5))
                            .on_click(move |_, _, cx| {
                                if rescan_disabled {
                                    return;
                                }
                                let result = cx
                                    .global::<Controller>()
                                    .clone()
                                    .rescan_music_source(&source_for_rescan, cx);
                                let scan_state = cx
                                    .global::<Controller>()
                                    .music_source_scan_state(&source_for_rescan, cx);
                                entity_for_rescan.update(cx, |settings, cx| {
                                    settings.source_error = result.err().map(|error| {
                                        format!(
                                            "Could not rescan {}: {error}",
                                            source_for_rescan.display()
                                        )
                                    });
                                    settings
                                        .music_source_scan_states
                                        .insert(source_for_rescan.clone(), scan_state);
                                    cx.notify();
                                });
                            })
                            .child("Rescan"),
                    )
                    .child(
                        div()
                            .id(format!("music_source_remove_{}", source.display()))
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme.music_sources_border)
                            .bg(theme.music_sources_control)
                            .text_color(theme.music_sources_text)
                            .text_xs()
                            .when(!removal_disabled, |this| {
                                this.cursor_pointer()
                                    .hover(|this| this.bg(theme.music_sources_control_hover))
                            })
                            .when(removal_disabled, |this| this.opacity(0.5))
                            .on_click(move |_, _, cx| {
                                if removal_disabled {
                                    return;
                                }
                                let result = cx
                                    .global::<Controller>()
                                    .clone()
                                    .preview_music_source_removal(&source_for_remove, cx);
                                entity_for_remove.update(cx, |settings, cx| {
                                    match result {
                                        Ok(preview) => {
                                            settings.source_error = None;
                                            let toast_manager =
                                                cx.global::<ToastManagerHandle>().0.clone();
                                            toast_manager.update(cx, |manager, cx| {
                                                manager.present_source_removal(preview, cx);
                                            });
                                        }
                                        Err(error) => {
                                            settings.source_error = Some(format!(
                                                "Could not preview removal of {}: {error}",
                                                source_for_remove.display()
                                            ));
                                        }
                                    }
                                    cx.notify();
                                });
                            })
                            .child("Remove…"),
                    ),
            );
            content = content.child(row);
        }
    }

    vec![content.into_any_element()]
}
