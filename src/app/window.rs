use gpui::{
    App, Bounds, Size, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowIcon,
    WindowKind, WindowOptions, px, size,
};

use super::layout::WindowGeometry;

pub fn build_window_options(
    app_icon: Option<WindowIcon>,
    cx: &mut App,
    remember_window: bool,
    stored_geometry: Option<WindowGeometry>,
) -> WindowOptions {
    let default_bounds = Bounds::centered(None, size(px(1280.0), px(760.0)), cx);
    let window_bounds = if remember_window {
        stored_geometry
            .and_then(|geometry| geometry.window_bounds(cx))
            .unwrap_or(WindowBounds::Windowed(default_bounds))
    } else {
        WindowBounds::Windowed(default_bounds)
    };

    WindowOptions {
        window_bounds: Some(window_bounds),
        app_id: Some(String::from("wiremann")),
        focus: true,
        titlebar: None,
        kind: WindowKind::Normal,
        is_resizable: true,
        window_decorations: Some(WindowDecorations::Client),
        window_min_size: Some(Size {
            width: px(460.0),
            height: px(717.0),
        }),
        app_icon,
        window_background: WindowBackgroundAppearance::Blurred,
        ..Default::default()
    }
}
