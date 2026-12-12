use gpui::{AnyElement, Entity, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder};

use crate::ui::global_keybinds::{self, SHORTCUTS};
use crate::ui::pages::library::routes::search::SearchMatcher;
use crate::ui::theme::Theme;

use super::{
    SettingsSection,
    components::{action_row_with_click, group, search_input, shortcut_row},
};

pub(super) fn render(
    settings: &SettingsSection,
    entity: &Entity<SettingsSection>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let query = settings.search.trim();
    let mut matcher = SearchMatcher::new(query);
    let matching_shortcuts = SHORTCUTS
        .iter()
        .filter(|(_, action)| matcher.matches(action))
        .collect::<Vec<_>>();
    let no_matching_shortcuts = matching_shortcuts.is_empty();
    let filtered = matching_shortcuts
        .into_iter()
        .map(|&(id, action)| {
            let bindings = current_bindings(settings, id);
            let conflict = SHORTCUTS
                .iter()
                .filter(|(other_id, _)| *other_id != id)
                .find_map(|(other_id, other_action)| {
                    let other_bindings = current_bindings(settings, other_id);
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
                &bindings,
                conflict.as_deref(),
                entity,
                settings.recording_shortcut == Some(id),
                &settings.recording_focus,
                theme,
            )
            .into_any_element()
        })
        .collect::<Vec<_>>();

    let mut rows = vec![
        search_input(entity.clone(), settings.search_input.clone(), theme).into_any_element(),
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
                    let stopped_recording = entity.update(cx, |settings, cx| {
                        settings.preferences.keyboard.binding_overrides.clear();
                        let stopped_recording = settings.recording_shortcut.take().is_some();
                        settings.persist_keybindings(cx);
                        cx.notify();
                        stopped_recording
                    });
                    if stopped_recording {
                        global_keybinds::set_shortcut_recording(false, cx);
                    } else {
                        global_keybinds::rebuild_keybindings(cx);
                    }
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
                        .child(
                            "Click a binding to record a replacement. Changes apply immediately.",
                        ),
                )
            })
            .into_any_element(),
    ];

    if !query.is_empty() && no_matching_shortcuts {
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

fn current_bindings(settings: &SettingsSection, id: &str) -> Vec<String> {
    settings
        .preferences
        .keyboard
        .binding_overrides
        .get(id)
        .cloned()
        .unwrap_or_else(|| global_keybinds::default_bindings(id))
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
