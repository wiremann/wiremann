use super::{
    App, Arc, Controller, ControllerError, Entity, HashSet, ImageKind, ImageProcessorCommand,
    Instant, PathBuf, PlaylistId, ScannerCommand, ScannerEvent, ScanningStatus, ToastKind,
    ToastPhase, TrackId, Wiremann,
};
use crate::controller::events::{ScanError, ScanId};
use crate::controller::state::{LibraryState, Playlist, PlaylistSource};
use crate::settings::SettingsStore;
use std::path::Path;
use std::time::Duration;
use tracing::{info, trace};

fn get_or_create_folder_playlist(library: &mut LibraryState, path: &Path) -> PlaylistId {
    if let Some(id) = library.playlists.values().find_map(|playlist| {
        (playlist.source == PlaylistSource::Folder && playlist.folder_path.as_deref() == Some(path))
            .then_some(playlist.id)
    }) {
        return id;
    }

    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Unnamed Playlist");
    let playlist = Playlist {
        id: PlaylistId(uuid::Uuid::new_v4()),
        name: name.to_string().into(),
        source: PlaylistSource::Folder,
        folder_path: Some(path.to_path_buf()),
        duration: Duration::ZERO,
        tracks: Vec::new(),
        image_id: None,
    };
    let id = playlist.id;
    library.playlists.insert(id, playlist);
    id
}

fn append_scan_discoveries(
    library: &mut LibraryState,
    playlist_id: PlaylistId,
    discovered_tracks: impl IntoIterator<Item = TrackId>,
) -> usize {
    library
        .playlists
        .get_mut(&playlist_id)
        .map_or(0, |playlist| playlist.add_tracks(discovered_tracks))
}

impl Controller {
    pub fn handle_scanner_event(
        &mut self,
        cx: &mut App,
        event: &ScannerEvent,
        view: &Entity<Wiremann>,
    ) -> Result<(), ControllerError> {
        match event {
            ScannerEvent::UpsertTracks { scan_id, tracks } => {
                let start = Instant::now();
                let batch_size = tracks.len();

                trace!(thread_id = ?std::thread::current().id(), "controller handling UpsertTracks batch size={}", tracks.len());

                self.state.update(cx, |this, cx| {
                    this.library.tracks.reserve(tracks.len());

                    for item in tracks {
                        if let Some(cached_id) = item.cached_id
                            && !this.library.tracks.contains_key(&cached_id)
                        {
                            tracing::warn!(
                                scan_id = ?scan_id,
                                ?cached_id,
                                path = %item.track.source.path.display(),
                                "scanner cache referenced a track missing from the library"
                            );
                        }

                        let (track_id, outcome) =
                            match this.library.upsert_scanned_track_classified(&item.track) {
                                Ok(result) => result,
                                Err(error) => {
                                    if let Some(scan_id) = scan_id
                                        && let Some(scan) =
                                            self.scan_results.lock().unwrap().get_mut(scan_id)
                                    {
                                        scan.result.errors.push(ScanError {
                                            path: Some(item.track.source.path.clone()),
                                            message: error.to_string(),
                                        });
                                    }
                                    continue;
                                }
                            };

                        if let Some(scan_id) = scan_id
                            && let Some(scan) = self.scan_results.lock().unwrap().get_mut(scan_id)
                        {
                            scan.record_track(track_id, outcome);
                        }
                    }

                    if !tracks.is_empty() {
                        cx.notify();
                    }
                });

                info!(
                    batch_size,
                    elapsed_ms = ?start.elapsed().as_millis(),
                    "UpsertTracks batch handled"
                );

                if scan_id.is_none() {
                    self.persist_library_state(cx);
                }
            }
            ScannerEvent::AddTrackSource(id, source) => {
                self.state.update(cx, |this, cx| {
                    if let Some(track) = this.library.tracks.get_mut(id) {
                        Arc::make_mut(track).sources.push(source.clone());
                    }

                    cx.notify();
                });
                self.persist_library_state(cx);
            }
            ScannerEvent::RemoveTrackSource(id, path) => {
                self.state.update(cx, |this, cx| {
                    if let Some(track) = this.library.tracks.get_mut(id)
                        && let Some(source) =
                            track.sources.iter().position(|this| this.path == *path)
                    {
                        Arc::make_mut(track).sources.remove(source);
                    }

                    cx.notify();
                });
                self.persist_library_state(cx);
            }
            ScannerEvent::ScanStarted { scan_id, path } => {
                *self.active_scan.lock().unwrap() = Some(*scan_id);
                let mut pending_paths = self.pending_scan_paths.lock().unwrap();
                if let Some(index) = pending_paths.iter().position(|queued| queued == path) {
                    pending_paths.remove(index);
                }
                drop(pending_paths);
                self.active_scan_paths
                    .lock()
                    .unwrap()
                    .insert(*scan_id, path.clone());
                self.scan_results
                    .lock()
                    .unwrap()
                    .insert(*scan_id, super::super::ScanResultAccumulator::new(*scan_id));
                if path.is_dir() {
                    let playlist_id = self.state.update(cx, |this, cx| {
                        let playlist_id = get_or_create_folder_playlist(&mut this.library, path);
                        cx.notify();
                        playlist_id
                    });
                    self.folder_scan_playlists
                        .lock()
                        .unwrap()
                        .insert(*scan_id, playlist_id);
                }
                let scanning_status = cx.global_mut::<ScanningStatus>().clone().0;

                scanning_status.update(cx, |this, cx| {
                    this.is_scanning = true;
                    this.is_discovering = true;

                    cx.notify();
                });

                view.update(cx, |this, cx| {
                    this.toast_manager.update(cx, |this, cx| {
                        this.info("Scanning started...", cx);
                        this.scanning_status(cx);
                    });
                    cx.notify();
                });
            }
            ScannerEvent::Discovered {
                scan_id,
                discovered,
            } => {
                if *self.active_scan.lock().unwrap() != Some(*scan_id) {
                    return Ok(());
                }
                let scanning_status = cx.global_mut::<ScanningStatus>().0.clone();

                scanning_status.update(cx, |this, cx| {
                    if !this.is_discovering {
                        this.is_discovering = true;
                    }

                    this.discovered = *discovered;

                    cx.notify();
                });
            }
            ScannerEvent::Processed {
                scan_id,
                processed,
                total,
            } => {
                if *self.active_scan.lock().unwrap() != Some(*scan_id) {
                    return Ok(());
                }
                let scanning_status = cx.global_mut::<ScanningStatus>().0.clone();

                scanning_status.update(cx, |this, cx| {
                    if this.is_discovering {
                        this.is_discovering = false;
                    }
                    if !this.is_processing {
                        this.is_processing = true;
                    }

                    this.total = *total;
                    this.processed = *processed;
                    cx.notify();
                });
            }
            ScannerEvent::ScanWorkFinished { scan_id, errors } => {
                let start = Instant::now();
                trace!(thread_id = ?std::thread::current().id(), ?scan_id, "controller handling ScanWorkFinished");
                if *self.active_scan.lock().unwrap() != Some(*scan_id) {
                    tracing::warn!(?scan_id, "ignoring work completion for inactive scan");
                    return Ok(());
                }
                if let Some(scan) = self.scan_results.lock().unwrap().get_mut(scan_id) {
                    scan.result.errors.extend(errors.iter().cloned());
                }
                if let Some(playlist_id) = self
                    .folder_scan_playlists
                    .lock()
                    .unwrap()
                    .get(scan_id)
                    .copied()
                {
                    let discovered = self
                        .scan_results
                        .lock()
                        .unwrap()
                        .get(scan_id)
                        .map(|scan| scan.result.discovered_tracks.clone())
                        .unwrap_or_default();
                    self.state.update(cx, |this, cx| {
                        if append_scan_discoveries(&mut this.library, playlist_id, discovered) > 0 {
                            cx.notify();
                        }
                    });
                }
                self.persist_scan_library_state(*scan_id, cx);
                trace!(thread_id = ?std::thread::current().id(), elapsed_ms = ?start.elapsed().as_millis(), "controller queued scan persistence");
            }
        }

        Ok(())
    }

    pub fn handle_scan_persisted(
        &mut self,
        cx: &mut App,
        scan_id: ScanId,
        error: Option<String>,
        view: &Entity<Wiremann>,
    ) -> Result<(), ControllerError> {
        if *self.active_scan.lock().unwrap() != Some(scan_id) {
            tracing::warn!(
                ?scan_id,
                "ignoring persistence acknowledgement for inactive scan"
            );
            return Ok(());
        }
        if let Some(scan) = self.scan_results.lock().unwrap().get_mut(&scan_id) {
            if let Some(message) = &error {
                scan.result.errors.push(ScanError {
                    path: None,
                    message: format!("failed to persist scan results: {message}"),
                });
            }
            scan.complete = true;
        }
        self.folder_scan_playlists.lock().unwrap().remove(&scan_id);
        self.active_scan_paths.lock().unwrap().remove(&scan_id);
        *self.active_scan.lock().unwrap() = None;

        self.scanner_tx.send(ScannerCommand::StartNextScan).ok();
        let tracks = self.state.read(cx).library.tracks.clone();

        info!(
            scan_id = ?scan_id,
            library_tracks = tracks.len(),
            "ScanFinished: total tracks in library"
        );

        let to_request: HashSet<(TrackId, PathBuf)> = tracks
            .iter()
            .filter(|(_, track)| track.image_id.is_none())
            .filter_map(|(id, track)| {
                track
                    .get_valid_source()
                    .map(|src| src.path.clone())
                    .map(|path| (*id, path))
            })
            .collect();
        let _ = self
            .image_processor_tx
            .send(ImageProcessorCommand::GetThumbnails(
                to_request,
                ImageKind::ThumbnailSmall,
            ));

        // Batch fetch online album art for every track that has no image_id.
        let state_ref = self.state.read(cx);
        let settings = &cx.global::<SettingsStore>().settings;
        for (id, track) in &tracks {
            if !settings.artwork.fetch_online || !settings.privacy.allow_online_lookups {
                break;
            }
            if track.image_id.is_some() {
                continue;
            }
            let mut title = track.title.to_string();
            let mut artist = track
                .artists(&state_ref.library)
                .map(|a| a.name.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let album = track
                .album(&state_ref.library)
                .map(|a| a.name.to_string())
                .unwrap_or_default();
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
            let _ = self
                .image_processor_tx
                .send(ImageProcessorCommand::FetchAlbumArtOnline {
                    id: *id,
                    title,
                    artist,
                    album,
                });
        }

        view.update(cx, |this, cx| {
            this.toast_manager.update(cx, |this, cx| {
                this.toasts.update(cx, |list, cx| {
                    for toast in list.iter_mut() {
                        if matches!(toast.kind, ToastKind::ScanProgress(_))
                            && toast.phase != ToastPhase::Exiting
                        {
                            toast.phase = ToastPhase::Exiting;
                        }
                    }
                    cx.notify();
                });
                if error.is_some() {
                    this.error("Scan completed with persistence errors.", cx);
                } else {
                    this.success("Scan complete!", cx);
                }
            });
        });

        let status = cx.global::<ScanningStatus>().0.clone();
        status.update(cx, |status, _| {
            status.is_scanning = false;
            status.is_discovering = false;
            status.is_processing = false;
            status.discovered = 0;
            status.total = 0;
            status.processed = 0;
        });

        let library = cx.global::<Controller>().state.read(cx).library.clone();
        let missing: Vec<PlaylistId> = library
            .playlists
            .iter()
            .filter_map(|(id, playlist)| playlist.image_id.is_none().then_some(*id))
            .collect();
        self.request_playlist_thumbnails(&missing, cx);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track_id(value: u8) -> TrackId {
        TrackId([value; 16])
    }

    #[test]
    fn folder_workflow_appends_unique_discovered_tracks_in_order() {
        let mut library = LibraryState::default();
        let first = track_id(1);
        let second = track_id(2);
        let path = Path::new("/music");
        let playlist_id = get_or_create_folder_playlist(&mut library, path);
        library
            .playlists
            .get_mut(&playlist_id)
            .unwrap()
            .tracks
            .push(first);

        assert_eq!(
            append_scan_discoveries(&mut library, playlist_id, [first, second, second]),
            1
        );
        assert_eq!(library.playlists[&playlist_id].tracks, [first, second]);
        assert_eq!(
            get_or_create_folder_playlist(&mut library, path),
            playlist_id
        );
        assert_eq!(
            library.playlists[&playlist_id].source,
            PlaylistSource::Folder
        );
        assert_eq!(
            library.playlists[&playlist_id].folder_path.as_deref(),
            Some(path)
        );
    }
}
