use crate::{
    controller::Controller,
    plugins::{PluginEventPublisher, PluginManager},
    ui::{
        res_handler::{Event, ResHandler},
        wiremann::Wiremann,
    },
};
use gpui::{App, Entity};
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wiremann_plugin_api::{
    PlaybackState, PlaylistKey, PlaylistSummary, PluginEvent, TrackKey, TrackMetadata,
};

const MAX_IMAGE_EVENTS_PER_TICK: usize = 8;

pub fn spawn_event_loop(
    cx: &mut App,
    controller: Controller,
    arc_res: Arc<Entity<ResHandler>>,
    plugin_manager: Arc<PluginManager>,
) {
    let plugin_events = plugin_manager.publisher();
    cx.spawn(async move |cx| {
        let mut last_pos_request = Instant::now();
        let mut last_track_ended_request = Instant::now();
        let mut last_plugin_progress = Instant::now();
        let mut last_plugin_snapshot = Instant::now();
        let mut last_library_revision = None;
        let mut last_queue = None;
        let mut last_favorites = None;

        loop {
            cx.update(|cx| plugin_manager.dispatch_host_requests(&controller, cx));

            while let Ok(e) = controller.audio_rx.try_recv() {
                match &e {
                    crate::controller::events::AudioEvent::TrackLoaded(track_id, _) => {
                        let metadata = cx.update(|cx| {
                            let state = controller.state.read(cx);
                            track_metadata(&state, *track_id)
                        });
                        if let Some(track) = metadata {
                            let _ = plugin_events.publish(PluginEvent::TrackChanged { track });
                        }
                    }
                    crate::controller::events::AudioEvent::PlaybackStatus(status) => {
                        let state = match status {
                            crate::controller::state::PlaybackStatus::Playing => {
                                PlaybackState::Playing
                            }
                            crate::controller::state::PlaybackStatus::Paused => {
                                PlaybackState::Paused
                            }
                            crate::controller::state::PlaybackStatus::Stopped => {
                                PlaybackState::Stopped
                            }
                        };
                        let _ = plugin_events.publish(PluginEvent::PlaybackStateChanged { state });
                    }
                    _ => {}
                }
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::Audio(e));
                });
            }

            if last_plugin_progress.elapsed() >= Duration::from_secs(1) {
                let progress = cx.update(|cx| {
                    let state = controller.state.read(cx);
                    if state.playback.status != crate::controller::state::PlaybackStatus::Playing {
                        return None;
                    }
                    state.playback.current.and_then(|track_id| {
                        Some((
                            track_metadata(&state, track_id)?,
                            state.playback.position,
                            SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs(),
                        ))
                    })
                });
                if let Some((track, position, observed_at_unix_seconds)) = progress {
                    let _ = plugin_events.publish(PluginEvent::PlaybackProgress {
                        track,
                        position,
                        observed_at_unix_seconds,
                    });
                }
                last_plugin_progress = Instant::now();
            }

            while let Ok(e) = controller.scanner_rx.try_recv() {
                publish_scan_event(&e, &plugin_events);
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::Scanner(e));
                });
            }

            if last_plugin_snapshot.elapsed() >= Duration::from_millis(250) {
                let snapshot = cx.update(|cx| {
                    let state = controller.state.read(cx);
                    let queue = state
                        .queue
                        .order
                        .iter()
                        .filter_map(|index| state.queue.tracks.get(*index))
                        .copied()
                        .collect::<Vec<_>>();
                    let queue_keys = queue.iter().map(|id| TrackKey(id.0)).collect::<Vec<_>>();
                    let queue_tracks = queue
                        .iter()
                        .filter_map(|id| track_metadata(&state, *id))
                        .collect::<Vec<_>>();
                    let favorites = state
                        .favorites
                        .iter()
                        .map(|id| TrackKey(id.0))
                        .collect::<Vec<_>>();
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
                    playlists.sort_by(|left, right| {
                        left.name.cmp(&right.name).then(left.key.cmp(&right.key))
                    });
                    (
                        controller.library_revision(),
                        queue_keys,
                        queue_tracks,
                        state.playback.current_index,
                        favorites,
                        playlists,
                    )
                });
                let (revision, queue_keys, queue_tracks, queue_index, favorites, playlists) =
                    snapshot;
                if last_library_revision != Some(revision) {
                    let _ = plugin_events.publish(PluginEvent::LibraryChanged { revision });
                    let _ = plugin_events.publish(PluginEvent::PlaylistChanged { playlists });
                    last_library_revision = Some(revision);
                }
                let queue_snapshot = (queue_keys.clone(), queue_index);
                if last_queue.as_ref() != Some(&queue_snapshot) {
                    let _ = plugin_events.publish(PluginEvent::QueueChanged {
                        tracks: queue_tracks,
                        current_index: (!queue_keys.is_empty()).then_some(queue_index),
                    });
                    last_queue = Some(queue_snapshot);
                }
                if last_favorites.as_ref() != Some(&favorites) {
                    let _ = plugin_events.publish(PluginEvent::FavoritesChanged {
                        tracks: favorites.clone(),
                    });
                    last_favorites = Some(favorites);
                }
                last_plugin_snapshot = Instant::now();
            }

            for _ in 0..MAX_IMAGE_EVENTS_PER_TICK {
                let Ok(e) = controller.cacher_rx.try_recv() else {
                    break;
                };
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::Cacher(Box::new(e)));
                });
            }

            for _ in 0..MAX_IMAGE_EVENTS_PER_TICK {
                let Ok(e) = controller.image_processor_rx.try_recv() else {
                    break;
                };
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::ImageProcessor(e));
                });
            }

            while let Ok(e) = controller.system_integration_rx.try_recv() {
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::SystemIntegration(e));
                });
            }

            while let Ok(e) = controller.lyrics_manager_rx.try_recv() {
                arc_res.update(cx, |res_handler, cx| {
                    res_handler.handle(cx, Event::LyricsEvent(e));
                });
            }

            if last_pos_request.elapsed() >= Duration::from_millis(16) {
                controller.get_pos();

                last_pos_request = Instant::now();
            }

            if last_track_ended_request.elapsed() >= Duration::from_millis(512) {
                controller.check_track_ended();

                last_track_ended_request = Instant::now();
            }

            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
    })
    .detach();
}

fn publish_scan_event(
    event: &crate::controller::events::ScannerEvent,
    publisher: &PluginEventPublisher,
) {
    use crate::controller::events::ScannerEvent;

    let scan_progress = match event {
        ScannerEvent::ScanStarted { scan_id, path } => Some((
            scan_id.0.to_string(),
            path.file_name().map_or_else(
                || "Library".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
            0,
            None,
            false,
        )),
        ScannerEvent::ScanFilesFound { scan_id, count } => Some((
            scan_id.0.to_string(),
            "Library".to_owned(),
            0,
            Some(*count),
            false,
        )),
        ScannerEvent::Processed {
            scan_id,
            processed,
            total,
        } => Some((
            scan_id.0.to_string(),
            "Library".to_owned(),
            *processed,
            Some(*total),
            false,
        )),
        ScannerEvent::ScanWorkFinished { scan_id, .. } => {
            Some((scan_id.0.to_string(), "Library".to_owned(), 0, None, true))
        }
        _ => None,
    };
    if let Some((scan_id, source, processed, total, finished)) = scan_progress {
        let _ = publisher.publish(PluginEvent::ScanProgress {
            scan_id,
            source,
            processed,
            total,
            finished,
        });
    }
}

fn track_metadata(
    state: &crate::controller::state::AppState,
    track_id: crate::controller::state::TrackId,
) -> Option<TrackMetadata> {
    let track = state.library.tracks.get(&track_id)?;
    Some(TrackMetadata {
        key: TrackKey(track_id.0),
        title: track.title.to_string(),
        artists: track
            .artists
            .iter()
            .filter_map(|artist_id| {
                state
                    .library
                    .artists
                    .get(artist_id)
                    .map(|artist| artist.name.to_string())
            })
            .collect(),
        album: state
            .library
            .albums
            .get(&track.album)
            .map(|album| album.name.to_string()),
        duration: track.duration,
    })
}

pub fn subscribe_controller_events(
    cx: &mut App,
    res_handler: &Entity<ResHandler>,
    mut controller: Controller,
    view: Entity<Wiremann>,
) {
    cx.subscribe(res_handler, move |_, event, cx| {
        if let Err(e) = match event {
            Event::Audio(event) => controller.handle_audio_event(cx, event, &view),
            Event::Scanner(event) => controller.handle_scanner_event(cx, event, &view),
            Event::Cacher(event) => controller.handle_cacher_event(cx, event, &view),
            Event::ImageProcessor(event) => {
                controller.handle_image_processor_event(cx, event, &view)
            }
            Event::SystemIntegration(event) => {
                controller.handle_system_integration_event(cx, event, &view)
            }
            Event::LyricsEvent(event) => controller.handle_lyrics_event(cx, event, &view),
        } {
            tracing::error!(error = ?e, "Controller error occured");
        }
    })
    .detach();
}
