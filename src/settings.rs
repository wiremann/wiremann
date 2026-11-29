use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use gpui::Global;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("failed to read settings file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse settings RON: {0}")]
    Ron(#[from] ron::de::SpannedError),
    #[error("settings file uses unsupported schema version {0}")]
    UnsupportedVersion(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub playback: PlaybackSettings,
    pub audio: AudioSettings,
    pub library: LibrarySettings,
    pub lyrics: LyricsSettings,
    pub artwork: ArtworkSettings,
    pub privacy: PrivacySettings,
    pub keyboard: KeyboardSettings,
    pub advanced: AdvancedSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            playback: PlaybackSettings::default(),
            audio: AudioSettings::default(),
            library: LibrarySettings::default(),
            lyrics: LyricsSettings::default(),
            artwork: ArtworkSettings::default(),
            privacy: PrivacySettings::default(),
            keyboard: KeyboardSettings::default(),
            advanced: AdvancedSettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub startup_destination: StartupDestination,
    pub resume_playback: bool,
    pub remember_window_size_and_position: bool,
    pub remember_layout: bool,
    pub system_media_integration: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            startup_destination: StartupDestination::Player,
            resume_playback: true,
            remember_window_size_and_position: true,
            remember_layout: true,
            system_media_integration: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupDestination {
    #[default]
    Player,
    LibraryHome,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme: ThemePreference,
    pub use_album_art_colors: bool,
    pub text_size_percent: u16,
    pub reduce_motion: bool,
    pub high_contrast: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            use_album_art_colors: false,
            text_size_percent: 100,
            reduce_motion: false,
            high_contrast: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackSettings {
    pub seek_amount_seconds: u16,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            seek_amount_seconds: 10,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub output_device_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySettings {
    pub folders: Vec<PathBuf>,
    pub remember_sorting_choices: bool,
    pub scan_file_types: BTreeSet<AudioFileType>,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            remember_sorting_choices: true,
            scan_file_types: BTreeSet::from([
                AudioFileType::Mp3,
                AudioFileType::Flac,
                AudioFileType::Wav,
                AudioFileType::M4a,
                AudioFileType::Ogg,
            ]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AudioFileType {
    Mp3,
    Flac,
    Wav,
    M4a,
    Ogg,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsSettings {
    pub fetch_online: bool,
    pub providers: Vec<LyricsProviderPreference>,
    pub sync_adjustment_ms: i16,
}

impl Default for LyricsSettings {
    fn default() -> Self {
        Self {
            fetch_online: true,
            providers: vec![
                LyricsProviderPreference {
                    provider: LyricsProvider::Youly,
                    enabled: true,
                },
                LyricsProviderPreference {
                    provider: LyricsProvider::Lrclib,
                    enabled: true,
                },
            ],
            sync_adjustment_ms: 80,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsProviderPreference {
    pub provider: LyricsProvider,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsProvider {
    Youly,
    Lrclib,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArtworkSettings {
    pub fetch_online: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub allow_online_lookups: bool,
    pub collect_listening_statistics: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            allow_online_lookups: true,
            collect_listening_statistics: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardSettings {
    pub binding_overrides: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedSettings {
    pub image_cache_capacity_mb: u16,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            image_cache_capacity_mb: 256,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SettingsStore {
    pub settings: Settings,
    path: PathBuf,
}

impl SettingsStore {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, SettingsError> {
        let path = path.into();
        if !path.exists() {
            return Ok(Self {
                settings: Settings::default(),
                path,
            });
        }

        let data = fs::read_to_string(&path)?;
        let mut settings: Settings = ron::from_str(&data)?;
        if settings.schema_version > SETTINGS_SCHEMA_VERSION {
            return Err(SettingsError::UnsupportedVersion(settings.schema_version));
        }
        if settings.schema_version < SETTINGS_SCHEMA_VERSION {
            settings.schema_version = SETTINGS_SCHEMA_VERSION;
        }

        Ok(Self { settings, path })
    }

    pub fn save(&mut self) -> Result<(), SettingsError> {
        self.settings.schema_version = SETTINGS_SCHEMA_VERSION;
        let data = ron::ser::to_string_pretty(&self.settings, ron::ser::PrettyConfig::default())
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let temporary_path = self.path.with_extension("ron.tmp");

        {
            let mut file = fs::File::create(&temporary_path)?;
            file.write_all(data.as_bytes())?;
            file.sync_all()?;
        }

        fs::rename(temporary_path, &self.path)?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Global for SettingsStore {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_through_ron() {
        let original = Settings::default();
        let ron = ron::ser::to_string(&original).unwrap();
        let decoded: Settings = ron::from_str(&ron).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn missing_fields_use_current_defaults() {
        let decoded: Settings = ron::from_str("(schema_version: 1)").unwrap();
        assert_eq!(decoded, Settings::default());
    }
}
