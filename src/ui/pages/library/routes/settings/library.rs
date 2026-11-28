use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row, checkbox_row, group, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "library_folders",
            "Library folders",
            "Choose folders and supported audio formats.",
            0,
            vec![
                action_row(
                    "manage_library_folders",
                    "Music folders",
                    "Folder management is not connected yet.",
                    "Manage folders",
                    false,
                    theme,
                )
                .into_any_element(),
                toggle_row(
                    "remember_sorting",
                    "Remember sorting choices",
                    "Keep your preferred sort order for each collection.",
                    entity.clone(),
                    settings.toggle("remember_sorting"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "library_file_types",
            "Scan file types",
            "Choose which formats the library scanner recognizes.",
            1,
            vec![
                checkbox_row(
                    "scan_mp3",
                    "MP3",
                    "MPEG audio",
                    entity.clone(),
                    settings.toggle("scan_mp3"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_flac",
                    "FLAC",
                    "Free Lossless Audio Codec",
                    entity.clone(),
                    settings.toggle("scan_flac"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_wav",
                    "WAV",
                    "Waveform audio",
                    entity.clone(),
                    settings.toggle("scan_wav"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_m4a",
                    "M4A",
                    "MPEG-4 audio",
                    entity.clone(),
                    settings.toggle("scan_m4a"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_ogg",
                    "OGG",
                    "Ogg Vorbis",
                    entity,
                    settings.toggle("scan_ogg"),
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
