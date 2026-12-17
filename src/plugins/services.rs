use gpui::App;
use wiremann_plugin_api::{
    AlbumKey, AlbumSummary, ArtistKey, ArtistSummary, HostRequest, HostResponse, Page,
    PlaybackCommand, PlaybackSnapshot, PlaybackState, PlaylistKey, PlaylistSummary, PluginError,
    TrackKey, TrackMetadata, TrackSummary,
};

use crate::controller::{
    Controller,
    state::{AlbumId, AppState, ArtistId, PlaybackStatus, PlaylistId, TrackId},
};

const MAX_PAGE_SIZE: usize = 100;
const MAX_PLAYLIST_NAME_LENGTH: usize = 128;

pub(super) fn dispatch_requests(
    manager: &super::PluginManager,
    controller: &Controller,
    cx: &mut App,
) {
    for envelope in manager.take_host_requests() {
        let response = if manager.is_generation_active(&envelope.plugin_id, envelope.generation) {
            handle_request(envelope.request, controller, cx)
        } else {
            Err(PluginError::new("plugin activation is no longer active"))
        };
        let _ = envelope.reply.try_send(response);
    }
}

fn handle_request(
    request: HostRequest,
    controller: &Controller,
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
        request => Err(PluginError::new(format!(
            "plugin request is not supported yet: {}",
            request_name(&request)
        ))),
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

fn request_name(request: &HostRequest) -> &'static str {
    match request {
        HostRequest::StorageGet { .. }
        | HostRequest::StorageSet { .. }
        | HostRequest::StorageDelete { .. } => "plugin storage",
        HostRequest::Notify { .. } => "notifications",
        HostRequest::RegisterCommand { .. } | HostRequest::UnregisterCommand { .. } => "commands",
        HostRequest::PlaybackSnapshot
        | HostRequest::Playback(_)
        | HostRequest::SearchTracks { .. }
        | HostRequest::ListTracks { .. }
        | HostRequest::ListAlbums { .. }
        | HostRequest::ListArtists { .. }
        | HostRequest::ListPlaylists { .. }
        | HostRequest::SetFavorite { .. }
        | HostRequest::CreatePlaylist { .. }
        | HostRequest::AddToPlaylist { .. }
        | HostRequest::DeletePlaylist { .. } => "known service",
    }
}
