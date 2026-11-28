use gpui::{
    Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{animations::sidebar_transition, theme::Theme};

use super::{SettingsCategory, SettingsSection};

pub(super) fn render(
    settings: Entity<SettingsSection>,
    selected: SettingsCategory,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .id("settings_sidebar")
        .w(px(220.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.settings_border)
        .bg(theme.settings_sidebar_bg)
        .px_3()
        .pt_7()
        .child(
            div()
                .px_2()
                .pb_4()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.settings_title)
                .child("Settings"),
        )
        .children(SettingsCategory::ALL.into_iter().map(|category| {
            let active = category == selected;
            let entity = settings.clone();
            div()
                .id(format!("settings_category_{}", category.key()))
                .w_full()
                .min_w_0()
                .px_2()
                .py_2()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active {
                    theme.settings_sidebar_text_active
                } else {
                    theme.settings_sidebar_text
                })
                .bg(if active {
                    theme.settings_sidebar_bg_active
                } else {
                    theme.settings_sidebar_bg
                })
                .hover(|style| style.bg(theme.settings_control_hover))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |settings, cx| {
                        if settings.selected != category {
                            settings.outgoing = if settings.toggle("reduce_motion") {
                                None
                            } else {
                                Some(settings.selected)
                            };
                            settings.selected = category;
                            settings.generation = settings.generation.wrapping_add(1);
                            cx.notify();
                        }
                    });
                })
                .motion(format!("settings_category_{}", category.key()))
                .transition(sidebar_transition())
                .child(category.title())
        }))
}
