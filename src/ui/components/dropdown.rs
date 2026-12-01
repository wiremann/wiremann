use gpui::{
    App, Bounds, ClickEvent, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use wgpui_motion::prelude::MotionExt;

use crate::ui::{
    animations::snappy_interaction_transition,
    components::icons::{Icons, icon},
    theme::Theme,
};

pub fn button(
    id: &'static str,
    value: String,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(format!("dropdown_{id}"))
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
        .on_click(on_click)
        .motion(format!("dropdown_button_motion_{id}"))
        .transition(snappy_interaction_transition())
        .child(value)
        .child(
            div().absolute().right(px(10.0)).top(px(7.0)).child(
                icon(Icons::ChevronDown)
                    .size_4()
                    .text_color(theme.settings_muted),
            ),
        )
}

pub fn menu(
    id: &'static str,
    options: &[String],
    selected: usize,
    anchor: Bounds<Pixels>,
    page: Bounds<Pixels>,
    theme: &Theme,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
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
        .id(format!("dropdown_menu_{id}"))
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
            let on_select = on_select.clone();
            div()
                .id(format!("dropdown_{id}_option_{index}"))
                .w_full()
                .h(option_height)
                .flex_shrink_0()
                .min_w_0()
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .text_sm()
                .font_weight(FontWeight::NORMAL)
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
                .on_click(move |_, window, cx| on_select(index, window, cx))
                .child(option.clone())
        }))
}
