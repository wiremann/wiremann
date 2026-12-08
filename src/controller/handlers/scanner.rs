use super::{
    App, Arc, Controller, ControllerError, Entity, HashSet, ImageKind, ImageProcessorCommand,
    Instant, PathBuf, ScannerCommand, ScannerEvent, ScanningStatus, ToastKind, ToastPhase, TrackId,
    Wiremann,
};
use crate::controller::events::{ScanError, ScanId};
use crate::controller::state::PlaylistId;
use crate::settings::SettingsStore;
use tracing::{info, trace};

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
                self.scan_results.lock().unwrap().insert(
                    *scan_id,
                    super::super::ScanResultAccumulator::new(*scan_id, path.clone()),
                );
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
            ScannerEvent::ScanFilesFound { scan_id, count } => {
                if *self.active_scan.lock().unwrap() != Some(*scan_id) {
                    return Ok(());
                }
                if let Some(scan) = self.scan_results.lock().unwrap().get_mut(scan_id) {
                    scan.result.files_found = *count;
                }
            }
            ScannerEvent::Processed {
                scan_id,
                processed,
                total,
            } => {
                if *self.active_scan.lock().unwrap() != Some(*scan_id) {
                    return Ok(());
                }
                if let Some(scan) = self.scan_results.lock().unwrap().get_mut(scan_id) {
                    scan.result.files_processed = scan.result.files_processed.max(*processed);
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
            ScannerEvent::TrackImportFinished { path } => {
                self.finish_track_import(path);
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
                if !self.persist_scan_library_state(*scan_id, cx) {
                    self.handle_scan_persisted(
                        cx,
                        *scan_id,
                        Some("database worker is unavailable".to_string()),
                        view,
                    )?;
                }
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
        self.active_scan_paths.lock().unwrap().remove(&scan_id);
        *self.active_scan.lock().unwrap() = None;
        let scan_result = self.take_scan_result(scan_id);
        if scan_result.is_none() {
            tracing::warn!(?scan_id, "completed scan has no result to present");
        }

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
                if let Some(scan_result) = scan_result {
                    this.present_scan_result(scan_result, cx);
                }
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
        status.update(cx, |status, cx| {
            status.is_scanning = false;
            status.is_discovering = false;
            status.is_processing = false;
            status.discovered = 0;
            status.total = 0;
            status.processed = 0;
            cx.notify();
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
    use crate::controller::events::{ScanId, ScanResult};
    use crate::controller::state::{AlbumId, LibraryState, Track, TrackId, TrackSource};
    use std::sync::Arc;
    use std::time::Duration;

    fn track_id(value: u8) -> TrackId {
        TrackId([value; 16])
    }

    fn add_library_track(library: &mut LibraryState, id: TrackId) {
        library.tracks.insert(
            id,
            Arc::new(Track {
                id,
                sources: vec![TrackSource {
                    path: format!("/music/{}.mp3", id.0[0]).into(),
                    size: 1,
                    modified: 1,
                }],
                title: format!("Track {}", id.0[0]).into(),
                artists: Vec::new(),
                album: AlbumId::default(),
                duration: Duration::ZERO,
                image_id: None,
            }),
        );
    }

    #[test]
    fn playlists_created_from_scan_results_include_already_existing_tracks() {
        let mut library = LibraryState::default();
        let existing = track_id(1);
        let also_existing = track_id(2);
        add_library_track(&mut library, existing);
        add_library_track(&mut library, also_existing);
        let scan_result = ScanResult {
            scan_id: ScanId::default(),
            source_path: None,
            files_found: 0,
            files_processed: 0,
            files_sharing_track_ids: 0,
            discovered_tracks: vec![existing, also_existing],
            new_tracks: Vec::new(),
            updated_tracks: Vec::new(),
            errors: Vec::new(),
        };

        let playlist_id = library.create_playlist("Scan selection", scan_result.discovered_tracks);
        assert_eq!(
            library.playlists[&playlist_id].tracks,
            [existing, also_existing]
        );
    }

    #[test]
    fn adding_scan_discoveries_preserves_existing_order_and_avoids_duplicates() {
        let first = track_id(1);
        let second = track_id(2);
        let third = track_id(3);
        let mut library = LibraryState::default();
        let playlist_id = library.create_playlist("Existing", [first, second]);
        let scan_result = ScanResult {
            scan_id: ScanId::default(),
            source_path: None,
            files_found: 0,
            files_processed: 0,
            files_sharing_track_ids: 0,
            discovered_tracks: vec![second, third, third],
            new_tracks: vec![third],
            updated_tracks: Vec::new(),
            errors: Vec::new(),
        };

        assert_eq!(
            library.add_tracks_to_playlist(playlist_id, scan_result.discovered_tracks),
            Some(1)
        );
        assert_eq!(
            library.playlists[&playlist_id].tracks,
            [first, second, third]
        );
    }
}
