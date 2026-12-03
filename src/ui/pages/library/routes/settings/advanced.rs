use gpui::{AnyElement, Entity, IntoElement};

use crate::app::{AppPaths, open_folder};
use crate::controller::{Controller, commands::CacherCommand};
use crate::settings::{AdvancedSettings, IMAGE_CACHE_ITEM_CAPACITIES};
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, dropdown_row, group},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let image_cache_options = (0..IMAGE_CACHE_ITEM_CAPACITIES.len())
        .map(|index| AdvancedSettings::image_cache_capacity_label(index).to_string())
        .collect::<Vec<_>>();

    vec![
        group(
            "advanced_performance",
            "Performance",
            "Choose how many image thumbnails stay in memory.",
            0,
            vec![
                dropdown_row(
                    "image_cache",
                    "Image cache capacity",
                    "Image sizes vary, so each range shows the minimum-to-maximum possible memory use.",
                    &image_cache_options,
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
                action_row_with_click(
                    "open_logs_folder",
                    "Application logs",
                    "View local application logs.",
                    "Open logs folder",
                    false,
                    theme,
                    |_, _, cx| {
                        let paths = cx.global::<AppPaths>();
                        if let Err(error) = open_folder(&paths.state.join("logs")) {
                            tracing::error!(%error, "failed to open application logs folder");
                        }
                    },
                )
                .into_any_element(),
                action_row_with_click(
                    "show_storage_location",
                    "Storage location",
                    "Open the folder containing application data.",
                    "Open storage location",
                    false,
                    theme,
                    |_, _, cx| {
                        let paths = cx.global::<AppPaths>();
                        if let Err(error) = open_folder(&paths.data) {
                            tracing::error!(%error, "failed to open application storage folder");
                        }
                    },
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
