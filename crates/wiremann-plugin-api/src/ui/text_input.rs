use std::rc::Rc;

use gpui::{
    App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div, px,
};

use super::PluginTheme;

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// Minimal single-line text input state for plugin-owned views.
pub struct PluginTextInputState {
    value: SharedString,
    focus_handle: FocusHandle,
    on_change: Option<ChangeHandler>,
}

impl PluginTextInputState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            value: SharedString::default(),
            focus_handle: cx.focus_handle(),
            on_change: None,
        }
    }

    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn update_from_key(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let next = if key == "backspace" {
            let mut value = self.value.to_string();
            value.pop();
            Some(value)
        } else if let Some(text) = event.keystroke.key_char.as_deref()
            && !text.is_empty()
            && !text.chars().any(char::is_control)
            && (!event.keystroke.modifiers.control || event.keystroke.modifiers.alt)
            && !event.keystroke.modifiers.platform
        {
            Some(format!("{}{text}", self.value))
        } else {
            None
        };
        let Some(next) = next else {
            return false;
        };
        self.value = next.into();
        cx.notify();
        true
    }
}

/// Single-line plugin input. It supports focus, character insertion, and
/// backspace; use GPUI directly for richer editing requirements.
#[derive(IntoElement)]
pub struct PluginTextInput {
    state: Entity<PluginTextInputState>,
    id: SharedString,
    placeholder: SharedString,
    theme: PluginTheme,
    on_change: Option<ChangeHandler>,
}

impl PluginTextInput {
    pub fn new(
        state: &Entity<PluginTextInputState>,
        id: impl Into<SharedString>,
        theme: PluginTheme,
    ) -> Self {
        Self {
            state: state.clone(),
            id: id.into(),
            placeholder: SharedString::default(),
            theme,
            on_change: None,
        }
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    #[must_use]
    pub fn on_change(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl gpui::RenderOnce for PluginTextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.clone();
        let on_change = self.on_change.clone();
        state.update(cx, |state, _| state.on_change = on_change.clone());
        let value = state.read(cx).value.clone();
        let focus_handle = state.read(cx).focus_handle.clone();
        let is_focused = focus_handle.is_focused(window);
        let key_state = state.clone();
        let key_change = on_change;
        let theme = self.theme;

        div()
            .id(self.id)
            .w_full()
            .h(px(40.0))
            .px_3()
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(if is_focused {
                theme.input_focus_border
            } else {
                theme.border
            })
            .bg(theme.input_background)
            .text_sm()
            .text_color(if value.is_empty() {
                theme.input_placeholder
            } else {
                theme.input_text
            })
            .cursor_text()
            .track_focus(&focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&state, |state, _, window, cx| state.focus(window, cx)),
            )
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    window.blur();
                    cx.stop_propagation();
                    return;
                }
                let changed = key_state.update(cx, |state, cx| state.update_from_key(event, cx));
                if changed {
                    let value = key_state.read(cx).value.clone();
                    if let Some(handler) = &key_change {
                        handler(value, window, cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(if value.is_empty() {
                self.placeholder
            } else {
                value
            })
    }
}
