use crate::ui::{animations::page_transition, theme::Theme};
use gpui::{
    App, AppContext, Context, DragMoveEvent, Entity, EntityId, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render, RenderOnce,
    StatefulInteractiveElement, Styled, Window, div, px, rgba,
};
use wgpui_motion::prelude::MotionExt;

#[derive(Clone, Copy, PartialEq)]
pub enum ResizeSide {
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct ResizeDrag(EntityId);

impl Render for ResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

pub struct ResizeState {
    pub width: f32,
    min: f32,
    max: f32,
    side: ResizeSide,
    is_resizing: bool,
    motion_generation: u64,
    drag_start: Option<(Point<Pixels>, f32)>,
}

impl ResizeState {
    #[must_use]
    pub fn new(side: ResizeSide, width: f32, min: f32, max: f32) -> Self {
        Self {
            width,
            min,
            max,
            side,
            is_resizing: false,
            motion_generation: 0,
            drag_start: None,
        }
    }

    #[must_use]
    pub fn width(&self) -> f32 {
        self.width
    }

    #[must_use]
    pub fn is_resizing(&self) -> bool {
        self.is_resizing
    }

    #[must_use]
    pub fn motion_generation(&self) -> u64 {
        self.motion_generation
    }

    fn update_from_drag(
        &mut self,
        start_position: Point<Pixels>,
        start_width: f32,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.width = resized_width(
            self.side,
            start_width,
            start_position.x.to_f64() as f32,
            position.x.to_f64() as f32,
            self.min,
            self.max,
        );
        cx.notify();
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        self.drag_start = None;
        if self.is_resizing {
            self.is_resizing = false;
            cx.notify();
        }
    }
}

fn resized_width(
    side: ResizeSide,
    start_width: f32,
    start_x: f32,
    current_x: f32,
    min: f32,
    max: f32,
) -> f32 {
    let delta = current_x - start_x;
    let direction = match side {
        ResizeSide::Left => 1.0,
        ResizeSide::Right => -1.0,
    };
    (start_width + direction * delta).clamp(min, max)
}

#[derive(IntoElement)]
pub struct ResizeHandle {
    state: Entity<ResizeState>,
}

impl ResizeHandle {
    #[must_use]
    pub fn new(state: &Entity<ResizeState>) -> Self {
        Self {
            state: state.clone(),
        }
    }
}

impl RenderOnce for ResizeHandle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let entity_id = self.state.entity_id();
        let state_for_drag = self.state.clone();
        let state_for_mouse_down = self.state.clone();
        let state_for_mouse_up = self.state.clone();
        let state_for_mouse_up_out = self.state.clone();
        let theme = cx.global::<Theme>();
        let hover_bg = theme.resize_handle_bg_hover;

        div()
            .id(("resize_handle", entity_id))
            .w(px(6.0))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(0x00000000))
            .child(
                div()
                    .id("resize_handle_inner")
                    .w(px(1.0))
                    .h_full()
                    .bg(theme.resize_handle_indicator),
            )
            .opacity(0.55)
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                let position = event.position;
                state_for_mouse_down.update(cx, |state, _| {
                    state.drag_start = Some((position, state.width));
                });
            })
            .on_drag(ResizeDrag(entity_id), move |drag, _, _, cx| {
                state_for_drag.update(cx, |state, cx| {
                    state.is_resizing = true;
                    state.motion_generation = state.motion_generation.wrapping_add(1);
                    cx.notify();
                });
                cx.new(|_| *drag)
            })
            .on_drag_move(window.listener_for(
                &self.state,
                move |state, e: &DragMoveEvent<ResizeDrag>, _, cx| match e.drag(cx) {
                    ResizeDrag(id) => {
                        if *id != entity_id {
                            return;
                        }
                        if let Some((start_position, start_width)) = state.drag_start {
                            state.update_from_drag(
                                start_position,
                                start_width,
                                e.event.position,
                                cx,
                            );
                        }
                    }
                },
            ))
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                state_for_mouse_up.update(cx, ResizeState::finish_drag);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                state_for_mouse_up_out.update(cx, ResizeState::finish_drag);
            })
            .motion(("resize_handle", entity_id))
            .transition(page_transition())
            .while_hovered(move |style| style.bg(hover_bg).opacity(1.0))
    }
}
