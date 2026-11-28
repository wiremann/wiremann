use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row, group, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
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
                    "Online artwork lookup is a visual placeholder.",
                    entity,
                    settings.toggle("fetch_artwork"),
                    theme,
                )
                .into_any_element(),
                action_row(
                    "clear_artwork_cache",
                    "Artwork cache",
                    "Cache clearing is not connected yet.",
                    "Clear artwork cache",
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
