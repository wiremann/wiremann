mod opus;

use crossbeam_channel::{Receiver, Sender};
use std::time::Duration;
use std::{
    fs::File,
    path::{Path, PathBuf},
};

use self::opus::OpusSource;
use crate::controller::state::PlaybackStatus;
use crate::controller::state::TrackId;
use crate::{
    controller::{commands::AudioCommand, events::AudioEvent},
    errors::AudioError,
};
use rodio::{
    DeviceSinkBuilder, MixerDeviceSink, Player, cpal,
    cpal::traits::{DeviceTrait, HostTrait},
    decoder::DecoderBuilder,
    source::Source,
};
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
}

pub struct Audio {
    player: Player,
    stream_handle: MixerDeviceSink,
    current_device_id: Option<String>,
    current_track: Option<(TrackId, PathBuf)>,

    pub rx: Receiver<AudioCommand>,
    pub tx: Sender<AudioEvent>,

    track_ended: bool,
}

impl Audio {
    pub fn output_devices() -> Result<Vec<AudioOutputDevice>, String> {
        let host = cpal::default_host();
        let devices = host.output_devices().map_err(|error| error.to_string())?;
        Ok(devices
            .filter_map(|device| {
                if !device.supports_output() {
                    return None;
                }
                let id = match device.id() {
                    Ok(id) => id.to_string(),
                    Err(error) => {
                        tracing::warn!(%error, "could not identify audio output device");
                        return None;
                    }
                };
                let name = device
                    .description()
                    .map(|description| description.name().to_string())
                    .unwrap_or_else(|error| {
                        tracing::warn!(%error, "could not read audio output device name");
                        "Unknown output device".to_string()
                    });
                Some(AudioOutputDevice { id, name })
            })
            .collect())
    }

    #[allow(clippy::missing_panics_doc)]
    #[must_use]
    pub fn new(
        selected_device_id: Option<&str>,
    ) -> (Self, Sender<AudioCommand>, Receiver<AudioEvent>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (stream_handle, current_device_id) = match selected_device_id {
            Some(id) => match Self::open_device(Some(id)) {
                Ok(stream) => (stream, Some(id.to_string())),
                Err(error) => {
                    tracing::warn!(%error, %id, "saved audio device unavailable; using system default");
                    let _ = event_tx.send(AudioEvent::OutputDeviceFailed {
                        requested_device_id: Some(id.to_string()),
                        active_device_id: None,
                        error,
                    });
                    (DeviceSinkBuilder::open_default_sink().unwrap(), None)
                }
            },
            None => (DeviceSinkBuilder::open_default_sink().unwrap(), None),
        };
        let player = Player::connect_new(stream_handle.mixer());

        let engine = Audio {
            stream_handle,
            player,
            current_device_id,
            current_track: None,
            rx: cmd_rx,
            tx: event_tx,
            track_ended: false,
        };

        (engine, cmd_tx, event_rx)
    }

    #[allow(clippy::missing_errors_doc)]
    pub fn run(&mut self) -> Result<(), AudioError> {
        loop {
            match self.rx.recv()? {
                AudioCommand::Load(id, path) => self.load_path(id, path, true)?,
                AudioCommand::LoadPaused(id, path) => self.load_path(id, path, false)?,
                AudioCommand::GetPosition => self.emit_position(),
                AudioCommand::CheckTrackEnded => self.check_track_ended(),
                AudioCommand::Play => self.play(),
                AudioCommand::Pause => self.pause(),
                AudioCommand::Stop => self.stop(),
                AudioCommand::SetVolume(v) => self.set_volume(v),
                AudioCommand::Seek(pos) => self.seek(pos)?,
                AudioCommand::SetOutputDevice(device_id) => self.set_output_device(device_id),
            }
        }
    }

    fn load_path(&mut self, id: TrackId, path: PathBuf, autoplay: bool) -> Result<(), AudioError> {
        self.player.stop();

        let prev_vol = self.player.volume();

        self.player = Player::connect_new(self.stream_handle.mixer());

        let source = Self::build_audio_source(&path)?;

        if !autoplay {
            self.player.pause();
        }
        self.player.append(source);

        self.track_ended = false;
        self.current_track = Some((id, path.clone()));

        self.player.set_volume(prev_vol);

        let _ = self.tx.send(AudioEvent::TrackLoaded(id, path));

        if autoplay {
            self.play();
        }

        Ok(())
    }

    fn emit_position(&self) {
        self.tx
            .send(AudioEvent::Position(self.player.get_pos()))
            .ok();
    }

    fn play(&self) {
        self.player.play();
        let _ = self
            .tx
            .send(AudioEvent::PlaybackStatus(PlaybackStatus::Playing));
    }

    fn pause(&self) {
        self.player.pause();
        let _ = self
            .tx
            .send(AudioEvent::PlaybackStatus(PlaybackStatus::Paused));
    }

    fn stop(&self) {
        self.player.stop();
        let _ = self
            .tx
            .send(AudioEvent::PlaybackStatus(PlaybackStatus::Stopped));
    }

    fn set_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.player.set_volume(volume);
    }

    fn seek(&self, pos: Duration) -> Result<(), AudioError> {
        self.player.try_seek(pos)?;

        Ok(())
    }

    fn check_track_ended(&mut self) {
        if self.player.empty() && !self.track_ended {
            self.track_ended = true;

            let _ = self.tx.send(AudioEvent::TrackEnded);
        }
    }

    fn set_output_device(&mut self, requested_device_id: Option<String>) {
        if requested_device_id == self.current_device_id {
            return;
        }

        match Self::open_device(requested_device_id.as_deref()) {
            Ok(stream) => {
                let position = self.player.get_pos();
                let paused = self.player.is_paused();
                let has_track = !self.player.empty();
                let volume = self.player.volume();
                let player = Player::connect_new(stream.mixer());

                if has_track && let Some((_, path)) = &self.current_track {
                    player.pause();
                    match Self::append_track(&player, path, position) {
                        Ok(()) => {
                            if !paused {
                                player.play();
                            }
                            self.track_ended = false;
                        }
                        Err(error) => {
                            tracing::error!(%error, "could not resume track on selected output device");
                            let _ = self.tx.send(AudioEvent::OutputDeviceFailed {
                                requested_device_id,
                                active_device_id: self.current_device_id.clone(),
                                error: error.to_string(),
                            });
                            return;
                        }
                    }
                }

                player.set_volume(volume);
                self.player = player;
                self.stream_handle = stream;
                self.current_device_id = requested_device_id;
                if has_track {
                    self.emit_position();
                }
            }
            Err(error) => {
                tracing::warn!(%error, "could not switch audio output device");
                let _ = self.tx.send(AudioEvent::OutputDeviceFailed {
                    requested_device_id,
                    active_device_id: self.current_device_id.clone(),
                    error,
                });
            }
        }
    }

    fn append_track(player: &Player, path: &PathBuf, position: Duration) -> Result<(), AudioError> {
        let source = Self::build_audio_source(path)?;
        player.append(source);
        if !position.is_zero() {
            player.try_seek(position)?;
        }
        Ok(())
    }

    fn open_device(device_id: Option<&str>) -> Result<MixerDeviceSink, String> {
        match device_id {
            Some(device_id) => {
                let id = cpal::DeviceId::from_str(device_id).map_err(|error| error.to_string())?;
                let device = cpal::default_host()
                    .device_by_id(&id)
                    .ok_or_else(|| format!("Audio output device {device_id} is unavailable"))?;
                DeviceSinkBuilder::from_device(device)
                    .and_then(|builder| builder.open_sink_or_fallback())
                    .map_err(|error| error.to_string())
            }
            None => DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string()),
        }
    }

    fn build_audio_source(
        path: &Path,
    ) -> Result<Box<dyn Source<Item = rodio::Sample> + Send>, AudioError> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        if extension.eq_ignore_ascii_case("opus") {
            return OpusSource::open(path)
                .map(|source| Box::new(source) as Box<dyn Source<Item = rodio::Sample> + Send>)
                .map_err(AudioError::LoadFile);
        }

        let file = File::open(path)?;
        let len = file.metadata()?.len();
        match DecoderBuilder::new()
            .with_data(file)
            .with_byte_len(len)
            .with_seekable(true)
            .build()
        {
            Ok(source) => Ok(Box::new(source)),
            Err(decoder_error)
                if ["ogg", "oga"]
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(extension)) =>
            {
                match OpusSource::open(path) {
                    Ok(source) => Ok(Box::new(source)),
                    Err(_) => Err(AudioError::RodioDecoderError(decoder_error)),
                }
            }
            Err(error) => Err(AudioError::RodioDecoderError(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Audio;
    use std::{fs, path::PathBuf};
    use uuid::Uuid;

    #[test]
    fn audio_source_dispatch_plays_opus_and_ogg_opus_files() {
        for extension in ["opus", "ogg", "oga"] {
            let path =
                std::env::temp_dir().join(format!("wiremann-{}.{}", Uuid::new_v4(), extension));
            fs::write(&path, include_bytes!("fixtures/opus-tone.opus")).unwrap();

            let mut source = Audio::build_audio_source(&PathBuf::from(&path)).unwrap();
            assert!(
                source.next().is_some(),
                "no samples decoded for {extension}"
            );

            fs::remove_file(path).unwrap();
        }
    }
}
