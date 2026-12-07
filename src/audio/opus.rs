use std::{
    fs::File,
    iter::FusedIterator,
    path::{Path, PathBuf},
    time::Duration,
};

use rodio::{
    ChannelCount, Sample, SampleRate,
    source::{SeekError, Source},
};
use symphonia::{
    core::{
        audio::{AudioSpec, GenericAudioBufferRef},
        codecs::audio::AudioDecoderOptions,
        codecs::registry::CodecRegistry,
        common::Tier,
        errors::Error as SymphoniaError,
        formats::{FormatOptions, SeekMode, SeekTo, TrackType, probe::Hint},
        io::MediaSourceStream,
        meta::MetadataOptions,
    },
    default::{get_probe, register_enabled_codecs},
};
use symphonia_opus::OpusDecoder;

pub(super) struct OpusSource {
    path: PathBuf,
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track_id: u32,
    samples: std::vec::IntoIter<Sample>,
    channels: ChannelCount,
    sample_rate: SampleRate,
    time_base: Option<symphonia::core::units::TimeBase>,
    total_duration: Option<Duration>,
    skip_samples: u64,
    finished: bool,
}

impl OpusSource {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }

        let probed = get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|error| error.to_string())?;

        let mut format = probed;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "audio file has no audio track".to_string())?;
        let track_id = track.id;
        let time_base = track.time_base;
        let total_duration = track
            .time_base
            .zip(track.duration)
            .and_then(|(time_base, duration)| time_base.calc_duration(duration))
            .map(|time| Duration::from_secs_f64(time.as_secs_f64()))
            .filter(|duration: &Duration| !duration.is_zero());
        let codec_params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or_else(|| "audio track has no codec parameters".to_string())?;

        let mut codecs = CodecRegistry::new();
        register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
        let mut decoder = codecs
            .make_audio_decoder(codec_params, &AudioDecoderOptions::default())
            .map_err(|error| error.to_string())?;

        let (spec, samples) = next_decoded_samples(format.as_mut(), decoder.as_mut(), track_id)?
            .ok_or_else(|| "audio file contains no decodable Opus packets".to_string())?;
        let channels = u16::try_from(spec.channels().count())
            .ok()
            .and_then(ChannelCount::new)
            .ok_or_else(|| "Opus stream has an invalid channel count".to_string())?;
        let sample_rate = SampleRate::new(spec.rate())
            .ok_or_else(|| "Opus stream has an invalid sample rate".to_string())?;

        Ok(Self {
            path: path.to_path_buf(),
            format,
            decoder,
            track_id,
            samples: samples.into_iter(),
            channels,
            sample_rate,
            time_base,
            total_duration,
            skip_samples: 0,
            finished: false,
        })
    }

    fn advance(&mut self) -> bool {
        loop {
            match next_decoded_samples(self.format.as_mut(), self.decoder.as_mut(), self.track_id) {
                Ok(Some((_spec, samples))) => {
                    let skip = usize::try_from(self.skip_samples.min(samples.len() as u64))
                        .unwrap_or(samples.len());
                    self.skip_samples -= skip as u64;
                    let mut samples = samples;
                    samples.drain(..skip);
                    self.samples = samples.into_iter();
                    if !self.samples.as_slice().is_empty() {
                        return true;
                    }
                }
                Ok(None) => {
                    self.finished = true;
                    return false;
                }
                Err(error) => {
                    tracing::error!(%error, path = %self.path.display(), "Opus decoding stopped");
                    self.finished = true;
                    return false;
                }
            }
        }
    }
}

impl Iterator for OpusSource {
    type Item = Sample;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(sample) = self.samples.next() {
                return Some(sample);
            }
            if self.finished || !self.advance() {
                return None;
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

impl FusedIterator for OpusSource {}

impl Source for OpusSource {
    fn current_span_len(&self) -> Option<usize> {
        self.finished.then_some(0)
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let Some(time_base) = self.time_base else {
            return Err(SeekError::NotSupported {
                underlying_source: "OpusSource",
            });
        };
        let target = pos.min(self.total_duration.unwrap_or(pos));
        let Some(time) = symphonia::core::units::Time::try_from_secs_f64(target.as_secs_f64())
        else {
            return Err(SeekError::NotSupported {
                underlying_source: "OpusSource",
            });
        };
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|error| {
                tracing::warn!(%error, path = %self.path.display(), "Opus seek failed");
                SeekError::NotSupported {
                    underlying_source: "OpusSource",
                }
            })?;
        self.decoder.reset();
        self.samples = Vec::new().into_iter();
        self.finished = false;
        let actual_time = time_base
            .calc_time(seeked.actual_ts)
            .map_or(0.0, |time| time.as_secs_f64());
        self.skip_samples = ((target.as_secs_f64() - actual_time).max(0.0)
            * f64::from(self.sample_rate.get())
            * f64::from(self.channels.get())) as u64;
        Ok(())
    }
}

fn next_decoded_samples(
    format: &mut dyn symphonia::core::formats::FormatReader,
    decoder: &mut dyn symphonia::core::codecs::audio::AudioDecoder,
    track_id: u32,
) -> Result<Option<(AudioSpec, Vec<Sample>)>, String> {
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = decoded.spec().clone();
                let samples = interleave(decoded);
                return Ok(Some((spec, samples)));
            }
            Err(SymphoniaError::DecodeError(error)) => {
                tracing::warn!(%error, "skipping an invalid Opus packet");
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn interleave(decoded: GenericAudioBufferRef<'_>) -> Vec<Sample> {
    let mut samples = Vec::with_capacity(decoded.samples_interleaved());
    decoded.copy_to_vec_interleaved(&mut samples);
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    fn opus_file() -> PathBuf {
        let path = std::env::temp_dir().join(format!("wiremann-{}.opus", Uuid::new_v4()));
        fs::write(&path, include_bytes!("fixtures/opus-tone.opus")).unwrap();
        path
    }

    #[test]
    fn decodes_opus_packets_from_ogg_into_playable_samples() {
        let path = opus_file();
        let mut source = OpusSource::open(&path).unwrap();

        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.sample_rate().get(), 48_000);
        let samples: Vec<_> = source.by_ref().collect();
        assert!(!samples.is_empty());
        assert!(samples.iter().all(|sample| sample.is_finite()));
        assert!(samples.iter().any(|sample| sample.abs() > 0.001));

        fs::remove_file(path).unwrap();
    }

    #[test]
    fn opus_source_supports_seek_and_resumes_decoding() {
        let path = opus_file();
        let mut source = OpusSource::open(&path).unwrap();

        source.try_seek(Duration::from_millis(40)).unwrap();
        assert!(source.next().is_some());

        fs::remove_file(path).unwrap();
    }
}
