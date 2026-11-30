use gpui::{AnyElement, Entity, IntoElement};

use crate::controller::{Controller, commands::CacherCommand};
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row, action_row_with_click, dropdown_row, group, string_options},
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
            "Remove cached online and local artwork or lyrics.",
            2,
            vec![
                action_row_with_click(
                    "advanced_clear_artwork_cache",
                    "Artwork cache",
                    "Remove cached artwork images stored on this device.",
                    "Clear artwork cache",
                    true,
                    theme,
                    |_, _, cx| {
                        if let Err(error) = cx
                            .global::<Controller>()
                            .cacher_tx
                            .send(CacherCommand::ClearArtworkCache)
                        {
                            tracing::error!(%error, "failed to queue artwork cache clear");
                        }
                    },
                )
                .into_any_element(),
                action_row_with_click(
                    "advanced_clear_lyrics_cache",
                    "Lyrics cache",
                    "Remove downloaded lyrics stored on this device.",
                    "Clear lyrics cache",
                    true,
                    theme,
                    |_, _, cx| {
                        if let Err(error) = cx
                            .global::<Controller>()
                            .cacher_tx
                            .send(CacherCommand::ClearLyricsCache)
                        {
                            tracing::error!(%error, "failed to queue lyrics cache clear");
                        }
                    },
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
    ]
}
