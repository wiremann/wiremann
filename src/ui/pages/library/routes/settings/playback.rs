use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{dropdown_row, group, string_options},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: &Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "playback_seeking",
            "Seeking",
            "Set how far playback moves when seeking.",
            0,
            vec![
                dropdown_row(
                    "seek_amount",
                    "Seek amount",
                    "Time skipped by each seek action.",
                    &string_options(["5 seconds", "10 seconds", "15 seconds", "30 seconds"]),
                    entity,
                    settings.dropdown("seek_amount"),
                    settings.open_dropdown == Some("seek_amount"),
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
