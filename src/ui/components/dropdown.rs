use std::time::Duration;

use gpui::{
    App, Bounds, ClickEvent, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled, Window, div, px, rems,
};
use wgpui_motion::{MotionExt, prelude::Transition};

use crate::ui::{
    animations::snappy_interaction_transition,
    components::icons::{Icons, icon},
};

#[derive(Clone, Copy)]
pub struct DropdownColors {
    pub control_background: gpui::Rgba,
    pub control_border: gpui::Rgba,
    pub control_text: gpui::Rgba,
    pub control_hover_background: gpui::Rgba,
    pub control_icon: gpui::Rgba,
    pub menu_background: gpui::Rgba,
    pub menu_border: gpui::Rgba,
    pub item_text: gpui::Rgba,
    pub selected_item_background: gpui::Rgba,
    pub selected_item_text: gpui::Rgba,
    pub item_hover_background: gpui::Rgba,
    pub item_hover_text: gpui::Rgba,
}

#[derive(Clone, Copy)]
pub struct DropdownMenuLayout {
    pub padding: Pixels,
    pub gap: Pixels,
    pub item_height: Pixels,
    pub item_padding_x: Pixels,
    pub menu_radius: Pixels,
    pub item_radius: Pixels,
    pub height_overhead: Pixels,
    pub hover_transition: Duration,
}

#[derive(Clone, Copy)]
pub enum DropdownMenuAlignment {
    Left(Pixels),
    Right(Pixels),
}

#[derive(Clone, Copy)]
pub struct DropdownMenuPosition {
    pub alignment: DropdownMenuAlignment,
    pub top: Pixels,
    pub width: Pixels,
    pub height: Pixels,
}

impl DropdownMenuLayout {
    #[must_use]
    pub fn standard() -> Self {
        Self {
            padding: px(4.0),
            gap: px(2.0),
            item_height: px(38.0),
            item_padding_x: px(8.0),
            menu_radius: px(6.0),
            item_radius: px(4.0),
            height_overhead: px(14.0),
            hover_transition: Duration::ZERO,
        }
    }

    #[must_use]
    pub fn compact() -> Self {
        Self {
            padding: px(8.0),
            gap: px(4.0),
            item_height: px(30.0),
            item_padding_x: px(12.0),
            menu_radius: px(8.0),
            item_radius: px(6.0),
            height_overhead: px(0.0),
            hover_transition: Duration::from_millis(90),
        }
    }
}

pub fn button(
    id: &'static str,
    value: String,
    colors: DropdownColors,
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
        .border_color(colors.control_border)
        .bg(colors.control_background)
        .text_sm()
        .text_color(colors.control_text)
        .cursor_pointer()
        .hover(|style| style.bg(colors.control_hover_background))
        .on_click(on_click)
        .motion(format!("dropdown_button_motion_{id}"))
        .transition(snappy_interaction_transition())
        .child(value)
        .child(
            div().absolute().right(px(10.0)).top(px(7.0)).child(
                icon(Icons::ChevronDown)
                    .size_4()
                    .text_color(colors.control_icon),
            ),
        )
}

pub fn menu(
    id: &'static str,
    options: &[String],
    selected: usize,
    anchor: Bounds<Pixels>,
    page: Bounds<Pixels>,
    colors: DropdownColors,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let layout = DropdownMenuLayout::standard();
    let width = anchor.size.width.min(page.size.width - px(16.0));
    let gap = px(8.0);
    let desired_height = layout.item_height * options.len() as f32
        + layout.gap * options.len().saturating_sub(1) as f32
        + layout.height_overhead;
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

    menu_at(
        id,
        options,
        selected,
        DropdownMenuPosition {
            alignment: DropdownMenuAlignment::Left(left),
            top,
            width,
            height,
        },
        layout,
        colors,
        on_select,
    )
}

pub fn menu_at(
    id: &'static str,
    options: &[String],
    selected: usize,
    position: DropdownMenuPosition,
    layout: DropdownMenuLayout,
    colors: DropdownColors,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let mut menu = div()
        .id(format!("dropdown_menu_{id}"))
        .absolute()
        .top(position.top);
    menu = match position.alignment {
        DropdownMenuAlignment::Left(left) => menu.left(left),
        DropdownMenuAlignment::Right(right) => menu.right(right),
    };
    menu.w(position.width)
        .h(position.height)
        .max_h(position.height)
        .p(layout.padding)
        .flex()
        .flex_col()
        .gap_y(layout.gap)
        .overflow_y_scroll()
        .rounded(layout.menu_radius)
        .border_1()
        .border_color(colors.menu_border)
        .bg(colors.menu_background)
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .children(options.iter().enumerate().map(|(index, option)| {
            let on_select = on_select.clone();
            let item_hover_background = colors.item_hover_background;
            let item_hover_text = colors.item_hover_text;
            div()
                .id(format!("dropdown_{id}_option_{index}"))
                .w_full()
                .h(layout.item_height)
                .flex_shrink_0()
                .min_w_0()
                .px(layout.item_padding_x)
                .flex()
                .items_center()
                .rounded(layout.item_radius)
                .text_sm()
                .font_weight(FontWeight::NORMAL)
                .text_color(if index == selected {
                    colors.selected_item_text
                } else {
                    colors.item_text
                })
                .whitespace_nowrap()
                .bg(if index == selected {
                    colors.selected_item_background
                } else {
                    colors.menu_background
                })
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| on_select(index, window, cx))
                .child(option.clone())
                .motion(format!("dropdown_{id}_option_motion_{index}"))
                .transition(Transition::new(layout.hover_transition))
                .while_hovered(move |style| {
                    style
                        .bg(item_hover_background)
                        .text_color(item_hover_text)
                        .text_size(rems(0.875))
                })
        }))
}
