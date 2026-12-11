use gpui::{AnyElement, Entity, IntoElement};

use crate::controller::{Controller, commands::CacherCommand};
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, group, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: &Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "artwork_lookup",
            "Artwork",
            "Choose whether artwork can be fetched for your music.",
            0,
            vec![
                toggle_row(
                    "fetch_artwork",
                    "Fetch artwork online",
                    "Look up artwork online when files do not contain embedded art.",
                    entity,
                    settings.toggle("fetch_artwork"),
                    theme,
                )
                .into_any_element(),
                action_row_with_click(
                    "clear_artwork_cache",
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
            ],
            settings,
            theme,
        )
        .into_any_element(),
    ]
}
