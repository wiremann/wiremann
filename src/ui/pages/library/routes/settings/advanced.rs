use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row, dropdown_row, group, string_options},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "advanced_performance",
            "Performance",
            "Set the memory budget used by image caching.",
            0,
            vec![
                dropdown_row(
                    "image_cache",
                    "Image cache capacity",
                    "Default capacity: 256 MB.",
                    &string_options(["64 MB", "128 MB", "256 MB", "512 MB", "1 GB"]),
                    entity.clone(),
                    settings.dropdown("image_cache"),
                    settings.open_dropdown == Some("image_cache"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "advanced_diagnostics",
            "Diagnostics",
            "Open local application information.",
            1,
            vec![
                action_row(
                    "open_logs_folder",
                    "Application logs",
                    "Opening the logs folder is not connected yet.",
                    "Open logs folder",
                    false,
                    theme,
                )
                .into_any_element(),
                action_row(
                    "show_storage_location",
                    "Storage location",
                    "Showing the storage path is not connected yet.",
                    "Show storage location",
                    false,
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "advanced_cache",
            "Cache management",
            "These actions are visual placeholders.",
            2,
            vec![
                action_row(
                    "advanced_clear_artwork_cache",
                    "Artwork cache",
                    "Cache clearing is not connected yet.",
                    "Clear artwork cache",
                    true,
                    theme,
                )
                .into_any_element(),
                action_row(
                    "advanced_clear_lyrics_cache",
                    "Lyrics cache",
                    "Cache clearing is not connected yet.",
                    "Clear lyrics cache",
                    true,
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
