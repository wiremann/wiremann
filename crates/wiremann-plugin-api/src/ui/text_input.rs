use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Element, ElementId, Entity, FocusHandle, GlobalElementId,
    InspectorElementId, InteractiveElement, IntoElement, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Rgba, SharedString,
    Style, Styled, Task, TextColor, TextRun, WeakEntity, Window, div, fill, point, px, relative,
    size,
};

use super::PluginTheme;
use super::animation::{MotionExt, interactive_transition};

gpui::actions!(plugin_text_input, [Paste]);

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

pub fn register_text_input_keybindings(cx: &mut App) {
    let binding = if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    };
    cx.bind_keys([KeyBinding::new(binding, Paste, Some("TextBox"))]);
}

const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(1000);
const CARET_TYPING_PAUSE: Duration = Duration::from_millis(400);
const CARET_FADE_TICK: Duration = Duration::from_millis(24);
const CARET_MIN_OPACITY: f32 = 0.08;

/// Minimal single-line text input state for plugin-owned views.
pub struct PluginTextInputState {
    value: SharedString,
    selection: Range<usize>,
    selection_reversed: bool,
    is_selecting: bool,
    focus_handle: FocusHandle,
    last_layout: Option<gpui::ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_offset: Pixels,
    caret_opacity: f32,
    last_activity: Instant,
    blink_running: bool,
    blink_task: Task<()>,
    on_change: Option<ChangeHandler>,
}

impl PluginTextInputState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            value: SharedString::default(),
            selection: 0..0,
            selection_reversed: false,
            is_selecting: false,
            focus_handle: cx.focus_handle(),
            last_layout: None,
            last_bounds: None,
            scroll_offset: px(0.0),
            caret_opacity: 1.0,
            last_activity: Instant::now(),
            blink_running: false,
            blink_task: Task::ready(()),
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
        self.note_activity(cx);
        cx.notify();
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        self.note_activity(cx);
        cx.notify();
    }

    fn note_activity(&mut self, cx: &mut Context<Self>) {
        self.last_activity = Instant::now();
        if (self.caret_opacity - 1.0).abs() > f32::EPSILON {
            self.caret_opacity = 1.0;
            cx.notify();
        }
    }

    fn caret_opacity_at(&self, now: Instant) -> f32 {
        let elapsed = now.duration_since(self.last_activity);
        if elapsed < CARET_TYPING_PAUSE {
            return 1.0;
        }
        let phase = elapsed.saturating_sub(CARET_TYPING_PAUSE).as_secs_f32()
            / CARET_BLINK_INTERVAL.as_secs_f32();
        CARET_MIN_OPACITY
            + (1.0 - CARET_MIN_OPACITY) * (0.5 + 0.5 * (std::f32::consts::TAU * phase).cos())
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(line)) = (&self.last_bounds, &self.last_layout) else {
            return 0;
        };
        line.closest_index_for_x(position.x - bounds.left() + self.scroll_offset)
            .min(self.value.len())
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        self.note_activity(cx);
        self.is_selecting = true;
        let index = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(index);
        } else {
            self.selection = index..index;
            self.selection_reversed = false;
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position));
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent) {
        self.is_selecting = false;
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
        password: bool,
    ) -> (bool, bool) {
        self.note_activity(cx);
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let before = self.value.clone();
        if (modifiers.control || modifiers.platform) && key == "v" {
            return (false, false);
        }
        let word_modifier =
            (modifiers.control || modifiers.platform) && !event.prefer_character_input;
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
            "a" if word_modifier => {
                self.selection = 0..self.value.len();
                self.selection_reversed = false;
            }
            "c" if word_modifier => {
                if has_selection && !password {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.value[self.selection.clone()].to_string(),
                    ));
                }
            }
            "x" if word_modifier => {
                if has_selection && !password {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.value[self.selection.clone()].to_string(),
                    ));
                    self.replace_selection("");
                }
            }
            _ => {}
        }
        let handled = matches!(
            key,
            "left" | "right" | "home" | "end" | "backspace" | "delete"
        ) || (word_modifier && matches!(key, "a" | "c" | "x"));
        let changed = self.value != before;
        if handled {
            cx.notify();
        }
        (handled, changed)
    }

    fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return false;
        };
        let changed = self.replace_selection(&text);
        if changed {
            cx.notify();
        }
        changed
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
    password: bool,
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
            password: false,
            on_change: None,
        }
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    #[must_use]
    pub fn password(mut self) -> Self {
        self.password = true;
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
        let selection = state.read(cx).selection.clone();
        let cursor = state.read(cx).cursor();
        let caret_opacity = state.read(cx).caret_opacity;
        let current_scroll_offset = state.read(cx).scroll_offset;
        let last_bounds = state.read(cx).last_bounds;
        let focus_handle = state.read(cx).focus_handle.clone();
        let is_focused = focus_handle.is_focused(window);
        if is_focused {
            let should_start_blink = state.update(cx, |state, _| {
                if state.blink_running {
                    false
                } else {
                    state.blink_running = true;
                    state.last_activity = Instant::now();
                    state.blink_task = Task::ready(());
                    true
                }
            });
            if should_start_blink {
                let state_weak = state.downgrade();
                let task = window.spawn(cx, async move |async_cx| {
                    loop {
                        async_cx.background_executor().timer(CARET_FADE_TICK).await;
                        let keep_blinking = async_cx
                            .update(|window, cx| {
                                state_weak
                                    .update(cx, |state, cx| {
                                        if !state.focus_handle.is_focused(window) {
                                            state.blink_running = false;
                                            state.caret_opacity = 1.0;
                                            cx.notify();
                                            return false;
                                        }
                                        let opacity = state.caret_opacity_at(Instant::now());
                                        if (opacity - state.caret_opacity).abs() >= 0.01 {
                                            state.caret_opacity = opacity;
                                            cx.notify();
                                        }
                                        true
                                    })
                                    .unwrap_or(false)
                            })
                            .unwrap_or(false);
                        if !keep_blinking {
                            break;
                        }
                    }
                });
                state.update(cx, |state, _| state.blink_task = task);
            }
        }
        let key_state = state.downgrade();
        let paste_state = key_state.clone();
        let key_change = on_change;
        let paste_change = key_change.clone();
        let theme = self.theme;
        let password = self.password;
        let key_focus_handle = focus_handle.clone();
        let paste_focus_handle = focus_handle.clone();
        let mouse_focus_handle = focus_handle.clone();
        let display_text = if value.is_empty() {
            self.placeholder.clone()
        } else if password {
            "*".repeat(value.len()).into()
        } else {
            value.clone()
        };
        let text_style = window.text_style();
        let run = TextRun {
            len: display_text.len(),
            font: text_style.font(),
            color: TextColor::from(if value.is_empty() {
                theme.input_placeholder
            } else {
                theme.input_text
            }),
            background_color: None,
            underline: None,
            strikethrough: None,
            letter_spacing: None,
        };
        let shaped_line = window.text_system().shape_line(
            display_text.clone(),
            text_style.font_size.to_pixels(window.rem_size()),
            &[run],
            None,
        );
        let text_caret_x = shaped_line.x_for_index(cursor.min(display_text.len()));
        let scroll_offset = if let Some(bounds) = last_bounds {
            let mut offset = current_scroll_offset;
            let right_edge = offset + bounds.size.width - px(2.0);
            if text_caret_x < offset {
                offset = text_caret_x;
            } else if text_caret_x > right_edge {
                offset = text_caret_x - bounds.size.width + px(2.0);
            }
            if offset < px(0.0) { px(0.0) } else { offset }
        } else {
            px(0.0)
        };
        state.update(cx, |state, cx| {
            if state.scroll_offset != scroll_offset {
                state.scroll_offset = scroll_offset;
                cx.notify();
            }
        });

        div()
            .id(self.id.clone())
            .font_family(theme.font_family)
            .w_full()
            .h(px(44.0))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_lg()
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
            .hover(|style| style.bg(theme.surface_hover))
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&state, |state, event, window, cx| {
                    state.on_mouse_down(event, window, cx);
                }),
            )
            .on_mouse_move(window.listener_for(&state, |state, event, _, cx| {
                state.on_mouse_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&state, |state, event, _, _| state.on_mouse_up(event)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                window.listener_for(&state, |state, event, _, _| state.on_mouse_up(event)),
            )
            .on_mouse_down_out(move |_, window, _| {
                if mouse_focus_handle.is_focused(window) {
                    window.blur();
                }
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    if key_focus_handle.is_focused(window) {
                        window.blur();
                        cx.stop_propagation();
                        return;
                    }
                }
                if !key_focus_handle.is_focused(window) {
                    return;
                }
                let Ok((handled, changed, value)) = key_state.update(cx, |state, cx| {
                    let (handled, changed) = state.update_from_key(event, cx, password);
                    (handled, changed, state.value.clone())
                }) else {
                    return;
                };
                if changed {
                    if let Some(handler) = &key_change {
                        handler(value, window, cx);
                    }
                }
                let modifiers = event.keystroke.modifiers;
                let is_paste_shortcut =
                    event.keystroke.key == "v" && (modifiers.control || modifiers.platform);
                if handled || (password && !is_paste_shortcut) {
                    cx.stop_propagation();
                }
            })
            .on_action(move |_: &Paste, window, cx| {
                if !paste_focus_handle.is_focused(window) {
                    return;
                }
                let Ok((changed, value)) = paste_state.update(cx, |state, cx| {
                    let changed = state.paste_from_clipboard(cx);
                    (changed, state.value.clone())
                }) else {
                    return;
                };
                if changed && let Some(handler) = &paste_change {
                    handler(value, window, cx);
                }
                cx.stop_propagation();
            })
            .motion(format!("plugin_text_box_{}", self.id))
            .transition(interactive_transition())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(24.0))
                    .overflow_hidden()
                    .child(PluginTextInputContent {
                        state: state.downgrade(),
                        display_text,
                        selection,
                        cursor,
                        scroll_offset,
                        focused: is_focused,
                        caret_opacity,
                        text_color: if value.is_empty() {
                            theme.input_placeholder
                        } else {
                            theme.input_text
                        },
                        caret_color: theme.input_caret,
                        selection_color: theme.input_selection,
                    }),
            )
    }
}

struct PluginTextInputContent {
    state: WeakEntity<PluginTextInputState>,
    display_text: SharedString,
    selection: Range<usize>,
    cursor: usize,
    scroll_offset: Pixels,
    focused: bool,
    caret_opacity: f32,
    text_color: Rgba,
    caret_color: Rgba,
    selection_color: Rgba,
}

struct PluginTextInputContentPrepaint {
    line: gpui::ShapedLine,
    selection: Option<gpui::PaintQuad>,
    caret: Option<gpui::PaintQuad>,
}

impl IntoElement for PluginTextInputContent {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for PluginTextInputContent {
    type RequestLayoutState = ();
    type PrepaintState = PluginTextInputContentPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        let style = window.text_style();
        let run = TextRun {
            len: self.display_text.len(),
            font: style.font(),
            color: TextColor::from(self.text_color),
            background_color: None,
            underline: None,
            strikethrough: None,
            letter_spacing: None,
        };
        let line = window.text_system().shape_line(
            self.display_text.clone(),
            style.font_size.to_pixels(window.rem_size()),
            &[run],
            None,
        );
        let selection = (!self.selection.is_empty()).then(|| {
            fill(
                Bounds::from_corners(
                    point(
                        bounds.left() + line.x_for_index(self.selection.start) - self.scroll_offset,
                        bounds.top(),
                    ),
                    point(
                        bounds.left() + line.x_for_index(self.selection.end) - self.scroll_offset,
                        bounds.bottom(),
                    ),
                ),
                Rgba {
                    a: self.selection_color.a.max(0.3),
                    ..self.selection_color
                },
            )
        });
        let caret = (self.focused && self.selection.is_empty()).then(|| {
            let x = line.x_for_index(self.cursor.min(self.display_text.len()));
            fill(
                Bounds::new(
                    point(bounds.left() + x - self.scroll_offset, bounds.top()),
                    size(px(1.5), bounds.size.height),
                ),
                Rgba {
                    a: self.caret_color.a * self.caret_opacity,
                    ..self.caret_color
                },
            )
        });
        PluginTextInputContentPrepaint {
            line,
            selection,
            caret,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        let line = prepaint.line.clone();
        line.paint(
            point(bounds.origin.x - self.scroll_offset, bounds.origin.y),
            window.line_height(),
            window,
            cx,
        )
        .unwrap();
        if let Some(caret) = prepaint.caret.take() {
            window.paint_quad(caret);
        }
        let _ = self.state.update(cx, |state, _| {
            state.last_bounds = Some(bounds);
            state.last_layout = Some(line);
            state.scroll_offset = self.scroll_offset;
        });
    }
}
