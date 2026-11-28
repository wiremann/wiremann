use std::time::Duration;

use gpui::{
    AnyElement, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative, rems,
};
use wgpui_motion::prelude::{MotionExt, presets};

use crate::ui::{
    animations::{page_transition, sidebar_transition},
    components::slider::{Slider, SliderState},
    theme::Theme,
};

use super::SettingsSection;

pub(super) fn page_header(
    title: &'static str,
    description: &'static str,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .w_full()
        .pb_5()
        .child(
            div()
                .text_size(rems(1.75))
                .font_weight(FontWeight::BOLD)
                .tracking_tight()
                .text_color(theme.settings_title)
                .child(title),
        )
        .child(
            div()
                .pt_1()
                .text_sm()
                .text_color(theme.settings_muted)
                .child(description),
        )
}

pub(super) fn group(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    index: usize,
    rows: Vec<AnyElement>,
    settings: &SettingsSection,
    theme: &Theme,
) -> impl IntoElement {
    let group = div()
        .id(format!("settings_group_{id}"))
        .w_full()
        .pb_5()
        .child(
            div()
                .pb_2()
                .text_base()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.settings_text)
                .child(title),
        )
        .child(
            div()
                .pb_1()
                .text_xs()
                .text_color(theme.settings_muted)
                .child(description),
        )
        .children(rows);

    if settings.toggle("reduce_motion") {
        group.into_any_element()
    } else {
        group
            .motion(format!("settings_group_motion_{id}"))
            .transition(page_transition().delay(presets::stagger(index, Duration::from_millis(40))))
            .enter(|style| style.opacity(0.0).top(px(6.0)))
            .base(|style| style.opacity(1.0).top(px(0.0)))
            .into_any_element()
    }
}

pub(super) fn setting_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    control: impl IntoElement,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .id(format!("setting_row_{id}"))
        .w_full()
        .py_3()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.settings_text)
                                .child(title),
                        )
                        .child(
                            div()
                                .pt_1()
                                .text_xs()
                                .text_color(theme.settings_muted)
                                .child(description),
                        ),
                )
                .child(
                    div()
                        .w(relative(0.45))
                        .max_w(relative(0.45))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(control),
                ),
        )
        .child(div().mt_3().w_full().h(px(1.0)).bg(theme.settings_border))
}

pub(super) fn toggle_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    settings: Entity<SettingsSection>,
    value: bool,
    theme: &Theme,
) -> impl IntoElement {
    let control = div()
        .id(format!("settings_toggle_{id}"))
        .relative()
        .w(px(42.0))
        .h(px(24.0))
        .rounded_full()
        .cursor_pointer()
        .bg(if value {
            theme.settings_accent
        } else {
            theme.settings_control_bg
        })
        .border_1()
        .border_color(theme.settings_border)
        .on_click(move |_, _, cx| {
            settings.update(cx, |state, cx| {
                let enabled = state.toggles.entry(id).or_insert(value);
                *enabled = !*enabled;
                if id == "reduce_motion" && *enabled {
                    state.outgoing = None;
                }
                cx.notify();
            });
        })
        .motion(format!("settings_toggle_track_{id}"))
        .transition(sidebar_transition())
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(if value { 21.0 } else { 3.0 }))
                .size(px(16.0))
                .rounded_full()
                .bg(if value {
                    theme.app_bg
                } else {
                    theme.settings_muted
                })
                .motion(format!("settings_toggle_thumb_{id}"))
                .transition(sidebar_transition()),
        );

    setting_row(id, title, description, control, theme)
}

pub(super) fn dropdown_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    options: &'static [&'static str],
    settings: Entity<SettingsSection>,
    selected: usize,
    opened: bool,
    theme: &Theme,
) -> impl IntoElement {
    let current = selected.min(options.len().saturating_sub(1));
    let value = options.get(current).copied().unwrap_or("");
    let state_for_toggle = settings.clone();
    let control = div()
        .relative()
        .w_full()
        .max_w(relative(1.0))
        .child(
            div()
                .id(format!("settings_dropdown_{id}"))
                .w_full()
                .min_w_0()
                .px_3()
                .py_2()
                .rounded_md()
                .border_1()
                .border_color(theme.settings_border)
                .bg(theme.library_sort_controls_bg)
                .text_sm()
                .text_color(theme.settings_text)
                .cursor_pointer()
                .hover(|style| style.bg(theme.settings_control_hover))
                .on_click(move |_, _, cx| {
                    state_for_toggle.update(cx, |state, cx| {
                        state.open_dropdown = if state.open_dropdown == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                        cx.notify();
                    });
                })
                .motion(format!("settings_dropdown_button_motion_{id}"))
                .transition(sidebar_transition())
                .child(value)
                .child(
                    div()
                        .absolute()
                        .right(px(10.0))
                        .top(px(7.0))
                        .text_color(theme.settings_muted)
                        .child("⌄"),
                ),
        )
        .when(opened, |this| {
            this.child(
                div()
                    .id(format!("settings_dropdown_menu_{id}"))
                    .absolute()
                    .top(px(38.0))
                    .left_0()
                    .w_full()
                    .max_h(px(220.0))
                    .p_1()
                    .flex()
                    .flex_col()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.settings_border)
                    .bg(theme.library_sort_menu_bg)
                    .occlude()
                    .children(options.iter().enumerate().map(|(index, option)| {
                        let state = settings.clone();
                        div()
                            .id(format!("settings_dropdown_{id}_option_{index}"))
                            .w_full()
                            .min_w(px(160.0))
                            .px_2()
                            .py_2()
                            .rounded_sm()
                            .text_sm()
                            .text_color(theme.settings_text)
                            .bg(if index == current {
                                theme.library_sort_menu_item_bg_selected
                            } else {
                                theme.library_sort_menu_bg
                            })
                            .cursor_pointer()
                            .hover(|style| {
                                style
                                    .bg(theme.library_sort_menu_item_bg_hover)
                                    .text_color(theme.library_sort_menu_item_text_hover)
                            })
                            .on_click(move |_, _, cx| {
                                state.update(cx, |state, cx| {
                                    state.dropdown_values.insert(id, index);
                                    state.open_dropdown = None;
                                    cx.notify();
                                });
                            })
                            .motion(format!("settings_dropdown_option_motion_{id}_{index}"))
                            .transition(sidebar_transition())
                            .child(*option)
                    })),
            )
        });

    setting_row(id, title, description, control, theme)
}

pub(super) fn checkbox_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    settings: Entity<SettingsSection>,
    value: bool,
    theme: &Theme,
) -> impl IntoElement {
    let control = div()
        .id(format!("settings_checkbox_{id}"))
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_1()
        .border_color(if value {
            theme.settings_accent
        } else {
            theme.settings_border
        })
        .bg(if value {
            theme.settings_accent
        } else {
            theme.settings_control_bg
        })
        .text_xs()
        .text_color(theme.app_bg)
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            settings.update(cx, |state, cx| {
                let enabled = state.toggles.entry(id).or_insert(value);
                *enabled = !*enabled;
                cx.notify();
            });
        })
        .motion(format!("settings_checkbox_motion_{id}"))
        .transition(crate::ui::animations::sidebar_transition())
        .child(if value { "✓" } else { "" });

    setting_row(id, title, description, control, theme)
}

pub(super) fn action_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    label: &'static str,
    destructive: bool,
    theme: &Theme,
) -> impl IntoElement {
    let button = div()
        .id(format!("settings_action_{id}"))
        .w_full()
        .max_w(relative(1.0))
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(if destructive {
            theme.settings_destructive
        } else {
            theme.settings_border
        })
        .text_sm()
        .text_color(if destructive {
            theme.settings_destructive
        } else {
            theme.settings_text
        })
        .bg(theme.settings_control_bg)
        .cursor_pointer()
        .hover(|style| style.bg(theme.settings_control_hover))
        .on_click(|_, _, _| {})
        .motion(format!("settings_action_motion_{id}"))
        .transition(sidebar_transition())
        .while_pressed(|style| style.opacity(0.72))
        .child(label);

    setting_row(id, title, description, button, theme)
}

pub(super) fn slider_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    slider: &Entity<SliderState>,
    value: String,
    theme: &Theme,
) -> impl IntoElement {
    let control = div()
        .w_full()
        .w_full()
        .max_w(relative(1.0))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .w_full()
                .flex()
                .justify_end()
                .text_xs()
                .text_color(theme.settings_muted)
                .child(value),
        )
        .child(
            Slider::new(slider, format!("settings_slider_{id}"), 4.0)
                .w_full()
                .bg(theme.settings_control_bg)
                .text_color(theme.settings_accent),
        );

    setting_row(id, title, description, control, theme)
}

pub(super) fn placeholder_note(text: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(theme.settings_control_bg)
        .text_xs()
        .text_color(theme.settings_muted)
        .child(text)
}

pub(super) fn search_input(
    settings: Entity<SettingsSection>,
    query: &str,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .id("settings_shortcut_search")
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(theme.settings_border)
        .bg(theme.settings_control_bg)
        .text_sm()
        .text_color(if query.is_empty() {
            theme.settings_muted
        } else {
            theme.settings_text
        })
        .cursor_text()
        .tab_index(0)
        .on_key_down(move |event, _, cx| {
            if event.is_held {
                return;
            }
            settings.update(cx, |state, cx| {
                match event.keystroke.key.as_str() {
                    "backspace" | "delete" => {
                        state.search.pop();
                    }
                    key if key.chars().count() == 1 => state.search.push_str(key),
                    _ => {}
                }
                cx.notify();
            });
        })
        .child(if query.is_empty() {
            "Search shortcuts…".to_string()
        } else {
            query.to_string()
        })
}

pub(super) fn shortcut_row(
    id: &'static str,
    action: &'static str,
    binding: &'static str,
    conflict: bool,
    settings: Entity<SettingsSection>,
    recording: bool,
    theme: &Theme,
) -> impl IntoElement {
    let settings_for_record = settings.clone();
    div()
        .id(format!("settings_shortcut_row_{id}"))
        .w_full()
        .py_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .text_sm()
                        .text_color(theme.settings_text)
                        .child(action),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(theme.settings_control_bg)
                        .text_xs()
                        .text_color(theme.settings_muted)
                        .child(binding),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_xs()
                        .text_color(if conflict {
                            theme.settings_destructive
                        } else {
                            theme.settings_muted
                        })
                        .child(if conflict {
                            "Conflict detected"
                        } else {
                            "No conflicts"
                        }),
                )
                .child(
                    div()
                        .id(format!("settings_record_shortcut_{id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.settings_border)
                        .bg(theme.settings_control_bg)
                        .text_xs()
                        .text_color(theme.settings_text)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.settings_control_hover))
                        .on_click(move |_, _, cx| {
                            settings_for_record.update(cx, |settings, cx| {
                                settings.recording_shortcut =
                                    if settings.recording_shortcut == Some(id) {
                                        None
                                    } else {
                                        Some(id)
                                    };
                                cx.notify();
                            });
                        })
                        .child(if recording {
                            "Press a key…"
                        } else {
                            "Record"
                        }),
                ),
        )
        .child(div().w_full().h(px(1.0)).bg(if conflict {
            theme.settings_destructive
        } else {
            theme.settings_border
        }))
}
