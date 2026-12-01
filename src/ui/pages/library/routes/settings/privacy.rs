use gpui::{AnyElement, Entity, IntoElement};

use crate::controller::Controller;
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, group, toggle_row},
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
                    "Enable online lyrics and artwork lookups.",
                    entity.clone(),
                    settings.toggle("online_lookups"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "listening_statistics",
                    "Collect listening statistics",
                    "Store play counts, listening time, and skips.",
                    entity.clone(),
                    settings.toggle("listening_statistics"),
                    theme,
                )
                .into_any_element(),
                action_row_with_click(
                    "clear_listening_history",
                    "Listening history",
                    "Delete all listening statistics stored on this device.",
                    "Clear listening history",
                    true,
                    theme,
                    |_, _, cx| {
                        let controller = cx.global::<Controller>().clone();
                        controller.clear_listening_history(cx);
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
