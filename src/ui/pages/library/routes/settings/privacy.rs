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
            "privacy_online",
            "Online services",
            "Control network requests and optional listening data.",
            0,
            vec![
                toggle_row(
                    "online_lookups",
                    "Allow online lookups",
                    "Master placeholder for online service requests.",
                    entity.clone(),
                    settings.toggle("online_lookups"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "listening_statistics",
                    "Collect listening statistics",
                    "Statistics collection is not connected yet.",
                    entity.clone(),
                    settings.toggle("listening_statistics"),
                    theme,
                )
                .into_any_element(),
                action_row(
                    "clear_listening_history",
                    "Listening history",
                    "History management is not connected yet.",
                    "Clear listening history",
                    true,
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "privacy_integration",
            "System integration",
            "Control integration with your desktop environment.",
            1,
            vec![
                toggle_row(
                    "system_media",
                    "System media integration",
                    "Expose playback controls to system media controls.",
                    entity,
                    settings.toggle("system_media"),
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
