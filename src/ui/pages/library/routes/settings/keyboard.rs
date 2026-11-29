use gpui::{AnyElement, Entity, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, group, search_input, shortcut_row},
};

const SHORTCUTS: &[(&str, &str, &str, bool)] = &[
    ("play_pause", "Play / Pause", "Space", false),
    ("stop_playback", "Stop playback", "Shift + Space", false),
    ("next_track", "Next track", "Ctrl + Right", false),
    ("previous_track", "Previous track", "Ctrl + Left", false),
    ("seek_forward", "Seek forward 5 seconds", "Right", false),
    ("seek_back", "Seek back 5 seconds", "Left", false),
    ("volume_up", "Increase volume", "Ctrl + Up", false),
    ("volume_down", "Decrease volume", "Ctrl + Down", false),
    ("mute", "Mute / Unmute", "M", false),
    ("toggle_shuffle", "Toggle shuffle", "Shift + S", false),
    ("toggle_repeat", "Toggle repeat", "Shift + R", false),
    ("favorite", "Toggle favorite", "F", false),
    ("show_library", "Show Library", "Ctrl + 1", false),
    ("show_player", "Show Player", "Ctrl + 2", false),
    ("show_playlists", "Show Playlists", "Ctrl + 3", false),
    ("search_library", "Search library", "Ctrl + F", true),
    ("toggle_lyrics", "Toggle lyrics panel", "L", false),
    ("toggle_queue", "Toggle queue panel", "Q", false),
];

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let query = settings.search.to_lowercase();
    let filtered = SHORTCUTS
        .iter()
        .filter(|(_, action, _, _)| action.to_lowercase().contains(&query))
        .map(|&(id, action, default_binding, conflict)| {
            let binding = settings
                .preferences
                .keyboard
                .binding_overrides
                .get(id)
                .map(|bindings| bindings.join(", "))
                .unwrap_or_else(|| default_binding.to_string());
            shortcut_row(
                id,
                action,
                binding,
                conflict,
                entity.clone(),
                settings.recording_shortcut == Some(id),
                theme,
            )
            .into_any_element()
        })
        .collect::<Vec<_>>();

    let mut rows = vec![
        search_input(entity.clone(), &settings.search, theme).into_any_element(),
        action_row_with_click(
            "restore_shortcut_defaults",
            "Shortcut bindings",
            "Restore the displayed placeholder bindings.",
            "Restore defaults",
            false,
            theme,
            {
                let entity = entity.clone();
                move |_, _, cx| {
                    entity.update(cx, |settings, cx| {
                        settings.preferences.keyboard.binding_overrides.clear();
                        settings.persist_preferences(cx);
                        cx.notify();
                    });
                }
            },
        )
        .into_any_element(),
        div()
            .w_full()
            .pt_2()
            .flex()
            .flex_col()
            .children(filtered)
            .when(query.is_empty(), |this| {
                this.child(
                    div()
                        .py_2()
                        .text_xs()
                        .text_color(theme.settings_muted)
                        .child("Shortcuts are placeholders; recording does not remap keys."),
                )
            })
            .into_any_element(),
    ];

    if !query.is_empty()
        && !SHORTCUTS
            .iter()
            .any(|(_, action, _, _)| action.to_lowercase().contains(&query))
    {
        rows.push(
            div()
                .py_4()
                .text_sm()
                .text_color(theme.settings_muted)
                .child("No shortcuts found.")
                .into_any_element(),
        );
    }

    vec![
        group(
            "keyboard_shortcuts",
            "Shortcuts",
            "Search and review the current bindings.",
            0,
            rows,
            settings,
            theme,
        )
        .into_any_element(),
    ]
}
