use gpui::{
    AnyElement, App, Bounds, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    px, relative, rems,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{
    animations::sidebar_transition,
    components::bounds_observer::observe_bounds,
    components::icons::{Icons, icon},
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
    _index: usize,
    rows: Vec<AnyElement>,
    _settings: &SettingsSection,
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

    group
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
                    state.settled_category = state.selected;
                    state.previous_category = state.selected;
                    state.target_category = state.selected;
                }
                state.persist_preferences(cx);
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
    options: &[String],
    settings: Entity<SettingsSection>,
    selected: usize,
    _opened: bool,
    theme: &Theme,
) -> impl IntoElement {
    let current = selected.min(options.len().saturating_sub(1));
    let value = options.get(current).cloned().unwrap_or_default();
    let state_for_toggle = settings.clone();
    let settings_for_bounds = settings.clone();
    let control = div().w_full().max_w(px(168.0)).child(observe_bounds(
        format!("settings_dropdown_anchor_{id}"),
        div()
            .id(format!("settings_dropdown_{id}"))
            .relative()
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
                    state.dropdown_bounds = None;
                    cx.notify();
                });
            })
            .motion(format!("settings_dropdown_button_motion_{id}"))
            .transition(sidebar_transition())
            .child(value)
            .child(
                div().absolute().right(px(10.0)).top(px(7.0)).child(
                    icon(Icons::ChevronDown)
                        .size_4()
                        .text_color(theme.settings_muted),
                ),
            ),
        move |bounds, _, cx| {
            settings_for_bounds.update(cx, |state, cx| {
                if state.dropdown_bounds != Some(bounds) {
                    state.dropdown_bounds = Some(bounds);
                    cx.notify();
                }
            });
        },
    ));

    setting_row(id, title, description, control, theme)
}

pub(super) fn dropdown_menu(
    id: &'static str,
    options: &[String],
    settings: Entity<SettingsSection>,
    selected: usize,
    anchor: Bounds<Pixels>,
    page: Bounds<Pixels>,
    theme: &Theme,
) -> impl IntoElement {
    let width = anchor.size.width.min(page.size.width - px(16.0));
    let gap = px(8.0);
    let option_height = px(38.0);
    let menu_padding = px(14.0);
    let desired_height = option_height * options.len() as f32
        + px(options.len().saturating_sub(1) as f32 * 2.0)
        + menu_padding;
    let left = anchor.origin.x - page.origin.x;
    let anchor_top = anchor.origin.y - page.origin.y;
    let top_below = anchor_top + anchor.size.height + gap;
    let available_below = page.size.height - top_below - gap;
    let available_above = anchor_top - gap;
    let height = desired_height.min((page.size.height - px(16.0)).max(px(0.0)));
    let top = if available_below >= desired_height {
        top_below
    } else if available_above >= desired_height {
        anchor_top - gap - height
    } else {
        top_below
    }
    .max(px(8.0))
    .min(page.size.height - height - px(8.0));
    let left = if left + width > page.size.width {
        page.size.width - width - px(8.0)
    } else {
        left
    };

    div()
        .id(format!("settings_dropdown_menu_{id}"))
        .absolute()
        .left(left)
        .top(top)
        .w(width)
        .h(height)
        .max_h(height)
        .p_1()
        .flex()
        .flex_col()
        .gap_y(px(2.0))
        .overflow_y_scroll()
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
                .h(option_height)
                .flex_shrink_0()
                .min_w_0()
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .text_sm()
                .text_color(theme.settings_text)
                .bg(if index == selected {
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
                        state.set_dropdown_value(id, index);
                        state.open_dropdown = None;
                        state.persist_preferences(cx);
                        cx.notify();
                    });
                })
                .child(option.clone())
        }))
}

pub(super) fn string_options<const N: usize>(options: [&str; N]) -> [String; N] {
    options.map(str::to_string)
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
                state.persist_preferences(cx);
                cx.notify();
            });
        })
        .motion(format!("settings_checkbox_motion_{id}"))
        .transition(crate::ui::animations::sidebar_transition())
        .when(value, |this| {
            this.child(icon(Icons::Check).size_4().text_color(theme.app_bg))
        });

    setting_row(id, title, description, control, theme)
}

pub(super) fn action_row_with_click(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    label: &'static str,
    destructive: bool,
    theme: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let button = div()
        .id(format!("settings_action_{id}"))
        .w_auto()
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
        .on_click(on_click)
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
        .max_w(px(360.0))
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
            if settings.read(cx).recording_shortcut.is_some() {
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
    bindings: Vec<String>,
    conflict: Option<String>,
    settings: Entity<SettingsSection>,
    recording: bool,
    recording_focus: FocusHandle,
    theme: &Theme,
) -> impl IntoElement {
    let displayed_bindings = if recording {
        vec!["Listening…".to_string()]
    } else if bindings.is_empty() {
        vec!["Unassigned".to_string()]
    } else {
        bindings
    };

    div()
        .id(format!("settings_shortcut_row_{id}"))
        .w_full()
        .py_3()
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
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_2()
                        .gap_y_1()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.settings_text)
                                .child(action),
                        )
                        .when_some(conflict, |this, conflicting_action| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.settings_destructive)
                                    .child(format!("Conflicts with {conflicting_action}")),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_x_1()
                        .children(
                            displayed_bindings
                                .into_iter()
                                .map(|binding| {
                                    let settings = settings.clone();
                                    let recording_focus = recording_focus.clone();
                                    let key_labels = if recording {
                                        vec!["Listening…".to_string()]
                                    } else {
                                        key_labels(&binding)
                                    };
                                    let chord = div()
                                        .id(format!("settings_shortcut_binding_{id}_{binding}"))
                                        .flex()
                                        .items_center()
                                        .gap_x_1()
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(if recording {
                                            theme.settings_accent
                                        } else {
                                            theme.settings_border
                                        })
                                        .bg(theme.settings_control_bg)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if recording {
                                            theme.settings_accent
                                        } else {
                                            theme.settings_text
                                        })
                                        .cursor_pointer()
                                        .hover(|style| style.bg(theme.settings_control_hover))
                                        .on_click(move |_, window, cx| {
                                            recording_focus.focus(window, cx);
                                            settings.update(cx, |settings, cx| {
                                                settings.recording_shortcut = Some(id);
                                                cx.notify();
                                            });
                                            crate::ui::global_keybinds::set_shortcut_recording(
                                                true, cx,
                                            );
                                        })
                                        .children(key_labels.into_iter().enumerate().flat_map(
                                            |(index, key)| {
                                                let separator = (index > 0).then(|| {
                                                    div()
                                                        .text_color(theme.settings_muted)
                                                        .child("+")
                                                });
                                                let label = div()
                                                    .px_1()
                                                    .py(px(2.0))
                                                    .rounded_sm()
                                                    .border_1()
                                                    .border_color(theme.settings_border)
                                                    .bg(theme.settings_control_hover)
                                                    .text_color(if recording {
                                                        theme.settings_accent
                                                    } else {
                                                        theme.settings_text
                                                    })
                                                    .child(key);
                                                separator.into_iter().chain([label])
                                            },
                                        ));
                                    chord
                                })
                                .collect::<Vec<_>>(),
                        ),
                ),
        )
        .child(div().w_full().h(px(1.0)).bg(theme.settings_border))
}

fn key_labels(binding: &str) -> Vec<String> {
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
        .collect()
}
