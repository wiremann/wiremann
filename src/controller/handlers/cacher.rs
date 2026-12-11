use super::{
    App, CacherEvent, Controller, ControllerError, DominantColors, Entity, HashSet, ImageCache,
    ImageKind, ImageProcessorCommand, PlaybackStatus, Rgb, Rgba, SystemIntegrationCommand,
    Wiremann, drop_images_from_app, duration_to_slider, notify_image_views,
    pick_playlist_thumbnail_tracks, rgb,
};
use crate::settings::SettingsStore;

fn startup_playback_status(
    saved_status: PlaybackStatus,
    resume_playback: bool,
    has_current_track: bool,
) -> PlaybackStatus {
    match (saved_status, resume_playback, has_current_track) {
        (PlaybackStatus::Playing, true, true) => PlaybackStatus::Playing,
        (PlaybackStatus::Playing | PlaybackStatus::Paused, _, true) => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    }
}
use crate::ui::pages::player::lyrics::{LyricsState, LyricsStatus};

impl Controller {
    pub fn handle_cacher_event(
        &mut self,
        cx: &mut App,
        event: &CacherEvent,
        view: &Entity<Wiremann>,
    ) -> Result<(), ControllerError> {
        match event {
            CacherEvent::ScanLibraryPersisted { scan_id, error } => {
                self.handle_scan_persisted(cx, *scan_id, error.as_deref(), view)?;
            }
            CacherEvent::MusicSourceRecoveryCompleted { operations } => {
                let mut settings = cx.global::<SettingsStore>().clone();
                let mut recovery_error = None;
                let mut failed_sources = Vec::new();
                for operation in operations {
                    match settings.complete_music_source_removal(&operation.operation_id) {
                        Ok(true) => {}
                        Ok(false) => {
                            recovery_error = Some(format!(
                                "recovered source removal {} has no matching journal entry",
                                operation.operation_id
                            ));
                            failed_sources.push(operation.source.clone());
                            break;
                        }
                        Err(error) => {
                            recovery_error = Some(format!(
                                "could not finalize recovered source removal: {error}"
                            ));
                            failed_sources.push(operation.source.clone());
                            break;
                        }
                    }
                }
                settings.recovery_error.clone_from(&recovery_error);
                let mut pending_sources = settings
                    .pending_music_source_removals()
                    .iter()
                    .map(|operation| operation.source.clone())
                    .collect::<Vec<_>>();
                for source in failed_sources {
                    if !pending_sources.contains(&source) {
                        pending_sources.push(source);
                    }
                }
                *self.pending_music_source_paths.lock().unwrap() = pending_sources;
                cx.set_global(settings);
                self.state.update(cx, |_, cx| cx.notify());
                if let Some(error) = recovery_error {
                    view.update(cx, |this, cx| {
                        this.toast_manager.update(cx, |this, cx| {
                            this.error(
                                format!("Music source removal recovery remains pending: {error}"),
                                cx,
                            );
                        });
                    });
                }
            }
            CacherEvent::MusicSourceRecoveryFailed { error } => {
                let mut settings = cx.global::<SettingsStore>().clone();
                settings.recovery_error = Some(error.clone());
                cx.set_global(settings);
                self.state.update(cx, |_, cx| cx.notify());
                view.update(cx, |this, cx| {
                    this.toast_manager.update(cx, |this, cx| {
                        this.error(
                            format!("Music source removal recovery is still pending: {error}"),
                            cx,
                        );
                    });
                });
            }
            CacherEvent::LibraryMutationPersisted { mutation_id, error } => {
                let pending = self
                    .pending_music_source_removals
                    .lock()
                    .unwrap()
                    .remove(mutation_id);
                if let Some(error) = error {
                    let message = format!(
                        "Could not persist music source removal: {error}. The operation remains journaled and will be retried on restart."
                    );
                    let mut settings = cx.global::<SettingsStore>().clone();
                    settings.recovery_error = Some(message.clone());
                    cx.set_global(settings);
                    self.state.update(cx, |_, cx| cx.notify());
                    if pending.is_none() {
                        tracing::error!(
                            %error,
                            "source removal persistence failed without an in-memory operation"
                        );
                    }
                    view.update(cx, |this, cx| {
                        this.toast_manager.update(cx, |this, cx| {
                            this.error(message, cx);
                        });
                    });
                } else if let Some(pending) = pending {
                    let mut settings = cx.global::<SettingsStore>().clone();
                    match settings.complete_music_source_removal(&pending.operation_id) {
                        Ok(true) => {
                            self.pending_music_source_paths
                                .lock()
                                .unwrap()
                                .retain(|path| path != &pending.source);
                            cx.set_global(settings);
                            self.state.update(cx, |_, cx| cx.notify());
                        }
                        Ok(false) => {
                            let message =
                                "source removal completed in SQLite but its journal entry is missing"
                                    .to_string();
                            settings.recovery_error = Some(message.clone());
                            cx.set_global(settings);
                            self.state.update(cx, |_, cx| cx.notify());
                            view.update(cx, |this, cx| {
                                this.toast_manager
                                    .update(cx, |this, cx| this.error(message, cx));
                            });
                        }
                        Err(error) => {
                            let message = format!(
                                "Music was removed from the library, but settings could not finalize source removal: {error}. Recovery remains pending."
                            );
                            settings.recovery_error = Some(message.clone());
                            cx.set_global(settings);
                            self.state.update(cx, |_, cx| cx.notify());
                            view.update(cx, |this, cx| {
                                this.toast_manager
                                    .update(cx, |this, cx| this.error(message, cx));
                            });
                        }
                    }
                }
            }
            CacherEvent::AppState(state) => {
                let mut playback_state = state.playback.clone();
                let resume_playback = cx
                    .global::<SettingsStore>()
                    .settings
                    .general
                    .resume_playback;
                let has_current_track = state
                    .queue
                    .get_id(state.playback.current_index)
                    .and_then(|track_id| state.library.tracks.get(&track_id))
                    .and_then(|track| track.get_valid_source())
                    .is_some();
                playback_state.status = startup_playback_status(
                    playback_state.status,
                    resume_playback,
                    has_current_track,
                );
                let should_resume = playback_state.status == PlaybackStatus::Playing;
                tracing::info!(action = "CacherEvent::AppState", queue_len = state.queue.tracks.len(), current = ?state.playback.current, "applying loaded AppState");
                self.state.update(cx, |this, _| {
                    let mut restored_state = (**state).clone();
                    restored_state.playback.status = playback_state.status;
                    *this = restored_state;
                    this.startup_complete = true;
                    this.pending_queue_write = None;
                    this.pending_playback_write = None;
                });
                // Acknowledge to cacher that the AppState has been applied so
                // the app-state worker can safely process any queued writes.
                tracing::info!(
                    action = "CacherEvent::AppState::Ack",
                    "sending AckAppStateLoaded to cacher"
                );
                let _ = cx
                    .global::<Controller>()
                    .cacher_tx
                    .send(crate::controller::commands::CacherCommand::AckAppStateLoaded);
                self.flush_pending_initial_state(cx);

                if should_resume {
                    self.load_queue_current(cx);
                } else {
                    self.load_queue_current_paused(cx);
                }
                self.set_volume(playback_state.volume, cx);
                self.seek(playback_state.position);

                match playback_state.status {
                    PlaybackStatus::Stopped => self.stop(),
                    PlaybackStatus::Paused => {}
                    PlaybackStatus::Playing => self.play(),
                }

                let duration = if let Some(current) = playback_state.current
                    && let Some(track) = state.library.tracks.get(&current)
                {
                    Some(track.duration)
                } else {
                    None
                };

                view.update(cx, |this, cx| {
                    this.player_page.update(cx, |this, cx| {
                        this.controlbar.update(cx, |this, cx| {
                            this.vol_slider_state.update(cx, |this, cx| {
                                this.set_value(playback_state.volume * 100.0, cx);
                            });
                            this.playback_slider_state.update(cx, |this, cx| {
                                if let Some(duration) = duration {
                                    this.set_value(
                                        duration_to_slider(playback_state.position, duration),
                                        cx,
                                    );
                                }
                            });
                        });
                    });
                });
            }
            CacherEvent::ArtworkCacheCleared => {
                let images = cx
                    .global_mut::<ImageCache>()
                    .clear_kind(ImageKind::AlbumArt);
                let image_ids = self
                    .state
                    .read(cx)
                    .library
                    .tracks
                    .values()
                    .filter_map(|track| track.image_id)
                    .collect::<HashSet<_>>();
                cx.global_mut::<ImageCache>().request(
                    image_ids,
                    &self.cacher_tx,
                    ImageKind::AlbumArt,
                );
                drop_images_from_app(cx, images);
                notify_image_views(cx, view);
            }
            CacherEvent::Thumbnails(thumbnails, kind) => {
                let mut evicted_images = Vec::new();
                for (id, image) in thumbnails {
                    let evicted = {
                        let thumbnail_cache = cx.global_mut::<ImageCache>();
                        thumbnail_cache.add_kind(*id, *kind, image.clone())
                    };

                    if let Some(image) = evicted {
                        evicted_images.push(image);
                    }
                }

                drop_images_from_app(cx, evicted_images);
                notify_image_views(cx, view);
            }

            CacherEvent::AlbumArt(image) => {
                let image_cache = cx.global_mut::<ImageCache>();

                image_cache.current = Some(image.clone());

                let image = image.clone();
                let width = image.size(0).width.0.cast_unsigned();
                let height = image.size(0).height.0.cast_unsigned();
                if let Some(image) = image.as_bytes(0) {
                    fn rgb_to_rgba(color: Rgb<u8>) -> Rgba {
                        rgb((u32::from(color.r) << 16)
                            | (u32::from(color.g) << 8)
                            | u32::from(color.b))
                    }

                    let image = image.to_vec();
                    let state = self.state.read(cx);
                    if let Some(track_id) = &state.playback.current
                        && let Some(track) = state.library.tracks.get(track_id)
                    {
                        let artist_str = track
                            .artists(&state.library)
                            .map(|a| a.name.to_string())
                            .collect::<Vec<_>>()
                            .join(", ");
                        let album_str = track
                            .album(&state.library)
                            .map(|a| a.name.to_string())
                            .unwrap_or_default();

                        self.system_integration_tx
                            .send(SystemIntegrationCommand::SetMetadata {
                                title: track.title.to_string(),
                                artist: artist_str,
                                album: album_str,
                                image: Some((width, height, image.clone())),
                                duration: track.duration.as_secs(),
                            })
                            .ok();
                    }

                    let mut rgb_bytes = Vec::with_capacity((width * height * 3) as usize);
                    for chunk in image.as_slice().as_chunks::<4>().0 {
                        rgb_bytes.push(chunk[0]);
                        rgb_bytes.push(chunk[1]);
                        rgb_bytes.push(chunk[2]);
                    }

                    let input =
                        okmain::InputImage::from_bytes(width as u16, height as u16, &rgb_bytes)
                            .unwrap();

                    let colors = okmain::colors(input);

                    let dominant = DominantColors {
                        color1: colors.first().copied().map_or(rgb(0x000000), rgb_to_rgba),

                        color2: colors.get(1).copied().map_or(rgb(0x000000), rgb_to_rgba),

                        color3: colors.get(2).copied().map_or(rgb(0x000000), rgb_to_rgba),

                        color4: colors.get(3).copied().map_or(rgb(0x000000), rgb_to_rgba),
                    };
                    *cx.global_mut::<DominantColors>() = dominant;
                }
                notify_image_views(cx, view);
            }
            CacherEvent::PlaylistThumbnail(id, thumbnail) => {
                let evicted = {
                    let image_cache = cx.global_mut::<ImageCache>();
                    image_cache.add_kind(*id, ImageKind::Playlist, thumbnail.clone())
                };

                if let Some(image) = evicted {
                    drop_images_from_app(cx, vec![image]);
                }
                notify_image_views(cx, view);
                cx.notify(view.entity_id());
            }
            CacherEvent::MissingAlbumArt(id) => {
                cx.global_mut::<ImageCache>()
                    .inflight
                    .remove(&(*id, ImageKind::AlbumArt));
                notify_image_views(cx, view);

                let state = self.state.read(cx);
                let tracks = state.library.tracks.clone();

                let track_id = tracks.iter().find_map(|(tid, track)| {
                    if track.image_id == Some(*id) {
                        Some(tid)
                    } else {
                        None
                    }
                });

                if let Some(track_id) = track_id
                    && let Some(track) = tracks.get(track_id)
                    && let Some(source) = track.get_valid_source()
                {
                    let _ =
                        self.image_processor_tx
                            .send(ImageProcessorCommand::GetCurrentAlbumArt(
                                *track_id,
                                source.path.clone(),
                            ));
                }
            }
            CacherEvent::MissingThumbnails(ids, kind) => {
                let state = self.state.read(cx);
                let tracks = state.library.tracks.clone();

                for id in ids {
                    let track_id = tracks.iter().find_map(|(tid, track)| {
                        if track.image_id == Some(*id) {
                            Some(tid)
                        } else {
                            None
                        }
                    });

                    if let Some(track_id) = track_id
                        && let Some(track) = tracks.get(track_id)
                        && let Some(source) = track.get_valid_source()
                    {
                        let mut set = HashSet::new();
                        set.insert((*track_id, source.path.clone()));
                        let _ = self
                            .image_processor_tx
                            .send(ImageProcessorCommand::GetThumbnails(set, *kind));
                    } else {
                        cx.global_mut::<ImageCache>().inflight.remove(&(*id, *kind));
                    }
                }
                notify_image_views(cx, view);
            }
            CacherEvent::MissingPlaylistThumbnail(id) => {
                cx.global_mut::<ImageCache>()
                    .inflight
                    .remove(&(*id, ImageKind::Playlist));
                notify_image_views(cx, view);

                let state = self.state.read(cx);
                let playlists = state.library.playlists.clone();

                let playlist_id = playlists.iter().find_map(|(pid, playlist)| {
                    if playlist.image_id == Some(*id) {
                        Some(pid)
                    } else {
                        None
                    }
                });

                if let Some(playlist_id) = playlist_id
                    && let Some(playlist) = playlists.get(playlist_id)
                {
                    cx.global_mut::<ImageCache>()
                        .pending_playlists
                        .insert(*playlist_id);
                    let playlist_tracks = playlist.tracks.clone();
                    let thumb_tracks = {
                        let state = self.state.read(cx);

                        pick_playlist_thumbnail_tracks(&state.library.tracks, &playlist_tracks, 4)
                    };

                    let _ =
                        self.image_processor_tx
                            .send(ImageProcessorCommand::PlaylistThumbnail {
                                id: *playlist_id,
                                tracks: thumb_tracks,
                            });
                }
            }
            CacherEvent::Lyrics(id, lyrics) => {
                let current = cx.global::<Controller>().state.read(cx).playback.current;

                if let Some(current) = current
                    && current == *id
                {
                    let lyrics_state = cx.global::<LyricsState>().0.clone();

                    lyrics_state.update(cx, |this, cx| {
                        this.lyrics.clone_from(lyrics);
                        this.track_id = Some(current);
                        this.status = if lyrics.is_some() {
                            LyricsStatus::Available
                        } else {
                            LyricsStatus::Unavailable
                        };
                        cx.notify();
                    });
                }
            }
            CacherEvent::MissingLyrics(id) => {
                if let Some(track) = self.state.read(cx).library.tracks.get(id) {
                    let settings = &cx.global::<SettingsStore>().settings;
                    if !settings.lyrics.fetch_online || !settings.privacy.allow_online_lookups {
                        if self.state.read(cx).playback.current == Some(*id) {
                            let lyrics_state = cx.global::<LyricsState>().0.clone();
                            lyrics_state.update(cx, |state, cx| {
                                state.status = LyricsStatus::Unavailable;
                                state.lyrics = None;
                                state.track_id = Some(*id);
                                cx.notify();
                            });
                        }
                        return Ok(());
                    }
                    let artist_str = track
                        .artists(&self.state.read(cx).library)
                        .map(|a| a.name.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let album_str = track
                        .album(&self.state.read(cx).library)
                        .map(|a| a.name.to_string())
                        .unwrap_or_default();

                    let mut title = track.title.to_string();
                    let mut artist = artist_str;
                    // YouTube rips often have "Artist - Title" as the title field.
                    if let Some(idx) = title.find(" - ") {
                        let prefix = title[..idx].trim().to_string();
                        let suffix = title[idx + 3..].trim().to_string();
                        if !prefix.is_empty()
                            && !suffix.is_empty()
                            && (artist.is_empty()
                                || artist.eq_ignore_ascii_case("Unknown Artist")
                                || artist.eq_ignore_ascii_case(&prefix))
                        {
                            artist = prefix;
                            title = suffix;
                        }
                    }
                    self.get_lyrics(*id, &title, &artist, &album_str, track.duration, cx);
                }
            }
        }
        Ok(())
    }
}
