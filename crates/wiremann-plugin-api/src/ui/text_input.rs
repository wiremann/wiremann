use std::ops::Range;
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
    selection: Range<usize>,
    selection_reversed: bool,
    focus_handle: FocusHandle,
    on_change: Option<ChangeHandler>,
}

impl PluginTextInputState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            value: SharedString::default(),
            selection: 0..0,
            selection_reversed: false,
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
        let end = self.value.len();
        self.selection = end..end;
        self.selection_reversed = false;
        cx.notify();
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.selection_reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn select_to(&mut self, offset: usize) {
        if self.selection_reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.selection_reversed = !self.selection_reversed;
            self.selection = self.selection.end..self.selection.start;
        }
    }

    fn replace_selection(&mut self, inserted: &str) -> bool {
        let inserted = inserted.replace(['\r', '\n'], " ");
        let range = self.selection.clone();
        let next = format!(
            "{}{}{}",
            &self.value[..range.start],
            inserted,
            &self.value[range.end..]
        );
        let changed = next != self.value.as_ref();
        let cursor = range.start + inserted.len();
        self.value = next.into();
        self.selection = cursor..cursor;
        self.selection_reversed = false;
        changed
    }

    fn update_from_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let before = self.value.clone();
        if let Some(text) = event.keystroke.key_char.as_deref() {
            let alt_graph = modifiers.control && modifiers.alt;
            let can_insert = event.prefer_character_input
                || (!modifiers.platform
                    && !modifiers.function
                    && (!modifiers.control || alt_graph)
                    && (!modifiers.alt || alt_graph));
            if can_insert
                && !text.is_empty()
                && text.chars().all(|character| !character.is_control())
            {
                self.replace_selection(text);
                cx.notify();
                return (true, self.value != before);
            }
        }

        let word_modifier =
            (modifiers.control || modifiers.platform) && !event.prefer_character_input;
        let cursor = self.cursor();
        let has_selection = !self.selection.is_empty();
        match key {
            "left" => {
                let target = if has_selection && !modifiers.shift {
                    self.selection.start
                } else if word_modifier {
                    previous_word_boundary(&self.value, cursor)
                } else {
                    previous_boundary(&self.value, cursor)
                };
                if modifiers.shift {
                    self.select_to(target);
                } else {
                    self.selection = target..target;
                    self.selection_reversed = false;
                }
            }
            "right" => {
                let target = if has_selection && !modifiers.shift {
                    self.selection.end
                } else if word_modifier {
                    next_word_boundary(&self.value, cursor)
                } else {
                    next_boundary(&self.value, cursor)
                };
                if modifiers.shift {
                    self.select_to(target);
                } else {
                    self.selection = target..target;
                    self.selection_reversed = false;
                }
            }
            "home" | "end" => {
                let target = if key == "home" { 0 } else { self.value.len() };
                if modifiers.shift {
                    self.select_to(target);
                } else {
                    self.selection = target..target;
                    self.selection_reversed = false;
                }
            }
            "backspace" | "delete" => {
                if !has_selection {
                    let range = if key == "backspace" {
                        let start = if word_modifier {
                            previous_word_boundary(&self.value, cursor)
                        } else {
                            previous_boundary(&self.value, cursor)
                        };
                        start..cursor
                    } else {
                        let end = if word_modifier {
                            next_word_boundary(&self.value, cursor)
                        } else {
                            next_boundary(&self.value, cursor)
                        };
                        cursor..end
                    };
                    self.selection = range;
                }
                self.replace_selection("");
            }
            "a" if word_modifier => self.selection = 0..self.value.len(),
            "c" if word_modifier => {
                if has_selection {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.value[self.selection.clone()].to_string(),
                    ));
                }
            }
            "x" if word_modifier => {
                if has_selection {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.value[self.selection.clone()].to_string(),
                    ));
                    self.replace_selection("");
                }
            }
            "v" if word_modifier => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace_selection(&text);
                }
            }
            _ => {}
        }
        let handled = matches!(
            key,
            "left" | "right" | "home" | "end" | "backspace" | "delete"
        ) || (word_modifier && matches!(key, "a" | "c" | "x" | "v"));
        let changed = self.value != before;
        if handled {
            cx.notify();
        }
        (handled, changed)
    }
}

fn previous_boundary(value: &str, offset: usize) -> usize {
    value[..offset]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

fn next_boundary(value: &str, offset: usize) -> usize {
    value[offset..]
        .chars()
        .next()
        .map_or(value.len(), |character| offset + character.len_utf8())
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn previous_word_boundary(value: &str, mut offset: usize) -> usize {
    while offset > 0 {
        let previous = previous_boundary(value, offset);
        if !value[previous..offset]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
        {
            break;
        }
        offset = previous;
    }
    if offset == 0 {
        return offset;
    }
    let word = value[previous_boundary(value, offset)..offset]
        .chars()
        .next()
        .is_some_and(is_word_character);
    while offset > 0 {
        let previous = previous_boundary(value, offset);
        let previous_is_word = value[previous..offset]
            .chars()
            .next()
            .is_some_and(is_word_character);
        if previous_is_word != word {
            break;
        }
        offset = previous;
    }
    offset
}

fn next_word_boundary(value: &str, mut offset: usize) -> usize {
    if offset == value.len() {
        return offset;
    }
    let word = value[offset..]
        .chars()
        .next()
        .is_some_and(is_word_character);
    while offset < value.len() {
        let next = next_boundary(value, offset);
        if value[offset..next]
            .chars()
            .next()
            .is_some_and(is_word_character)
            != word
        {
            break;
        }
        offset = next;
    }
    if word {
        while offset < value.len() {
            let next = next_boundary(value, offset);
            if !value[offset..next]
                .chars()
                .next()
                .is_some_and(char::is_whitespace)
            {
                break;
            }
            offset = next;
        }
    }
    offset
}

/// Single-line plugin input with the same core editing shortcuts as Wiremann's
/// search fields.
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
        let key_focus_handle = focus_handle.clone();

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
            .key_context("TextBox")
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
                if !key_focus_handle.is_focused(window) {
                    return;
                }
                let (_handled, changed) =
                    key_state.update(cx, |state, cx| state.update_from_key(event, cx));
                if changed {
                    let value = key_state.read(cx).value.clone();
                    if let Some(handler) = &key_change {
                        handler(value, window, cx);
                    }
                }
                cx.stop_propagation();
            })
            .child(if value.is_empty() {
                self.placeholder
            } else {
                value
            })
    }
}
