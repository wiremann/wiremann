use gpui::{AnyElement, Entity, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder};

use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, group, search_input, shortcut_row},
};

const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("play_pause", "Play / Pause", "Space"),
    ("stop_playback", "Stop playback", "Shift + Space"),
    ("next_track", "Next track", "Ctrl + Right"),
    ("previous_track", "Previous track", "Ctrl + Left"),
    ("seek_forward", "Seek forward", "Right"),
    ("seek_back", "Seek back", "Left"),
    ("volume_up", "Increase volume", "Ctrl + Up"),
    ("volume_down", "Decrease volume", "Ctrl + Down"),
    ("mute", "Mute / Unmute", "M"),
    ("toggle_shuffle", "Toggle shuffle", "Shift + S"),
    ("toggle_repeat", "Toggle repeat", "Shift + R"),
    ("favorite", "Toggle favorite", "F"),
    ("show_library", "Show Library", "Ctrl + 1"),
    ("show_player", "Show Player", "Ctrl + 2"),
    ("show_playlists", "Show Playlists", "Ctrl + 3"),
    ("search_library", "Search library", "Ctrl + F"),
    ("toggle_lyrics", "Toggle lyrics panel", "L"),
    ("toggle_queue", "Toggle queue panel", "Q"),
];

pub(super) fn render(
    settings: &SettingsSection,
    entity: Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let query = settings.search.to_lowercase();
    let filtered = SHORTCUTS
        .iter()
        .filter(|(_, action, _)| action.to_lowercase().contains(&query))
        .map(|&(id, action, default_binding)| {
            let bindings = current_bindings(settings, id, default_binding);
            let conflict = SHORTCUTS
                .iter()
                .filter(|(other_id, _, _)| *other_id != id)
                .find_map(|(other_id, other_action, other_default)| {
                    let other_bindings = current_bindings(settings, other_id, other_default);
                    other_bindings.into_iter().find_map(|other_binding| {
                        bindings
                            .iter()
                            .any(|binding| {
                                normalize_binding(binding) == normalize_binding(&other_binding)
                            })
                            .then(|| format!("{other_action} ({other_binding})"))
                    })
                });

            shortcut_row(
                id,
                action,
                bindings,
                conflict,
                entity.clone(),
                settings.recording_shortcut == Some(id),
                settings.recording_focus.clone(),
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
            "Restore default shortcut bindings.",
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
                        .child("Captured shortcuts are saved, but application remapping is not enabled yet."),
                )
            })
            .into_any_element(),
    ];

    if !query.is_empty()
        && !SHORTCUTS
            .iter()
            .any(|(_, action, _)| action.to_lowercase().contains(&query))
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

fn current_bindings(settings: &SettingsSection, id: &str, default_binding: &str) -> Vec<String> {
    settings
        .preferences
        .keyboard
        .binding_overrides
        .get(id)
        .cloned()
        .unwrap_or_else(|| vec![default_binding.to_string()])
}

fn normalize_binding(binding: &str) -> String {
    binding
        .split(['-', '+'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_default_and_recorded_binding_formats_for_conflict_checks() {
        assert_eq!(
            normalize_binding("Ctrl + Shift + Space"),
            normalize_binding("ctrl-shift-space")
        );
        assert_eq!(normalize_binding("Cmd + 1"), normalize_binding("cmd-1"));
    }
}
