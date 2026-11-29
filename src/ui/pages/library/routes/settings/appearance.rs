use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{dropdown_row, group, slider_row, string_options, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    text_size: f32,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "appearance_theme",
            "Theme",
            "The interface currently uses the dark theme.",
            0,
            vec![
                dropdown_row(
                    "theme",
                    "Color theme",
                    "The dark theme is currently available.",
                    &string_options(["Dark"]),
                    entity.clone(),
                    settings.dropdown("theme"),
                    settings.open_dropdown == Some("theme"),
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
