use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use gpui::Global;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SETTINGS_SCHEMA_VERSION: u32 = 3;
pub const IMAGE_CACHE_ITEM_CAPACITIES: [u16; 7] = [32, 64, 128, 256, 512, 1024, 2048];

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("failed to read settings file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse settings RON: {0}")]
    Ron(#[from] ron::de::SpannedError),
    #[error("failed to serialize settings RON: {0}")]
    Serialize(#[from] ron::Error),
    #[error("settings file uses unsupported schema version {0}")]
    UnsupportedVersion(u32),
    #[error("keyboard bindings file uses unsupported schema version {0}")]
    UnsupportedKeyboardBindingsVersion(u32),
    #[error("invalid keyboard binding {binding:?} for action {action:?}")]
    InvalidKeyboardBinding { action: String, binding: String },
}

fn write_atomic(path: &Path, data: &str) -> Result<(), SettingsError> {
    let temporary_path = path.with_extension("ron.tmp");
    {
        let mut file = fs::File::create(&temporary_path)?;
        file.write_all(data.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(temporary_path, path)?;
    Ok(())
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
    #[serde(skip_serializing)]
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
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            use_album_art_colors: false,
            text_size_percent: 100,
            reduce_motion: false,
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
    pub sort_choices: BTreeMap<LibrarySortCollection, SortPreference>,
    pub scan_file_types: BTreeSet<AudioFileType>,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            remember_sorting_choices: true,
            sort_choices: BTreeMap::new(),
            scan_file_types: BTreeSet::from([
                AudioFileType::Mp3,
                AudioFileType::Flac,
                AudioFileType::Wav,
                AudioFileType::M4a,
                AudioFileType::Ogg,
                AudioFileType::Aac,
            ]),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum LibrarySortCollection {
    Tracks,
    Albums,
    Artists,
    Playlists,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum LibrarySortField {
    Title,
    Artist,
    Album,
    Duration,
    FileName,
    Name,
    TrackCount,
    AlbumCount,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SortPreference {
    pub field: LibrarySortField,
    pub descending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AudioFileType {
    Mp3,
    Flac,
    Wav,
    M4a,
    Ogg,
    Aac,
}

impl AudioFileType {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Wav => "wav",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Aac => "aac",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsSettings {
    pub fetch_online: bool,
    pub providers: Vec<LyricsProviderPreference>,
    pub sync_adjustment_ms: i16,
}

impl LyricsSettings {
    pub fn enabled_providers(&self) -> Vec<LyricsProvider> {
        self.providers
            .iter()
            .filter(|preference| preference.enabled)
            .map(|preference| preference.provider)
            .collect()
    }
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

#[derive(Clone, Debug)]
pub struct KeyboardBindingsStore {
    pub settings: KeyboardSettings,
    path: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct KeyboardBindingsFile {
    schema_version: u32,
    binding_overrides: BTreeMap<String, Vec<String>>,
}

impl KeyboardBindingsStore {
    pub fn load(
        path: impl Into<PathBuf>,
        fallback: KeyboardSettings,
    ) -> Result<Self, SettingsError> {
        let path = path.into();
        let migrate_legacy_settings = !path.exists() && !fallback.binding_overrides.is_empty();
        let settings = if path.exists() {
            let contents = fs::read_to_string(&path)?;
            let file: KeyboardBindingsFile = ron::from_str(&contents)?;
            if file.schema_version > 1 {
                return Err(SettingsError::UnsupportedKeyboardBindingsVersion(
                    file.schema_version,
                ));
            }
            KeyboardSettings {
                binding_overrides: file.binding_overrides,
            }
        } else {
            fallback
        };
        validate_keyboard_bindings(&settings)?;
        let mut store = Self { settings, path };
        if migrate_legacy_settings {
            store.save()?;
        }
        Ok(store)
    }

    pub fn save(&mut self) -> Result<(), SettingsError> {
        validate_keyboard_bindings(&self.settings)?;
        let file = KeyboardBindingsFile {
            schema_version: 1,
            binding_overrides: self.settings.binding_overrides.clone(),
        };
        let data = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default())?;
        write_atomic(&self.path, &data)?;
        Ok(())
    }
}

impl Global for KeyboardBindingsStore {}

fn validate_keyboard_bindings(settings: &KeyboardSettings) -> Result<(), SettingsError> {
    for (action, bindings) in &settings.binding_overrides {
        for binding in bindings {
            if binding.trim().is_empty() || gpui::Keystroke::parse(binding).is_err() {
                return Err(SettingsError::InvalidKeyboardBinding {
                    action: action.clone(),
                    binding: binding.clone(),
                });
            }
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedSettings {
    #[serde(alias = "image_cache_capacity_mb")]
    pub image_cache_capacity_items: u16,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            image_cache_capacity_items: 256,
        }
    }
}

impl AdvancedSettings {
    pub const fn cache_capacity_index(&self) -> usize {
        match self.image_cache_capacity_items {
            32 => 0,
            64 => 1,
            128 => 2,
            256 => 3,
            512 => 4,
            1024 => 5,
            2048 => 6,
            _ => 3,
        }
    }

    pub const fn image_cache_capacity_label(index: usize) -> &'static str {
        match index {
            0 => "2–32 MB",
            1 => "4–64 MB",
            2 => "8–128 MB",
            3 => "16–256 MB",
            4 => "32–512 MB",
            5 => "64–1,024 MB",
            _ => "128–2,048 MB",
        }
    }

    pub const fn capacity_for_index(index: usize) -> u16 {
        IMAGE_CACHE_ITEM_CAPACITIES[if index < IMAGE_CACHE_ITEM_CAPACITIES.len() {
            index
        } else {
            IMAGE_CACHE_ITEM_CAPACITIES.len() - 1
        }]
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
            if settings.schema_version < 2 {
                settings.library.scan_file_types.insert(AudioFileType::Aac);
            }
            settings.schema_version = SETTINGS_SCHEMA_VERSION;
        }
        settings.validate();

        Ok(Self { settings, path })
    }

    pub fn save(&mut self) -> Result<(), SettingsError> {
        self.settings.schema_version = SETTINGS_SCHEMA_VERSION;
        self.settings.validate();
        let data = ron::ser::to_string_pretty(&self.settings, ron::ser::PrettyConfig::default())?;
        write_atomic(&self.path, &data)?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Settings {
    fn validate(&mut self) {
        self.appearance.text_size_percent = self.appearance.text_size_percent.clamp(75, 150);
        self.playback.seek_amount_seconds = match self.playback.seek_amount_seconds {
            5 | 10 | 15 | 30 => self.playback.seek_amount_seconds,
            _ => PlaybackSettings::default().seek_amount_seconds,
        };
        self.lyrics.sync_adjustment_ms = self.lyrics.sync_adjustment_ms.clamp(-500, 500);
        if !IMAGE_CACHE_ITEM_CAPACITIES.contains(&self.advanced.image_cache_capacity_items) {
            self.advanced.image_cache_capacity_items =
                AdvancedSettings::default().image_cache_capacity_items;
        }
    }
}

impl Global for SettingsStore {}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_settings_path() -> PathBuf {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "wiremann-settings-{}-{timestamp}.ron",
            std::process::id()
        ))
    }

    #[test]
    fn settings_round_trip_through_ron() {
        let mut original = Settings::default();
        original.library.sort_choices.insert(
            LibrarySortCollection::Tracks,
            SortPreference {
                field: LibrarySortField::Duration,
                descending: true,
            },
        );
        let ron = ron::ser::to_string(&original).unwrap();
        let decoded: Settings = ron::from_str(&ron).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn missing_fields_use_current_defaults() {
        let decoded: Settings =
            ron::from_str(&format!("(schema_version: {SETTINGS_SCHEMA_VERSION})")).unwrap();
        assert_eq!(decoded, Settings::default());
    }

    #[test]
    fn removed_high_contrast_field_is_ignored_when_loading_older_settings() {
        let decoded: Settings =
            ron::from_str("(schema_version: 1, appearance: (high_contrast: true))").unwrap();

        assert_eq!(decoded.appearance, AppearanceSettings::default());
    }

    #[test]
    fn settings_store_persists_updates_atomically() {
        let path = temporary_settings_path();
        let mut store = SettingsStore {
            settings: Settings::default(),
            path: path.clone(),
        };
        store.settings.general.resume_playback = false;

        store.save().unwrap();
        let loaded = SettingsStore::load(&path).unwrap();

        assert_eq!(loaded.settings, store.settings);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn settings_store_rejects_future_versions_without_overwriting_them() {
        let path = temporary_settings_path();
        let contents = "(schema_version: 4)";
        fs::write(&path, contents).unwrap();

        assert!(matches!(
            SettingsStore::load(&path),
            Err(SettingsError::UnsupportedVersion(4))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn settings_store_migrates_existing_scan_formats() {
        let path = temporary_settings_path();
        let mut settings = Settings::default();
        settings.schema_version = 1;
        settings.library.scan_file_types.remove(&AudioFileType::Aac);
        fs::write(&path, ron::ser::to_string(&settings).unwrap()).unwrap();

        let loaded = SettingsStore::load(&path).unwrap();

        assert_eq!(loaded.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert!(
            loaded
                .settings
                .library
                .scan_file_types
                .contains(&AudioFileType::Aac)
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn enabled_lyrics_providers_keep_the_saved_priority_order() {
        let settings = LyricsSettings {
            fetch_online: true,
            providers: vec![
                LyricsProviderPreference {
                    provider: LyricsProvider::Lrclib,
                    enabled: true,
                },
                LyricsProviderPreference {
                    provider: LyricsProvider::Youly,
                    enabled: false,
                },
                LyricsProviderPreference {
                    provider: LyricsProvider::Youly,
                    enabled: true,
                },
            ],
            sync_adjustment_ms: 80,
        };

        assert_eq!(
            settings.enabled_providers(),
            vec![LyricsProvider::Lrclib, LyricsProvider::Youly]
        );
    }

    #[test]
    fn advanced_cache_setting_migrates_existing_mb_value_as_item_capacity() {
        let path = temporary_settings_path();
        fs::write(
            &path,
            "(schema_version: 2, advanced: (image_cache_capacity_mb: 512))",
        )
        .unwrap();

        let loaded = SettingsStore::load(&path).unwrap();

        assert_eq!(loaded.settings.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(loaded.settings.advanced.image_cache_capacity_items, 512);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn cache_profile_labels_match_capacity_and_defaults() {
        let defaults = AdvancedSettings::default();
        assert_eq!(defaults.cache_capacity_index(), 3);
        assert_eq!(AdvancedSettings::capacity_for_index(0), 32);
        assert_eq!(AdvancedSettings::image_cache_capacity_label(3), "16–256 MB");
        assert_eq!(AdvancedSettings::capacity_for_index(99), 2048);

        let labels = (0..IMAGE_CACHE_ITEM_CAPACITIES.len())
            .map(AdvancedSettings::image_cache_capacity_label)
            .collect::<Vec<_>>();
        assert_eq!(
            labels,
            [
                "2–32 MB",
                "4–64 MB",
                "8–128 MB",
                "16–256 MB",
                "32–512 MB",
                "64–1,024 MB",
                "128–2,048 MB",
            ]
        );
    }

    #[test]
    fn keyboard_bindings_migrate_to_their_own_atomic_ron_file() {
        let settings_path = temporary_settings_path();
        let keybindings_path = settings_path.with_file_name(format!(
            "{}-keybindings.ron",
            settings_path.file_stem().unwrap().to_string_lossy()
        ));
        fs::write(
            &settings_path,
            r#"(schema_version: 3, keyboard: (binding_overrides: {"play_pause": ["ctrl-p"]}))"#,
        )
        .unwrap();

        let mut settings = SettingsStore::load(&settings_path).unwrap();
        let mut keybindings =
            KeyboardBindingsStore::load(&keybindings_path, settings.settings.keyboard.clone())
                .unwrap();
        assert_eq!(
            keybindings.settings.binding_overrides["play_pause"],
            ["ctrl-p"]
        );

        keybindings
            .settings
            .binding_overrides
            .insert("play_pause".to_string(), vec!["alt-p".to_string()]);
        keybindings.save().unwrap();
        settings.save().unwrap();

        let saved_settings = fs::read_to_string(&settings_path).unwrap();
        let saved_keybindings = fs::read_to_string(&keybindings_path).unwrap();
        assert!(!saved_settings.contains("binding_overrides"));
        assert!(saved_keybindings.contains("alt-p"));
        let loaded =
            KeyboardBindingsStore::load(&keybindings_path, KeyboardSettings::default()).unwrap();
        assert_eq!(loaded.settings.binding_overrides["play_pause"], ["alt-p"]);

        fs::remove_file(settings_path).unwrap();
        fs::remove_file(keybindings_path).unwrap();
    }

    #[test]
    fn keyboard_bindings_reject_invalid_keystrokes() {
        let path = temporary_settings_path();
        let mut store = KeyboardBindingsStore::load(&path, KeyboardSettings::default()).unwrap();
        store
            .settings
            .binding_overrides
            .insert("play_pause".to_string(), vec![" ".to_string()]);

        assert!(matches!(
            store.save(),
            Err(SettingsError::InvalidKeyboardBinding { .. })
        ));
        assert!(!path.exists());
    }
}
