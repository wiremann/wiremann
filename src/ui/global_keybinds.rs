use std::time::Duration;

use gpui::{App, Global, KeyBinding, actions};

use crate::{
    app::layout::PlayerPanelTab,
    controller::{Controller, state::PlaybackStatus},
    settings::{KeyboardBindingsStore, SettingsStore},
    ui::{
        components::Page,
        pages::{library::LibraryRoutes, player::PlayerPageHandle},
    },
};

actions!(
    player,
    [
        PlayPause,
        Next,
        Prev,
        Shuffle,
        Repeat,
        SeekBack,
        SeekForward,
        Stop,
        VolumeUp,
        VolumeDown,
        Mute,
        Favorite,
        ToggleLyrics,
        ToggleQueue
    ]
);
actions!(pages, [CycleNext, CyclePrev, Library, Player, Playlists]);
actions!(help, [ToggleKeybinds]);

#[derive(Default)]
pub struct ShortcutRecording(pub bool);

impl Global for ShortcutRecording {}

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("play_pause", "Play / Pause"),
    ("stop_playback", "Stop playback"),
    ("next_track", "Next track"),
    ("previous_track", "Previous track"),
    ("seek_forward", "Seek forward"),
    ("seek_back", "Seek back"),
    ("volume_up", "Increase volume"),
    ("volume_down", "Decrease volume"),
    ("mute", "Mute / Unmute"),
    ("toggle_shuffle", "Toggle shuffle"),
    ("toggle_repeat", "Toggle repeat"),
    ("favorite", "Toggle favorite"),
    ("show_library", "Show Library"),
    ("show_player", "Show Player"),
    ("show_playlists", "Show Playlists"),
    ("toggle_lyrics", "Toggle lyrics panel"),
    ("toggle_queue", "Toggle queue panel"),
];

pub fn register_keybinds(cx: &mut App) {
    // Player actions
    cx.on_action(play_pause);
    cx.on_action(next);
    cx.on_action(prev);
    cx.on_action(shuffle);
    cx.on_action(repeat);
    cx.on_action(seek_forward);
    cx.on_action(seek_back);
    cx.on_action(stop);
    cx.on_action(volume_up);
    cx.on_action(volume_down);
    cx.on_action(mute);
    cx.on_action(favorite);
    cx.on_action(toggle_lyrics);
    cx.on_action(toggle_queue);

    // Page actions
    cx.on_action(cycle_next);
    cx.on_action(cycle_prev);
    cx.on_action(library);
    cx.on_action(player);
    cx.on_action(playlists);

    // Keybinds overlay toggle
    cx.on_action(toggle_keybinds);

    rebuild_keybindings(cx);
}

pub fn rebuild_keybindings(cx: &mut App) {
    cx.clear_key_bindings();
    if cx.default_global::<ShortcutRecording>().0 {
        return;
    }

    cx.bind_keys([KeyBinding::new("?", ToggleKeybinds, None)]);

    let platform = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.bind_keys([
        KeyBinding::new(&format!("{platform}-tab"), CycleNext, None),
        KeyBinding::new(&format!("{platform}-shift-tab"), CyclePrev, None),
    ]);

    let overrides = cx
        .global::<KeyboardBindingsStore>()
        .settings
        .binding_overrides
        .clone();
    for (id, _) in SHORTCUTS {
        let bindings = overrides
            .get(*id)
            .cloned()
            .unwrap_or_else(|| default_bindings(id));
        for binding in bindings {
            bind_shortcut(cx, id, &binding);
        }
    }
}

pub fn set_shortcut_recording(recording: bool, cx: &mut App) {
    cx.default_global::<ShortcutRecording>().0 = recording;
    rebuild_keybindings(cx);
}

pub fn default_bindings(id: &str) -> Vec<String> {
    let platform = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    match id {
        "play_pause" => vec!["space".to_string(), "k".to_string()],
        "stop_playback" => vec!["shift-space".to_string()],
        "next_track" => vec![format!("{platform}-right")],
        "previous_track" => vec![format!("{platform}-left")],
        "seek_forward" => vec!["right".to_string()],
        "seek_back" => vec!["left".to_string()],
        "volume_up" => vec![format!("{platform}-up")],
        "volume_down" => vec![format!("{platform}-down")],
        "mute" => vec!["m".to_string()],
        "toggle_shuffle" => vec!["shift-s".to_string()],
        "toggle_repeat" => vec!["shift-r".to_string()],
        "favorite" => vec!["f".to_string()],
        "show_library" => vec![format!("{platform}-1")],
        "show_player" => vec![format!("{platform}-2")],
        "show_playlists" => vec![format!("{platform}-3")],
        "toggle_lyrics" => vec!["l".to_string()],
        "toggle_queue" => vec!["q".to_string()],
        _ => Vec::new(),
    }
}

fn bind_shortcut(cx: &mut App, id: &str, binding: &str) {
    let keybinding = match id {
        "play_pause" => KeyBinding::new(binding, PlayPause, None),
        "stop_playback" => KeyBinding::new(binding, Stop, None),
        "next_track" => KeyBinding::new(binding, Next, None),
        "previous_track" => KeyBinding::new(binding, Prev, None),
        "seek_forward" => KeyBinding::new(binding, SeekForward, None),
        "seek_back" => KeyBinding::new(binding, SeekBack, None),
        "volume_up" => KeyBinding::new(binding, VolumeUp, None),
        "volume_down" => KeyBinding::new(binding, VolumeDown, None),
        "mute" => KeyBinding::new(binding, Mute, None),
        "toggle_shuffle" => KeyBinding::new(binding, Shuffle, None),
        "toggle_repeat" => KeyBinding::new(binding, Repeat, None),
        "favorite" => KeyBinding::new(binding, Favorite, None),
        "show_library" => KeyBinding::new(binding, Library, None),
        "show_player" => KeyBinding::new(binding, Player, None),
        "show_playlists" => KeyBinding::new(binding, Playlists, None),
        "toggle_lyrics" => KeyBinding::new(binding, ToggleLyrics, None),
        "toggle_queue" => KeyBinding::new(binding, ToggleQueue, None),
        _ => return,
    };
    cx.bind_keys([keybinding]);
}

fn play_pause(_: &PlayPause, cx: &mut App) {
    let controller = cx.global::<Controller>();
    let status = controller.state.read(cx).playback.status;

    if status == PlaybackStatus::Paused || status == PlaybackStatus::Stopped {
        controller.play();
    } else {
        controller.pause();
    }
}

fn next(_: &Next, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    controller.next(cx);
}

fn prev(_: &Prev, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    controller.prev(cx);
}

fn shuffle(_: &Shuffle, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    controller.set_shuffle(cx);
}

fn repeat(_: &Repeat, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    controller.set_repeat(cx);
}

fn seek_forward(_: &SeekForward, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    let current = controller.state.read(cx).playback.position;
    let seconds = cx
        .global::<SettingsStore>()
        .settings
        .playback
        .seek_amount_seconds;
    controller.seek(current.saturating_add(Duration::from_secs(u64::from(seconds))));
}

fn seek_back(_: &SeekBack, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    let current = controller.state.read(cx).playback.position;
    let seconds = cx
        .global::<SettingsStore>()
        .settings
        .playback
        .seek_amount_seconds;
    controller.seek(current.saturating_sub(Duration::from_secs(u64::from(seconds))));
}

fn stop(_: &Stop, cx: &mut App) {
    cx.global::<Controller>().stop();
}

fn volume_up(_: &VolumeUp, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    let playback = controller.state.read(cx).playback.clone();
    if playback.mute {
        controller.set_mute(cx);
    }
    let volume = playback.volume;
    controller.set_volume((volume + 0.05).min(1.0), cx);
}

fn volume_down(_: &VolumeDown, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    let volume = controller.state.read(cx).playback.volume;
    controller.set_volume((volume - 0.05).max(0.0), cx);
}

fn mute(_: &Mute, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    controller.set_mute(cx);
}

fn favorite(_: &Favorite, cx: &mut App) {
    let controller = cx.global::<Controller>().clone();
    if let Some(track_id) = controller.state.read(cx).playback.current {
        controller.toggle_favorite(track_id, cx);
    }
}

fn toggle_lyrics(_: &ToggleLyrics, cx: &mut App) {
    *cx.global_mut::<Page>() = Page::Player;
    if let Some(player) = cx.try_global::<PlayerPageHandle>().cloned() {
        player.0.update(cx, |player, cx| {
            player.toggle_panel(PlayerPanelTab::Lyrics, cx);
        });
    }
}

fn toggle_queue(_: &ToggleQueue, cx: &mut App) {
    *cx.global_mut::<Page>() = Page::Player;
    if let Some(player) = cx.try_global::<PlayerPageHandle>().cloned() {
        player.0.update(cx, |player, cx| {
            player.toggle_panel(PlayerPanelTab::Queue, cx);
        });
    }
}

fn cycle_next(_: &CycleNext, cx: &mut App) {
    let current = *cx.global::<Page>();

    let next = match current {
        Page::Library => Page::Player,
        Page::Player => Page::Library,
    };

    *cx.global_mut::<Page>() = next;
}

fn cycle_prev(_: &CyclePrev, cx: &mut App) {
    let current = *cx.global::<Page>();

    let prev = match current {
        Page::Library => Page::Player,
        Page::Player => Page::Library,
    };

    *cx.global_mut::<Page>() = prev;
}

fn library(_: &Library, cx: &mut App) {
    *cx.global_mut::<Page>() = Page::Library;
    *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Home;
}

fn player(_: &Player, cx: &mut App) {
    *cx.global_mut::<Page>() = Page::Player;
}

fn playlists(_: &Playlists, cx: &mut App) {
    *cx.global_mut::<Page>() = Page::Library;
    *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Playlists;
}

fn toggle_keybinds(_: &ToggleKeybinds, cx: &mut App) {
    use crate::ui::components::keybinds_overlay::KeybindsOverlayHandle;

    let handle = cx.try_global::<KeybindsOverlayHandle>().cloned();
    if let Some(handle) = handle {
        handle.0.update(cx, |overlay, cx| overlay.toggle(cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_catalog_defaults_are_valid_and_unique() {
        let mut ids = std::collections::BTreeSet::new();
        for (id, _) in SHORTCUTS {
            assert!(ids.insert(*id), "duplicate shortcut id: {id}");
            let bindings = default_bindings(id);
            assert!(!bindings.is_empty(), "missing default binding for {id}");
            for binding in bindings {
                assert!(
                    gpui::Keystroke::parse(&binding).is_ok(),
                    "invalid default binding {binding:?} for {id}"
                );
            }
        }
    }
}
