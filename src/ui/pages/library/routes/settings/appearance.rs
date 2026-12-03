use gpui::{
    AnyElement, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div,
};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{group, setting_row, slider_row, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    text_size: f32,
    active_theme_name: &str,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "appearance_theme",
            "Theme",
            "Choose a theme for the interface.",
            0,
            vec![
                setting_row(
                    "active_theme",
                    "Active theme",
                    active_theme_name,
                    div()
                        .id("open_theme_manager")
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.settings_border)
                        .bg(theme.settings_dropdown_control_bg)
                        .text_sm()
                        .text_color(theme.settings_text)
                        .hover(|this| this.bg(theme.settings_control_bg_hover))
                        .cursor_pointer()
                        .on_click(|_, _, cx| {
                            crate::ui::pages::theme_manager::open_theme_manager(cx);
                        })
                        .child("Manage themes"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "album_art_colors",
                    "Use album art colours in Player background",
                    "Tint the player background using the current artwork.",
                    entity.clone(),
                    settings.toggle("album_art_colors"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "appearance_accessibility",
            "Accessibility",
            "Adjust readability and motion.",
            1,
            vec![
                slider_row(
                    "text_size",
                    "Text size",
                    "Adjust interface text size.",
                    &settings.text_size,
                    format!("{text_size:.0}%"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "reduce_motion",
                    "Reduce motion",
                    "Reduce non-essential movement and transitions.",
                    entity.clone(),
                    settings.toggle("reduce_motion"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
    ]
}
