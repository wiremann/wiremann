use gpui::{AnyElement, Entity, IntoElement};

use crate::controller::{Controller, commands::CacherCommand};
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{
        action_row_with_click, checkbox_row, group, placeholder_note, slider_row, toggle_row,
    },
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
                    "Look up lyrics when no cached lyrics are available.",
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
                action_row_with_click(
                    "clear_lyrics_cache",
                    "Lyrics cache",
                    "Remove downloaded lyrics stored on this device.",
                    "Clear lyrics cache",
                    true,
                    theme,
                    |_, _, cx| {
                        if let Err(error) = cx
                            .global::<Controller>()
                            .cacher_tx
                            .send(CacherCommand::ClearLyricsCache)
                        {
                            tracing::error!(%error, "failed to queue lyrics cache clear");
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
