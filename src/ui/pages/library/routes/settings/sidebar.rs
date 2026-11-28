use gpui::{
    Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{animations::sidebar_transition, components::icons::icon, theme::Theme};

use super::{SettingsCategory, SettingsSection};

pub(super) fn render(
    settings: Entity<SettingsSection>,
    selected: SettingsCategory,
    width: f32,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .id("settings_sidebar")
        .w(px(width))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.settings_border)
        .bg(theme.settings_sidebar_bg)
        .px_3()
        .pt_5()
        .children(SettingsCategory::ALL.into_iter().map(|category| {
            let active = category == selected;
            let entity = settings.clone();
            div()
                .id(format!("settings_category_{}", category.key()))
                .w_full()
                .min_w_0()
                .px_2()
                .py(px(10.0))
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
                .hover(|style| style.text_color(theme.settings_sidebar_text_active))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |settings, cx| {
                        if settings.selected != category {
                            settings.selected = category;
                            settings.generation = settings.generation.wrapping_add(1);
                            if settings.toggle("reduce_motion") {
                                settings.settled_category = category;
                                settings.previous_category = category;
                                settings.target_category = category;
                            } else {
                                settings.previous_category = settings.target_category;
                                settings.target_category = category;
                            }
                            cx.notify();
                        }
                    });
                })
                .motion(format!("settings_category_{}", category.key()))
                .transition(sidebar_transition())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(icon(category.icon()).size_4())
                        .child(category.title()),
                )
        }))
}
