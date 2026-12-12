use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Bounds, Context, Element, ElementId, Entity, GlobalElementId, InspectorElementId,
    InteractiveElement, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Rgba, SharedString, Style, Styled,
    Task, TextColor, TextRun, Window, div, fill, point, px, relative, size,
};

use crate::ui::animations::snappy_interaction_transition;
use crate::ui::components::icons::Icons;
use wgpui_motion::prelude::MotionExt;

const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(1000);
const CARET_TYPING_PAUSE: Duration = Duration::from_millis(400);
const CARET_FADE_TICK: Duration = Duration::from_millis(24);
const CARET_MIN_OPACITY: f32 = 0.08;

#[derive(Clone, Copy)]
pub struct TextBoxColors {
    pub surface: Rgba,
    pub border: Rgba,
    pub focused_border: Rgba,
    pub text: Rgba,
    pub placeholder: Rgba,
    pub caret: Rgba,
    pub selection: Rgba,
}

type ChangeHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

pub struct TextBoxState {
    content: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    is_selecting: bool,
    focus_handle: gpui::FocusHandle,
    last_layout: Option<gpui::ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_offset: Pixels,
    caret_opacity: f32,
    last_activity: Instant,
    blink_running: bool,
    blink_task: Task<()>,
    on_change: Option<ChangeHandler>,
}

impl TextBoxState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            content: "".into(),
            selected_range: 0..0,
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
        &self.content
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = value.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.note_activity(cx);
        cx.notify();
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        self.note_activity(cx);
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

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        previous_boundary(&self.content, offset)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        next_boundary(&self.content, offset)
    }

    fn previous_word_boundary(&self, offset: usize) -> usize {
        previous_word_boundary(&self.content, offset)
    }

    fn next_word_boundary(&self, offset: usize) -> usize {
        next_word_boundary(&self.content, offset)
    }

    fn replace_selection(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        let value = value.replace(['\r', '\n'], " ");
        let range = self.selected_range.clone();
        let content = format!(
            "{}{}{}",
            &self.content[..range.start],
            value,
            &self.content[range.end..]
        );
        let changed = content != self.content.as_ref();
        let cursor = range.start + value.len();
        self.content = content.into();
        self.selected_range = cursor..cursor;
        self.selection_reversed = false;
        cx.notify();
        changed
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (&self.last_bounds, &self.last_layout) else {
            return 0;
        };
        line.closest_index_for_x(position.x - bounds.left() + self.scroll_offset)
            .min(self.content.len())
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
            self.select_to(index, cx);
        } else {
            self.move_to(index, cx);
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let index = self.index_for_mouse_position(event.position);
            self.select_to(index, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        self.note_activity(cx);
        let original_content = self.content.clone();
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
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
                let changed = self.replace_selection(text, cx);
                return (true, changed);
            }
        }

        let word_modifier =
            (modifiers.control || modifiers.platform) && !event.prefer_character_input;
        let cursor = self.cursor_offset();
        let has_selection = !self.selected_range.is_empty();

        match key {
            "left" => {
                let target = if has_selection && !modifiers.shift {
                    self.selected_range.start
                } else if word_modifier {
                    self.previous_word_boundary(cursor)
                } else {
                    self.previous_boundary(cursor)
                };
                if modifiers.shift {
                    self.select_to(target, cx);
                } else {
                    self.move_to(target, cx);
                }
            }
            "right" => {
                let target = if has_selection && !modifiers.shift {
                    self.selected_range.end
                } else if word_modifier {
                    self.next_word_boundary(cursor)
                } else {
                    self.next_boundary(cursor)
                };
                if modifiers.shift {
                    self.select_to(target, cx);
                } else {
                    self.move_to(target, cx);
                }
            }
            "home" => {
                if modifiers.shift {
                    self.select_to(0, cx);
                } else {
                    self.move_to(0, cx);
                }
            }
            "end" => {
                let end = self.content.len();
                if modifiers.shift {
                    self.select_to(end, cx);
                } else {
                    self.move_to(end, cx);
                }
            }
            "backspace" | "delete" => {
                if has_selection {
                    self.replace_selection("", cx);
                } else {
                    let range = if key == "backspace" {
                        let start = if word_modifier {
                            self.previous_word_boundary(cursor)
                        } else {
                            self.previous_boundary(cursor)
                        };
                        start..cursor
                    } else {
                        let end = if word_modifier {
                            self.next_word_boundary(cursor)
                        } else {
                            self.next_boundary(cursor)
                        };
                        cursor..end
                    };
                    self.selected_range = range;
                    self.replace_selection("", cx);
                }
            }
            "a" if word_modifier => {
                self.selected_range = 0..self.content.len();
                self.selection_reversed = false;
                cx.notify();
            }
            "c" if word_modifier => {
                if has_selection {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.content[self.selected_range.clone()].to_string(),
                    ));
                }
            }
            "x" if word_modifier => {
                if has_selection {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        self.content[self.selected_range.clone()].to_string(),
                    ));
                    self.replace_selection("", cx);
                }
            }
            "v" if word_modifier => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace_selection(&text, cx);
                }
            }
            _ => {}
        }

        let handled = matches!(
            key,
            "left" | "right" | "home" | "end" | "backspace" | "delete"
        ) || (word_modifier && matches!(key, "a" | "c" | "x" | "v"));
        let changed = self.content != original_content;
        let _ = window;
        (handled, changed)
    }
}

fn previous_boundary(content: &str, offset: usize) -> usize {
    content[..offset]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

fn next_boundary(content: &str, offset: usize) -> usize {
    content[offset..]
        .chars()
        .next()
        .map_or(content.len(), |character| offset + character.len_utf8())
}

fn previous_word_boundary(content: &str, mut offset: usize) -> usize {
    while offset > 0 {
        let previous = previous_boundary(content, offset);
        if !content[previous..offset]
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

    let word = content[previous_boundary(content, offset)..offset]
        .chars()
        .next()
        .is_some_and(is_word_character);
    while offset > 0 {
        let previous = previous_boundary(content, offset);
        let previous_is_word = content[previous..offset]
            .chars()
            .next()
            .is_some_and(is_word_character);
        if previous_is_word != word || (!word && previous_is_word) {
            break;
        }
        offset = previous;
    }
    offset
}

fn next_word_boundary(content: &str, mut offset: usize) -> usize {
    if offset == content.len() {
        return offset;
    }
    let word = content[offset..]
        .chars()
        .next()
        .is_some_and(is_word_character);
    while offset < content.len() {
        let next = next_boundary(content, offset);
        let next_is_word = content[offset..next]
            .chars()
            .next()
            .is_some_and(is_word_character);
        if next_is_word != word {
            break;
        }
        offset = next;
    }
    if word {
        while offset < content.len() {
            let next = next_boundary(content, offset);
            if !content[offset..next]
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

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[derive(IntoElement)]
pub struct TextBox {
    state: Entity<TextBoxState>,
    id: SharedString,
    placeholder: SharedString,
    icon: Option<Icons>,
    colors: TextBoxColors,
    on_change: Option<ChangeHandler>,
}

impl TextBox {
    pub fn new<T: Into<SharedString>>(
        state: &Entity<TextBoxState>,
        id: T,
        colors: TextBoxColors,
    ) -> Self {
        Self {
            state: state.clone(),
            id: id.into(),
            placeholder: "".into(),
            icon: None,
            colors,
            on_change: None,
        }
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    #[must_use]
    pub fn icon(mut self, icon: Icons) -> Self {
        self.icon = Some(icon);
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

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on_change = self.on_change.clone();
        let state = self.state.clone();
        state.update(cx, |state, _| state.on_change = on_change);
        let content = state.read(cx).content.clone();
        let selected_range = state.read(cx).selected_range.clone();
        let cursor_offset = state.read(cx).cursor_offset();
        let caret_opacity = state.read(cx).caret_opacity;
        let last_bounds = state.read(cx).last_bounds;
        let current_scroll_offset = state.read(cx).scroll_offset;
        let focus_handle = state.read(cx).focus_handle.clone();
        let focused = focus_handle.is_focused(window);
        let display_text = if content.is_empty() {
            self.placeholder.clone()
        } else {
            content.clone()
        };
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let run = TextRun {
            len: display_text.len(),
            font: text_style.font(),
            color: TextColor::from(if content.is_empty() {
                self.colors.placeholder
            } else {
                self.colors.text
            }),
            background_color: None,
            underline: None,
            strikethrough: None,
            letter_spacing: None,
        };
        let shaped_line =
            window
                .text_system()
                .shape_line(display_text.clone(), font_size, &[run], None);
        let text_caret_x = shaped_line.x_for_index(cursor_offset.min(display_text.len()));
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
        if focused {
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
                let state_weak = self.state.downgrade();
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
        let state_for_key = self.state.clone();
        let change_handler = self.on_change.clone();
        let focus_handle_for_events = focus_handle.clone();

        let field = div()
            .id(self.id.clone())
            .relative()
            .w_full()
            .h(px(44.0))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(if focused {
                Rgba {
                    a: self.colors.focused_border.a.max(0.65),
                    ..self.colors.focused_border
                }
            } else {
                self.colors.border
            })
            .bg(self.colors.surface)
            .cursor_text()
            .track_focus(&focus_handle)
            .key_context("TextBox")
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&self.state, |state, event, window, cx| {
                    state.on_mouse_down(event, window, cx);
                }),
            )
            .on_mouse_move(
                window.listener_for(&self.state, |state, event, window, cx| {
                    state.on_mouse_move(event, window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&self.state, |state, event, window, cx| {
                    state.on_mouse_up(event, window, cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                window.listener_for(&self.state, |state, event, window, cx| {
                    state.on_mouse_up(event, window, cx);
                }),
            )
            .on_mouse_down_out(move |_, window, _| {
                if focus_handle_for_events.is_focused(window) {
                    window.blur();
                }
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    if focus_handle.is_focused(window) {
                        window.blur();
                    }
                    cx.stop_propagation();
                    return;
                }
                let before = state_for_key.read(cx).content.clone();
                let (handled, _) =
                    state_for_key.update(cx, |state, cx| state.on_key_down(event, window, cx));
                let changed = state_for_key.read(cx).content != before;
                if changed && let Some(handler) = &change_handler {
                    let value = state_for_key.read(cx).content.clone();
                    handler(value, window, cx);
                }
                if handled {
                    cx.stop_propagation();
                }
            });

        let mut field = field
            .motion(format!("text_box_{}", self.id))
            .transition(snappy_interaction_transition());

        if let Some(icon) = self.icon {
            field = field.child(
                icon.icon()
                    .size(px(16.0))
                    .text_color(self.colors.placeholder),
            );
        }

        field.child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(24.0))
                .overflow_hidden()
                .when(content.is_empty(), Styled::text_sm)
                .child(TextContent {
                    state: self.state,
                    display_text,
                    selection: selected_range,
                    scroll_offset,
                    cursor_offset,
                    focused,
                    caret_opacity,
                    color: if content.is_empty() {
                        self.colors.placeholder
                    } else {
                        self.colors.text
                    },
                    caret_color: self.colors.caret,
                    selection_color: self.colors.selection,
                }),
        )
    }
}

struct TextContent {
    state: Entity<TextBoxState>,
    display_text: SharedString,
    selection: Range<usize>,
    scroll_offset: Pixels,
    cursor_offset: usize,
    focused: bool,
    caret_opacity: f32,
    color: Rgba,
    caret_color: Rgba,
    selection_color: Rgba,
}

struct TextContentPrepaint {
    line: gpui::ShapedLine,
    selection: Option<gpui::PaintQuad>,
    caret: Option<gpui::PaintQuad>,
}

impl IntoElement for TextContent {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TextContent {
    type RequestLayoutState = ();
    type PrepaintState = TextContentPrepaint;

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
        _layout_state: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        let style = window.text_style();
        let run = TextRun {
            len: self.display_text.len(),
            font: style.font(),
            color: TextColor::from(self.color),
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
            let x = line.x_for_index(self.cursor_offset.min(self.display_text.len()));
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
        TextContentPrepaint {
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
        _layout_state: &mut Self::RequestLayoutState,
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
        self.state.update(cx, |state, _| {
            state.last_bounds = Some(bounds);
            state.last_layout = Some(line);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{next_boundary, next_word_boundary, previous_boundary, previous_word_boundary};

    #[test]
    fn character_boundaries_preserve_utf8() {
        let content = "café";
        assert_eq!(previous_boundary(content, content.len()), 3);
        assert_eq!(next_boundary(content, 3), 5);
    }

    #[test]
    fn word_boundaries_skip_spaces_and_unicode_words() {
        let content = "bright moon";
        assert_eq!(previous_word_boundary(content, 11), 7);
        assert_eq!(next_word_boundary(content, 0), 7);
    }
}
