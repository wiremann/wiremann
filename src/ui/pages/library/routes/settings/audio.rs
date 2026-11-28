use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{dropdown_row, group},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "audio_output",
            "Output",
            "Select an audio output device.",
            0,
            vec![
                dropdown_row(
                    "output_device",
                    "Output device",
                    "Device selection is a visual placeholder.",
                    &[
                        "System Default",
                        "Built-in Speakers",
                        "USB Audio Device",
                        "Bluetooth Headphones",
                    ],
                    entity,
                    settings.dropdown("output_device"),
                    settings.open_dropdown == Some("output_device"),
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
