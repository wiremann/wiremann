use gpui::{AnyElement, Entity, IntoElement};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row, checkbox_row, group, placeholder_note, slider_row, toggle_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    sync: f32,
    theme: &Theme,
) -> Vec<AnyElement> {
    let sync_label = format!("{sync:+.0} ms");
    vec![
        group(
            "lyrics_sources",
            "Online lyrics",
            "Choose whether lyrics can be looked up and which providers are preferred.",
            0,
            vec![
                toggle_row(
                    "fetch_lyrics",
                    "Fetch lyrics online",
                    "Online lookup is shown as a placeholder.",
                    entity.clone(),
                    settings.toggle("fetch_lyrics"),
                    theme,
                )
                .into_any_element(),
                placeholder_note("Provider priority", theme).into_any_element(),
                checkbox_row(
                    "provider_youly",
                    "1 · YouLY",
                    "Preferred lyrics provider.",
                    entity.clone(),
                    settings.toggle("provider_youly"),
                    theme,
                )
                .into_any_element(),
                checkbox_row(
                    "provider_lrclib",
                    "2 · LRCLIB",
                    "Secondary lyrics provider.",
                    entity.clone(),
                    settings.toggle("provider_lrclib"),
                    theme,
                )
                .into_any_element(),
            ],
            settings,
            theme,
        )
        .into_any_element(),
        group(
            "lyrics_timing",
            "Timing and cache",
            "Fine-tune lyric synchronization.",
            1,
            vec![
                slider_row(
                    "lyrics_sync",
                    "Sync adjustment",
                    "Shift displayed lyrics earlier or later.",
                    &settings.lyrics_sync,
                    sync_label,
                    theme,
                )
                .into_any_element(),
                action_row(
                    "clear_lyrics_cache",
                    "Lyrics cache",
                    "Cache clearing is not connected yet.",
                    "Clear lyrics cache",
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
