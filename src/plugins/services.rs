use gpui::App;
use wiremann_plugin_api::{
    AlbumKey, AlbumSummary, ArtistKey, ArtistSummary, HostRequest, HostResponse, NotificationLevel,
    Page, PlaybackCommand, PlaybackSnapshot, PlaybackState, PlaylistKey, PlaylistSummary,
    PluginError, TrackKey, TrackMetadata, TrackSummary,
};

use crate::controller::{
    Controller,
    state::{AlbumId, AppState, ArtistId, PlaybackStatus, PlaylistId, TrackId},
};
use crate::{app::AppPaths, plugins::PluginManager, ui::components::toasts::ToastManagerHandle};

const MAX_PAGE_SIZE: usize = 100;
const MAX_PLAYLIST_NAME_LENGTH: usize = 128;
const MAX_STORAGE_KEY_LENGTH: usize = 128;
const MAX_STORAGE_VALUE_BYTES: u64 = 1_048_576;
const MAX_NOTIFICATION_CHARS: usize = 512;
static STORAGE_TEMP_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(super) fn dispatch_requests(
    manager: &super::PluginManager,
    controller: &Controller,
    cx: &mut App,
) {
    for envelope in manager.take_host_requests() {
        if !manager.is_generation_active(&envelope.plugin_id, envelope.generation) {
            let _ = envelope.reply.try_send(Err(PluginError::new(
                "plugin activation is no longer active",
            )));
            continue;
        }
        if is_storage_request(&envelope.request) {
            let Some(paths) = cx.try_global::<AppPaths>().cloned() else {
                let _ = envelope
                    .reply
                    .try_send(Err(PluginError::new("plugin storage is unavailable")));
                continue;
            };
            let plugin_id = envelope.plugin_id;
            let request = envelope.request;
            let reply = envelope.reply;
            cx.background_executor()
                .spawn(async move {
                    let result = handle_storage_request(&plugin_id, request, &paths);
                    let _ = reply.try_send(result);
                })
                .detach();
            continue;
        }
        let response = handle_request(
            envelope.request,
            &envelope.plugin_id,
            envelope.generation,
            controller,
            manager,
            cx,
        );
        let _ = envelope.reply.try_send(response);
    }
}

fn handle_request(
    request: HostRequest,
    plugin_id: &str,
    generation: u64,
    controller: &Controller,
    manager: &PluginManager,
    cx: &mut App,
) -> Result<HostResponse, PluginError> {
    match request {
        HostRequest::PlaybackSnapshot => Ok(HostResponse::Playback(playback_snapshot(
            &controller.state.read(cx),
        ))),
        HostRequest::Playback(command) => {
            execute_playback(command, controller, cx)?;
            Ok(HostResponse::Unit)
        }
        HostRequest::SearchTracks {
            query,
            offset,
            limit,
        } => {
            let state = controller.state.read(cx);
            let normalized = query.trim().to_lowercase();
            let tracks = sorted_track_ids(&state)
                .into_iter()
                .filter_map(|id| track_summary(&state, id))
                .filter(|track| {
                    normalized.is_empty()
                        || track.metadata.title.to_lowercase().contains(&normalized)
                        || track
                            .metadata
                            .artists
                            .iter()
                            .any(|artist| artist.to_lowercase().contains(&normalized))
                        || track
                            .metadata
                            .album
                            .as_ref()
                            .is_some_and(|album| album.to_lowercase().contains(&normalized))
                })
                .collect::<Vec<_>>();
            Ok(HostResponse::Tracks(page(tracks, offset, limit)))
        }
        HostRequest::ListTracks { offset, limit } => {
            let state = controller.state.read(cx);
            let tracks = sorted_track_ids(&state)
                .into_iter()
                .filter_map(|id| track_summary(&state, id))
                .collect();
            Ok(HostResponse::Tracks(page(tracks, offset, limit)))
        }
        HostRequest::ListAlbums { offset, limit } => {
            let state = controller.state.read(cx);
            let mut albums = state
                .library
                .albums
                .values()
                .map(|album| AlbumSummary {
                    key: AlbumKey(album.id.0),
                    name: album.name.to_string(),
                    artists: album
                        .artists
                        .iter()
                        .filter_map(|id| state.library.artists.get(id))
                        .map(|artist| artist.name.to_string())
                        .collect(),
                    duration: album.duration,
                    track_count: album.tracks.len(),
                })
                .collect::<Vec<_>>();
            albums.sort_by(|left, right| left.name.cmp(&right.name).then(left.key.cmp(&right.key)));
            Ok(HostResponse::Albums(page(albums, offset, limit)))
        }
        HostRequest::ListArtists { offset, limit } => {
            let state = controller.state.read(cx);
            let mut artists = state
                .library
                .artists
                .values()
                .map(|artist| ArtistSummary {
                    key: ArtistKey(artist.id.0),
                    name: artist.name.to_string(),
                    album_count: artist.albums.len(),
                    track_count: artist.tracks.len(),
                })
                .collect::<Vec<_>>();
            artists
                .sort_by(|left, right| left.name.cmp(&right.name).then(left.key.cmp(&right.key)));
            Ok(HostResponse::Artists(page(artists, offset, limit)))
        }
        HostRequest::ListPlaylists { offset, limit } => {
            let state = controller.state.read(cx);
            let mut playlists = state
                .library
                .playlists
                .values()
                .map(|playlist| PlaylistSummary {
                    key: PlaylistKey(*playlist.id.0.as_bytes()),
                    name: playlist.name.to_string(),
                    duration: playlist.duration,
                    track_count: playlist.tracks.len(),
                })
                .collect::<Vec<_>>();
            playlists
                .sort_by(|left, right| left.name.cmp(&right.name).then(left.key.cmp(&right.key)));
            Ok(HostResponse::Playlists(page(playlists, offset, limit)))
        }
        HostRequest::SetFavorite { track, favorite } => {
            let track = TrackId(track.0);
            let state = controller.state.read(cx);
            if !state.library.tracks.contains_key(&track) {
                return Err(PluginError::new("track was not found"));
            }
            if state.is_favorite(track) != favorite {
                controller.toggle_favorite(track, cx);
            }
            Ok(HostResponse::Unit)
        }
        HostRequest::CreatePlaylist { name, tracks } => {
            let name = validate_playlist_name(name)?;
            let tracks = resolve_tracks(tracks, controller, cx)?;
            let id = controller.create_playlist(name, tracks, cx);
            Ok(HostResponse::PlaylistKey(PlaylistKey(*id.0.as_bytes())))
        }
        HostRequest::AddToPlaylist { playlist, tracks } => {
            let playlist = PlaylistId(uuid::Uuid::from_bytes(playlist.0));
            let tracks = resolve_tracks(tracks, controller, cx)?;
            if controller
                .add_tracks_to_playlist(playlist, tracks, cx)
                .is_none()
            {
                return Err(PluginError::new("playlist was not found"));
            }
            Ok(HostResponse::Unit)
        }
        HostRequest::DeletePlaylist { playlist } => {
            let playlist = PlaylistId(uuid::Uuid::from_bytes(playlist.0));
            if !controller
                .state
                .read(cx)
                .library
                .playlists
                .contains_key(&playlist)
            {
                return Err(PluginError::new("playlist was not found"));
            }
            controller.delete_playlist(playlist, cx);
            Ok(HostResponse::Unit)
        }
        HostRequest::Notify { level, message } => {
            show_notification(level, message, cx)?;
            Ok(HostResponse::Unit)
        }
        HostRequest::RegisterCommand { id, label } => {
            manager.register_command(plugin_id, generation, id, label)?;
            Ok(HostResponse::Unit)
        }
        HostRequest::UnregisterCommand { id } => {
            manager.unregister_command(plugin_id, generation, &id)?;
            Ok(HostResponse::Unit)
        }
        HostRequest::StorageGet { .. }
        | HostRequest::StorageSet { .. }
        | HostRequest::StorageDelete { .. } => Err(PluginError::new(
            "plugin storage request was routed incorrectly",
        )),
    }
}

fn execute_playback(
    command: PlaybackCommand,
    controller: &Controller,
    cx: &mut App,
) -> Result<(), PluginError> {
    match command {
        PlaybackCommand::Play => controller.play(),
        PlaybackCommand::Pause => controller.pause(),
        PlaybackCommand::Stop => controller.stop(),
        PlaybackCommand::Next => controller.next(cx),
        PlaybackCommand::Previous => controller.prev(cx),
        PlaybackCommand::Seek(position) => {
            let duration = controller
                .state
                .read(cx)
                .playback
                .current
                .and_then(|id| controller.state.read(cx).library.tracks.get(&id))
                .map(|track| track.duration);
            let Some(duration) = duration else {
                return Err(PluginError::new("there is no current track to seek"));
            };
            controller.seek(position.min(duration));
        }
        PlaybackCommand::SetVolumePercent(volume) => {
            controller.set_volume(f32::from(volume.min(100)) / 100.0, cx);
        }
        PlaybackCommand::PlayTrack(track) => {
            let id = TrackId(track.0);
            if !controller.state.read(cx).library.tracks.contains_key(&id) {
                return Err(PluginError::new("track was not found"));
            }
            controller.load_track(id, cx);
        }
        PlaybackCommand::PlayAlbum(album) => {
            let id = AlbumId(album.0);
            if !controller.state.read(cx).library.albums.contains_key(&id) {
                return Err(PluginError::new("album was not found"));
            }
            controller.load_album(id, cx);
        }
        PlaybackCommand::PlayArtist(artist) => {
            let id = ArtistId(artist.0);
            if !controller.state.read(cx).library.artists.contains_key(&id) {
                return Err(PluginError::new("artist was not found"));
            }
            controller.load_artist(id, cx);
        }
        PlaybackCommand::PlayPlaylist(playlist) => {
            let id = PlaylistId(uuid::Uuid::from_bytes(playlist.0));
            if !controller
                .state
                .read(cx)
                .library
                .playlists
                .contains_key(&id)
            {
                return Err(PluginError::new("playlist was not found"));
            }
            controller.load_playlist(id, cx);
        }
        PlaybackCommand::EnqueueTracks(tracks) => {
            let tracks = resolve_tracks(tracks, controller, cx)?;
            controller.enqueue_tracks(tracks, cx);
        }
        PlaybackCommand::ClearQueue => controller.clear_queue(cx),
        PlaybackCommand::SetShuffle(enabled) => {
            if controller.state.read(cx).playback.shuffling != enabled {
                controller.set_shuffle(cx);
            }
        }
        PlaybackCommand::SetRepeat(enabled) => {
            if controller.state.read(cx).playback.repeat != enabled {
                controller.set_repeat(cx);
            }
        }
    }
    Ok(())
}

fn playback_snapshot(state: &AppState) -> PlaybackSnapshot {
    let queue = state
        .queue
        .order
        .iter()
        .filter_map(|index| state.queue.tracks.get(*index))
        .filter_map(|id| track_metadata(state, *id))
        .collect();
    PlaybackSnapshot {
        state: playback_state(state.playback.status),
        current_track: state
            .playback
            .current
            .and_then(|id| track_metadata(state, id)),
        position: state.playback.position,
        volume_percent: (state.playback.volume.clamp(0.0, 1.0) * 100.0).round() as u8,
        repeat: state.playback.repeat,
        shuffle: state.playback.shuffling,
        queue,
        queue_index: (!state.queue.tracks.is_empty()).then_some(state.playback.current_index),
    }
}

fn playback_state(state: PlaybackStatus) -> PlaybackState {
    match state {
        PlaybackStatus::Playing => PlaybackState::Playing,
        PlaybackStatus::Paused => PlaybackState::Paused,
        PlaybackStatus::Stopped => PlaybackState::Stopped,
    }
}

fn track_metadata(state: &AppState, id: TrackId) -> Option<TrackMetadata> {
    let track = state.library.tracks.get(&id)?;
    Some(TrackMetadata {
        key: TrackKey(id.0),
        title: track.title.to_string(),
        artists: track
            .artists
            .iter()
            .filter_map(|artist| state.library.artists.get(artist))
            .map(|artist| artist.name.to_string())
            .collect(),
        album: state
            .library
            .albums
            .get(&track.album)
            .map(|album| album.name.to_string()),
        duration: track.duration,
    })
}

fn track_summary(state: &AppState, id: TrackId) -> Option<TrackSummary> {
    Some(TrackSummary {
        metadata: track_metadata(state, id)?,
        favorite: state.is_favorite(id),
    })
}

fn sorted_track_ids(state: &AppState) -> Vec<TrackId> {
    let mut ids = state.library.tracks.keys().copied().collect::<Vec<_>>();
    ids.sort_by(|left, right| {
        let left_title = state
            .library
            .tracks
            .get(left)
            .map(|track| track.title.as_ref())
            .unwrap_or_default();
        let right_title = state
            .library
            .tracks
            .get(right)
            .map(|track| track.title.as_ref())
            .unwrap_or_default();
        left_title.cmp(right_title).then(left.0.cmp(&right.0))
    });
    ids
}

fn page<T>(items: Vec<T>, offset: usize, limit: usize) -> Page<T> {
    let total = items.len();
    let limit = limit.clamp(1, MAX_PAGE_SIZE);
    Page {
        items: items.into_iter().skip(offset).take(limit).collect(),
        offset,
        total,
    }
}

fn resolve_tracks(
    tracks: Vec<TrackKey>,
    controller: &Controller,
    cx: &App,
) -> Result<Vec<TrackId>, PluginError> {
    let state = controller.state.read(cx);
    let mut resolved = Vec::with_capacity(tracks.len());
    for key in tracks {
        let id = TrackId(key.0);
        if !state.library.tracks.contains_key(&id) {
            return Err(PluginError::new("one or more tracks were not found"));
        }
        resolved.push(id);
    }
    Ok(resolved)
}

fn validate_playlist_name(name: String) -> Result<String, PluginError> {
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > MAX_PLAYLIST_NAME_LENGTH {
        return Err(PluginError::new(format!(
            "playlist name must contain 1 to {MAX_PLAYLIST_NAME_LENGTH} characters"
        )));
    }
    Ok(name)
}

fn is_storage_request(request: &HostRequest) -> bool {
    matches!(
        request,
        HostRequest::StorageGet { .. }
            | HostRequest::StorageSet { .. }
            | HostRequest::StorageDelete { .. }
    )
}

fn handle_storage_request(
    plugin_id: &str,
    request: HostRequest,
    paths: &AppPaths,
) -> Result<HostResponse, PluginError> {
    let directory = paths.data.join("plugin-data").join(plugin_id);
    match request {
        HostRequest::StorageGet { key } => {
            let path = storage_path(&directory, &key)?;
            match std::fs::metadata(&path) {
                Ok(metadata) if metadata.len() > MAX_STORAGE_VALUE_BYTES => Err(PluginError::new(
                    "stored plugin value exceeds the 1 MiB limit",
                )),
                Ok(_) => std::fs::read(path)
                    .map(|value| HostResponse::StorageValue(Some(value)))
                    .map_err(|error| {
                        PluginError::new(format!("could not read plugin setting: {error}"))
                    }),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(HostResponse::StorageValue(None))
                }
                Err(error) => Err(PluginError::new(format!(
                    "could not inspect plugin setting: {error}"
                ))),
            }
        }
        HostRequest::StorageSet { key, value } => {
            if value.len() as u64 > MAX_STORAGE_VALUE_BYTES {
                return Err(PluginError::new("plugin setting exceeds the 1 MiB limit"));
            }
            let path = storage_path(&directory, &key)?;
            std::fs::create_dir_all(&directory).map_err(|error| {
                PluginError::new(format!("could not create plugin data directory: {error}"))
            })?;
            let temporary = directory.join(format!(
                ".{key}.{}.{}.tmp",
                std::process::id(),
                STORAGE_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            let write_result = (|| {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temporary)?;
                file.write_all(&value)?;
                file.sync_all()?;
                std::fs::rename(&temporary, &path)
            })();
            if let Err(error) = write_result {
                let _ = std::fs::remove_file(temporary);
                return Err(PluginError::new(format!(
                    "could not save plugin setting: {error}"
                )));
            }
            Ok(HostResponse::Unit)
        }
        HostRequest::StorageDelete { key } => {
            let path = storage_path(&directory, &key)?;
            match std::fs::remove_file(path) {
                Ok(()) => Ok(HostResponse::Unit),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(HostResponse::Unit)
                }
                Err(error) => Err(PluginError::new(format!(
                    "could not delete plugin setting: {error}"
                ))),
            }
        }
        _ => Err(PluginError::new("invalid plugin storage request")),
    }
}

fn storage_path(directory: &std::path::Path, key: &str) -> Result<std::path::PathBuf, PluginError> {
    if key.is_empty()
        || key.len() > MAX_STORAGE_KEY_LENGTH
        || key == "."
        || key == ".."
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(PluginError::new(
            "plugin setting key must use up to 128 ASCII letters, digits, dot, dash or underscore",
        ));
    }
    Ok(directory.join(format!("{key}.bin")))
}

fn show_notification(
    level: NotificationLevel,
    message: String,
    cx: &mut App,
) -> Result<(), PluginError> {
    let message = message
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_NOTIFICATION_CHARS)
        .collect::<String>();
    if message.is_empty() {
        return Err(PluginError::new("notification message cannot be empty"));
    }
    let handle = cx
        .try_global::<ToastManagerHandle>()
        .cloned()
        .ok_or_else(|| PluginError::new("Wiremann notification UI is unavailable"))?;
    handle.0.update(cx, |manager, cx| match level {
        NotificationLevel::Info | NotificationLevel::Warning => manager.info(message, cx),
        NotificationLevel::Success => manager.success(message, cx),
        NotificationLevel::Error => manager.error(message, cx),
    });
    Ok(())
}
