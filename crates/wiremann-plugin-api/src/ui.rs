use gpui::{
    App, ClickEvent, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, svg,
};
use std::rc::Rc;
use wgpui_motion::prelude::MotionExt;

mod text_input;
pub use text_input::{PluginTextInput, PluginTextInputState, register_text_input_keybindings};

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Small semantic palette copied from Wiremann's active theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PluginTheme {
    /// Font inherited from the host UI; plugins can override it with another
    /// static family name when building their own themed views.
    pub font_family: &'static str,
    pub background: gpui::Rgba,
    pub surface: gpui::Rgba,
    pub surface_hover: gpui::Rgba,
    pub text: gpui::Rgba,
    pub muted_text: gpui::Rgba,
    pub border: gpui::Rgba,
    pub accent: gpui::Rgba,
    pub destructive: gpui::Rgba,
    pub input_background: gpui::Rgba,
    pub input_focus_border: gpui::Rgba,
    pub input_text: gpui::Rgba,
    pub input_placeholder: gpui::Rgba,
    pub input_caret: gpui::Rgba,
    pub input_selection: gpui::Rgba,
    pub dropdown_background: gpui::Rgba,
    pub dropdown_selected_background: gpui::Rgba,
    pub dropdown_hover_background: gpui::Rgba,
    pub toggle_thumb_active: gpui::Rgba,
    pub toggle_thumb_inactive: gpui::Rgba,
}

/// Host context currently exposes the active theme; more context can be added
/// here without exposing Wiremann's internal application state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PluginUiContext {
    pub theme: PluginTheme,
}

/// Motion utilities supported by Wiremann's plugin UI surface.
pub mod animation {
    use std::time::Duration;

    pub use wgpui_motion::prelude::{MotionExt, Spring, Transition};

    /// Matches Wiremann's snappy control spring.
    #[must_use]
    pub fn interactive_transition() -> Transition {
        Transition::spring(Spring {
            mass: 0.5,
            ..Spring::SNAPPY
        })
    }

    /// Uses the same spring as controls and text-input focus transitions.
    #[must_use]
    pub fn panel_transition() -> Transition {
        interactive_transition()
    }

    /// Matches Wiremann's 90 ms dropdown-menu entrance transition.
    #[must_use]
    pub fn dropdown_transition() -> Transition {
        Transition::new(Duration::from_millis(90))
    }
}

pub mod components {
    use super::*;

    pub fn row() -> Div {
        div().flex().items_center().gap_2()
    }

    pub fn column() -> Div {
        div().flex().flex_col().gap_2()
    }

    pub fn label(text: impl Into<SharedString>, theme: &PluginTheme) -> impl IntoElement {
        div()
            .font_family(theme.font_family)
            .text_sm()
            .text_color(theme.text)
            .child(text.into())
    }

    pub fn muted_label(text: impl Into<SharedString>, theme: &PluginTheme) -> impl IntoElement {
        div()
            .font_family(theme.font_family)
            .text_xs()
            .text_color(theme.muted_text)
            .child(text.into())
    }

    pub fn button(
        id: &'static str,
        text: impl Into<SharedString>,
        theme: &PluginTheme,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        div()
            .id(format!("plugin_button_{id}"))
            .font_family(theme.font_family)
            .debug_selector(move || format!("plugin_button_{id}"))
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_sm()
            .text_color(theme.text)
            .cursor_pointer()
            .hover(|style| style.bg(theme.surface_hover))
            .on_click(on_click)
            .motion(format!("plugin_button_motion_{id}"))
            .transition(animation::interactive_transition())
            .while_pressed(|style| style.opacity(0.78))
            .child(text.into())
    }

    pub fn checkbox(
        id: &'static str,
        text: impl Into<SharedString>,
        checked: bool,
        theme: &PluginTheme,
        on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let next = !checked;
        div()
            .id(format!("plugin_checkbox_{id}"))
            .font_family(theme.font_family)
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .on_click(move |_, window, cx| on_change(next, window, cx))
            .motion(format!("plugin_checkbox_motion_{id}"))
            .transition(animation::interactive_transition())
            .while_pressed(|style| style.opacity(0.75))
            .child(
                div()
                    .size(px(20.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .border_1()
                    .border_color(if checked { theme.accent } else { theme.border })
                    .bg(if checked {
                        theme.accent
                    } else {
                        theme.input_background
                    })
                    .motion(format!("plugin_checkbox_box_{id}"))
                    .transition(animation::interactive_transition())
                    .child(
                        div()
                            .size(px(16.0))
                            .motion(format!("plugin_checkbox_mark_{id}"))
                            .transition(animation::interactive_transition())
                            .base(|style| style.opacity(0.0))
                            .variant_when(checked, |style| style.opacity(1.0))
                            .child(
                                svg()
                                    .path("icons/check.svg")
                                    .size_full()
                                    .text_color(theme.background),
                            ),
                    ),
            )
            .child(label(text, theme))
    }

    pub fn toggle(
        id: &'static str,
        text: impl Into<SharedString>,
        enabled: bool,
        theme: &PluginTheme,
        on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let next = !enabled;
        div()
            .id(format!("plugin_toggle_{id}"))
            .font_family(theme.font_family)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .cursor_pointer()
            .on_click(move |_, window, cx| on_change(next, window, cx))
            .child(label(text, theme))
            .child(
                div()
                    .w(px(38.0))
                    .h(px(22.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .bg(if enabled { theme.accent } else { theme.surface })
                    .flex()
                    .items_center()
                    .justify_start()
                    .px(px(2.0))
                    .child(
                        div()
                            .size(px(14.0))
                            .rounded_full()
                            .bg(if enabled {
                                theme.toggle_thumb_active
                            } else {
                                theme.toggle_thumb_inactive
                            })
                            .when(enabled, |this| this.ml(px(14.0)))
                            .motion(format!("plugin_toggle_thumb_{id}"))
                            .transition(animation::interactive_transition()),
                    )
                    .motion(format!("plugin_toggle_track_{id}"))
                    .transition(animation::interactive_transition()),
            )
    }

    /// A compact controlled dropdown. `expanded` and the selected index remain
    /// plugin-owned state; options report their index through `on_select`.
    pub fn select(
        id: &'static str,
        options: &[String],
        selected: usize,
        expanded: bool,
        theme: &PluginTheme,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let on_select: SelectHandler = Rc::new(on_select);
        let selected_text = options
            .get(selected)
            .cloned()
            .unwrap_or_else(|| "Select...".to_owned());
        let mut select = div()
            .id(format!("plugin_select_{id}"))
            .font_family(theme.font_family)
            .relative()
            .w_full()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.input_background)
            .text_sm()
            .text_color(theme.text)
            .cursor_pointer()
            .hover(|style| style.bg(theme.surface_hover))
            .on_click(on_toggle)
            .motion(format!("plugin_select_trigger_{id}"))
            .transition(animation::interactive_transition())
            .flex()
            .items_center()
            .justify_between()
            .child(selected_text)
            .child(
                svg()
                    .path("icons/chevron-down.svg")
                    .size(px(16.0))
                    .text_color(theme.muted_text),
            );

        if expanded {
            select = select.child(
                gpui::deferred(
                    div()
                        .absolute()
                        .top(px(44.0))
                        .left_0()
                        .right_0()
                        .max_h(px(240.0))
                        .p_2()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.dropdown_background)
                        .flex()
                        .flex_col()
                        .gap_y(px(4.0))
                        .overflow_y_scroll()
                        .occlude()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .motion(format!("plugin_select_menu_{id}"))
                        .transition(animation::dropdown_transition())
                        .enter(|style| style.opacity(0.0))
                        .base(|style| style.opacity(1.0))
                        .children(options.iter().enumerate().map(|(index, option)| {
                            let on_select = std::rc::Rc::clone(&on_select);
                            div()
                                .id(format!("plugin_select_{id}_{index}"))
                                .w_full()
                                .h(px(30.0))
                                .flex_shrink_0()
                                .px_3()
                                .flex()
                                .items_center()
                                .rounded(px(6.0))
                                .text_sm()
                                .font_weight(FontWeight::NORMAL)
                                .text_color(theme.text)
                                .bg(if index == selected {
                                    theme.dropdown_selected_background
                                } else {
                                    theme.dropdown_background
                                })
                                .cursor_pointer()
                                .hover(|style| {
                                    style
                                        .bg(theme.dropdown_hover_background)
                                        .text_size(gpui::rems(0.875))
                                })
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    on_select(index, window, cx);
                                })
                                .motion(format!("plugin_select_option_{id}_{index}"))
                                .transition(animation::interactive_transition())
                                .child(option.clone())
                        })),
                )
                .with_priority(100),
            );
        }
        select
    }
}
