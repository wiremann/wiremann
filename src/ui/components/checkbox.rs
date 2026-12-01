use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{
    animations::snappy_interaction_transition,
    components::icons::{Icons, icon},
    theme::Theme,
};

pub fn checkbox(
    id: &'static str,
    value: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(format!("checkbox_{id}"))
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
        .on_click(on_click)
        .motion(format!("checkbox_motion_{id}"))
        .transition(snappy_interaction_transition())
        .when(value, |this| {
            this.child(icon(Icons::Check).size_4().text_color(theme.app_bg))
        })
}
