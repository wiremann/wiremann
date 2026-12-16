use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, Rgba, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{animations::snappy_interaction_transition, theme::Theme};

#[derive(Clone, Copy)]
pub struct ToggleColors {
    pub active_track: Rgba,
    pub inactive_track: Rgba,
    pub border: Rgba,
    pub active_thumb: Rgba,
    pub inactive_thumb: Rgba,
}

pub fn toggle(
    id: impl AsRef<str>,
    value: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    toggle_with_colors(
        id,
        value,
        ToggleColors {
            active_track: theme.settings_accent,
            inactive_track: theme.settings_control_bg,
            border: theme.settings_border,
            active_thumb: theme.settings_toggle_thumb_active_bg,
            inactive_thumb: theme.settings_toggle_thumb_inactive_bg,
        },
        on_click,
    )
}

pub fn toggle_with_colors(
    id: impl AsRef<str>,
    value: bool,
    colors: ToggleColors,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id = id.as_ref();
    div()
        .id(format!("toggle_{id}"))
        .relative()
        .w(px(42.0))
        .h(px(24.0))
        .rounded_full()
        .cursor_pointer()
        .bg(if value {
            colors.active_track
        } else {
            colors.inactive_track
        })
        .border_1()
        .border_color(colors.border)
        .on_click(on_click)
        .motion(format!("toggle_track_{id}"))
        .transition(snappy_interaction_transition())
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(if value { 21.0 } else { 3.0 }))
                .size(px(16.0))
                .rounded_full()
                .bg(if value {
                    colors.active_thumb
                } else {
                    colors.inactive_thumb
                })
                .motion(format!("toggle_thumb_{id}"))
                .transition(snappy_interaction_transition()),
        )
}
