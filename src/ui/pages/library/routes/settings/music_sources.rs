use gpui::{
    AnyElement, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::controller::{Controller, MusicSourceScanState};
use crate::ui::{animations::snappy_interaction_transition, theme::Theme};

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

    let mut content = div()
        .id("music_sources_settings")
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .font_family("Space Grotesk")
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.music_sources_text)
                                .child(format!("{} registered folders", sources.len())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.music_sources_muted)
                                .child("Rescans update the library without changing playlists."),
                        ),
                )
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
                        .border_color(theme.music_sources_border)
                        .bg(theme.music_sources_primary)
                        .text_color(theme.music_sources_primary_text)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .hover(|this| {
                            this.bg(theme.music_sources_primary_hover)
                                .text_color(theme.music_sources_primary_hover_text)
                        })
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
                                            let sources = controller.registered_music_sources(cx);
                                            let scan_states = sources
                                                .iter()
                                                .map(|source| {
                                                    (
                                                        source.clone(),
                                                        controller
                                                            .music_source_scan_state(source, cx),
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
                        .child("Add folder"),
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
                                            settings.removal_preview = Some(preview);
                                            settings.source_error = None;
                                        }
                                        Err(error) => {
                                            settings.removal_preview = None;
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

pub(super) fn render_removal_dialog(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Option<AnyElement> {
    let preview = settings.removal_preview.clone()?;
    let source_label = preview.source.display().to_string();
    let exiting = settings.removal_dialog_exiting;
    let preview_for_remove = preview.clone();
    let entity_for_remove = entity.clone();
    let entity_for_close = entity.clone();
    let entity_for_exit = entity;

    Some(
        div()
            .id("music_source_removal_overlay")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(theme.music_sources_backdrop)
            .on_click(move |_, _, cx| {
                entity_for_close.update(cx, |settings, cx| {
                    settings.removal_dialog_exiting = true;
                    cx.notify();
                });
            })
            .motion("music_source_removal_overlay")
            .transition(snappy_interaction_transition())
            .opacity(if exiting { 0.0 } else { 1.0 })
            .child(
                div()
                    .id("music_source_removal_dialog")
                    .w_full()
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
                    .enter(|style| style.opacity(0.0).mt(px(10.0)).blur(4.0))
                    .base(|style| style.opacity(1.0).mt(px(0.0)).blur(0.0))
                    .transition(snappy_interaction_transition())
                    .exit_when(exiting, |style| {
                        style.opacity(0.0).mt(px(8.0)).blur(3.0)
                    })
                    .on_exit_complete(move |_, _, cx| {
                        entity_for_exit.update(cx, |settings, cx| {
                            settings.removal_preview = None;
                            settings.removal_dialog_exiting = false;
                            settings.source_error = None;
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Remove music source?"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.music_sources_muted)
                                    .child(source_label.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .p_3()
                            .rounded_lg()
                            .bg(theme.music_sources_warning_surface)
                            .text_sm()
                            .text_color(theme.music_sources_warning_text)
                            .child("Removing this source also removes its exclusively owned music from the library. Tracks covered by other registered folders are kept."),
                    )
                    .child(
                        div()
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
                    .when_some(settings.source_error.clone(), |this, error| {
                        this.child(
                            div()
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
                                    .hover(|this| {
                                        this.bg(theme.music_sources_control_hover)
                                    })
                                    .on_click({
                                        let entity = entity_for_remove.clone();
                                        move |_, _, cx| {
                                            entity.update(cx, |settings, cx| {
                                                settings.removal_dialog_exiting = true;
                                                settings.source_error = None;
                                                cx.notify();
                                            });
                                        }
                                    })
                                    .child("Cancel"),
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
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .cursor_pointer()
                                    .hover(|this| {
                                        this.bg(theme.music_sources_unavailable)
                                            .text_color(theme.music_sources_dialog)
                                    })
                                    .on_click(move |_, _, cx| {
                                        let controller = cx.global::<Controller>().clone();
                                        match controller.remove_music_source(&preview_for_remove, cx)
                                        {
                                            Ok(_) => {
                                                entity_for_remove.update(cx, |settings, cx| {
                                                    settings.removal_dialog_exiting = true;
                                                    settings.source_error = None;
                                                    cx.notify();
                                                });
                                            }
                                            Err(error) => {
                                                let refreshed = controller
                                                    .preview_music_source_removal(
                                                        &preview_for_remove.source,
                                                        cx,
                                                    );
                                                entity_for_remove.update(cx, |settings, cx| {
                                                    settings.source_error = Some(format!(
                                                        "Could not remove {}: {error}. Review the updated preview before retrying.",
                                                        preview_for_remove.source.display()
                                                    ));
                                                    settings.removal_preview = refreshed.ok();
                                                    settings.removal_dialog_exiting = false;
                                                    cx.notify();
                                                });
                                            }
                                        }
                                    })
                                    .child("Remove source"),
                            ),
                    ),
            )
            .into_any_element(),
    )
}

fn removal_metric(value: usize, label: &'static str, theme: &Theme) -> impl IntoElement {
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
                .font_weight(FontWeight::SEMIBOLD)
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
