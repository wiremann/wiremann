use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{checkbox_row, group, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    vec![
        group(
            "library_sorting",
            "Sorting",
            "Keep your preferred sort order for each collection.",
            0,
            vec![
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
                    entity.clone(),
                    settings.toggle("scan_ogg"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_aac",
                    "AAC",
                    "Advanced Audio Coding",
                    entity.clone(),
                    settings.toggle("scan_aac"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_opus",
                    "Opus",
                    "Opus audio",
                    entity.clone(),
                    settings.toggle("scan_opus"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_aiff",
                    "AIFF",
                    "Audio Interchange File Format",
                    entity.clone(),
                    settings.toggle("scan_aiff"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "scan_mp2",
                    "MP2",
                    "MPEG-1 Layer II audio",
                    entity,
                    settings.toggle("scan_mp2"),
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
