use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{animations::snappy_interaction_transition, theme::Theme};

pub fn toggle(
    id: impl AsRef<str>,
    value: bool,
    theme: &Theme,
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
            theme.settings_accent
        } else {
            theme.settings_control_bg
        })
        .border_1()
        .border_color(theme.settings_border)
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
                    theme.settings_toggle_thumb_active_bg
                } else {
                    theme.settings_toggle_thumb_inactive_bg
                })
                .motion(format!("toggle_thumb_{id}"))
                .transition(snappy_interaction_transition()),
        )
}
