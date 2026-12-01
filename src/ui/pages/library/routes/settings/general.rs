use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{dropdown_row, group, string_options, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "general_startup",
            "Startup",
            "Choose what opens when Wiremann launches.",
            0,
            vec![
                dropdown_row(
                    "startup_location",
                    "Open Wiremann to",
                    "Choose the first page shown at launch.",
                    &string_options(["Player", "Library Home"]),
                    entity.clone(),
                    settings.dropdown("startup_location"),
                    settings.open_dropdown == Some("startup_location"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "resume_playback",
                    "Resume playback on launch",
                    "Continue from where you left off.",
                    entity.clone(),
                    settings.toggle("resume_playback"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "general_window",
            "Window and layout",
            "Keep your workspace the way you left it.",
            1,
            vec![
                toggle_row(
                    "remember_window",
                    "Remember window size and position",
                    "Restore the last window dimensions and placement.",
                    entity.clone(),
                    settings.toggle("remember_window"),
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "remember_layout",
                    "Remember layout",
                    "Restore sidebar and panel layout.",
                    entity.clone(),
                    settings.toggle("remember_layout"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "general_integration",
            "System integration",
            "Control integration with your desktop environment.",
            2,
            vec![
                toggle_row(
                    "system_media",
                    "System media integration",
                    "Expose playback controls to system media controls.",
                    entity.clone(),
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
