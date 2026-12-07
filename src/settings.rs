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

pub fn normalize_music_source_path(path: &Path) -> Result<PathBuf, std::io::Error> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };

    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::Prefix(_) | std::path::Component::RootDir => {
                normalized.push(component.as_os_str());
            }
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::Normal(_) => normalized.push(component.as_os_str()),
        }
    }

    Ok(normalized)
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
    pub pending_music_source_removals: Vec<MusicSourceRemovalJournalEntry>,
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
            pending_music_source_removals: Vec::new(),
            lyrics: LyricsSettings::default(),
            artwork: ArtworkSettings::default(),
            privacy: PrivacySettings::default(),
            keyboard: KeyboardSettings::default(),
            advanced: AdvancedSettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MusicSourceRemovalJournalEntry {
    pub operation_id: String,
    pub source: PathBuf,
    pub registered_roots: Vec<PathBuf>,
    pub removed_track_ids: Vec<[u8; 16]>,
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
    pub theme_id: String,
    pub use_album_art_colors: bool,
    pub text_size_percent: u16,
    pub reduce_motion: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            theme_id: "wiremann_dark".to_string(),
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
                AudioFileType::Opus,
                AudioFileType::Aiff,
                AudioFileType::Mp2,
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
    Opus,
    Aiff,
    Mp2,
}

impl AudioFileType {
    pub const ALL: [Self; 9] = [
        Self::Mp3,
        Self::Flac,
        Self::Wav,
        Self::M4a,
        Self::Ogg,
        Self::Aac,
        Self::Opus,
        Self::Aiff,
        Self::Mp2,
    ];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Wav => "wav",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Aac => "aac",
            Self::Opus => "opus",
            Self::Aiff => "aiff",
            Self::Mp2 => "mp2",
        }
    }

    pub fn supports_extension(self, extension: &str) -> bool {
        match self {
            Self::Wav => ["wav", "wave"]
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension)),
            Self::M4a => ["m4a", "m4b"]
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension)),
            Self::Ogg => ["ogg", "oga"]
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension)),
            Self::Aiff => ["aiff", "aif"]
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(extension)),
            _ => self.extension().eq_ignore_ascii_case(extension),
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
    pub recovery_error: Option<String>,
    path: PathBuf,
}

impl SettingsStore {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, SettingsError> {
        let path = path.into();
        if !path.exists() {
            return Ok(Self {
                settings: Settings::default(),
                recovery_error: None,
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
        let mut normalized_folders = Vec::with_capacity(settings.library.folders.len());
        for folder in &settings.library.folders {
            let folder = normalize_music_source_path(folder)?;
            if !normalized_folders.contains(&folder) {
                normalized_folders.push(folder);
            }
        }
        settings.library.folders = normalized_folders;
        for operation in &mut settings.pending_music_source_removals {
            operation.source = normalize_music_source_path(&operation.source)?;
            let mut roots = Vec::with_capacity(operation.registered_roots.len());
            for root in &operation.registered_roots {
                let root = normalize_music_source_path(root)?;
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
            operation.registered_roots = roots;
        }

        Ok(Self {
            settings,
            recovery_error: None,
            path,
        })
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

    pub fn registered_music_sources(&self) -> &[PathBuf] {
        &self.settings.library.folders
    }

    pub fn pending_music_source_removals(&self) -> &[MusicSourceRemovalJournalEntry] {
        &self.settings.pending_music_source_removals
    }

    pub fn has_pending_music_source_removal(&self) -> bool {
        !self.settings.pending_music_source_removals.is_empty()
    }

    pub(crate) fn begin_music_source_removal(
        &mut self,
        operation: MusicSourceRemovalJournalEntry,
    ) -> Result<bool, SettingsError> {
        if self.has_pending_music_source_removal() {
            return Ok(false);
        }

        let source = normalize_music_source_path(&operation.source)?;
        if !self.settings.library.folders.contains(&source) {
            return Ok(false);
        }
        let mut operation = operation;
        operation.source = source;
        operation.registered_roots = operation
            .registered_roots
            .iter()
            .map(|root| normalize_music_source_path(root))
            .collect::<Result<Vec<_>, _>>()?;

        let previous_settings = self.settings.clone();
        self.settings.pending_music_source_removals.push(operation);
        if let Err(error) = self.save() {
            self.settings = previous_settings;
            return Err(error);
        }
        Ok(true)
    }

    pub(crate) fn complete_music_source_removal(
        &mut self,
        operation_id: &str,
    ) -> Result<bool, SettingsError> {
        let Some(operation_index) = self
            .settings
            .pending_music_source_removals
            .iter()
            .position(|operation| operation.operation_id == operation_id)
        else {
            return Ok(false);
        };

        let previous_settings = self.settings.clone();
        let operation = self
            .settings
            .pending_music_source_removals
            .remove(operation_index);
        if let Some(source_index) = self
            .settings
            .library
            .folders
            .iter()
            .position(|source| source == &operation.source)
        {
            self.settings.library.folders.remove(source_index);
        }
        if let Err(error) = self.save() {
            self.settings = previous_settings;
            return Err(error);
        }
        self.recovery_error = None;
        Ok(true)
    }

    pub fn register_music_source(&mut self, path: &Path) -> Result<bool, SettingsError> {
        let path = normalize_music_source_path(path)?;
        if self.settings.library.folders.contains(&path) {
            return Ok(false);
        }

        self.settings.library.folders.push(path);
        if let Err(error) = self.save() {
            self.settings.library.folders.pop();
            return Err(error);
        }
        Ok(true)
    }

    pub fn remove_music_source(&mut self, path: &Path) -> Result<bool, SettingsError> {
        let path = normalize_music_source_path(path)?;
        let Some(index) = self
            .settings
            .library
            .folders
            .iter()
            .position(|folder| folder == &path)
        else {
            return Ok(false);
        };

        let removed = self.settings.library.folders.remove(index);
        if let Err(error) = self.save() {
            self.settings.library.folders.insert(index, removed);
            return Err(error);
        }
        Ok(true)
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
mod music_source_tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!("wiremann-settings-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn popular_audio_formats_are_enabled_by_default() {
        let scan_file_types = LibrarySettings::default().scan_file_types;

        assert!(scan_file_types.contains(&AudioFileType::Opus));
        assert!(scan_file_types.contains(&AudioFileType::Aiff));
        assert!(scan_file_types.contains(&AudioFileType::Mp2));
    }

    #[test]
    fn normalizes_paths_without_requiring_them_to_exist() {
        let root = temp_dir();
        let path = root.join("music").join("..").join("missing");

        assert_eq!(
            normalize_music_source_path(&path).unwrap(),
            root.join("missing")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registration_deduplicates_normalized_paths_and_survives_reload() {
        let root = temp_dir();
        let settings_path = root.join("settings.ron");
        let mut store = SettingsStore::load(&settings_path).unwrap();
        let folder = root.join("music");

        assert!(store.register_music_source(&folder).unwrap());
        assert!(
            !store
                .register_music_source(&root.join("music").join("..").join("music"))
                .unwrap()
        );
        assert_eq!(store.registered_music_sources(), [folder.clone()]);

        let reloaded = SettingsStore::load(&settings_path).unwrap();
        assert_eq!(reloaded.registered_music_sources(), [folder]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_removal_journal_survives_reload_and_completes_atomically() {
        let root = temp_dir();
        let settings_path = root.join("settings.ron");
        let source = root.join("music");
        let nested = source.join("rock");
        let mut store = SettingsStore::load(&settings_path).unwrap();
        store.register_music_source(&source).unwrap();
        store.register_music_source(&nested).unwrap();

        let operation = MusicSourceRemovalJournalEntry {
            operation_id: "removal-1".to_string(),
            source: source.clone(),
            registered_roots: vec![source.clone(), nested.clone()],
            removed_track_ids: vec![[1; 16]],
        };
        assert!(store.begin_music_source_removal(operation).unwrap());
        assert_eq!(
            store.registered_music_sources(),
            [source.clone(), nested.clone()]
        );

        let mut reloaded = SettingsStore::load(&settings_path).unwrap();
        assert_eq!(reloaded.pending_music_source_removals().len(), 1);
        assert_eq!(
            reloaded.pending_music_source_removals()[0].removed_track_ids,
            [[1; 16]]
        );
        assert!(reloaded.complete_music_source_removal("removal-1").unwrap());
        assert_eq!(reloaded.registered_music_sources(), [nested.clone()]);
        assert!(!reloaded.has_pending_music_source_removal());

        let after_completion = SettingsStore::load(&settings_path).unwrap();
        assert_eq!(after_completion.registered_music_sources(), [nested]);
        assert!(!after_completion.has_pending_music_source_removal());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_journal_write_keeps_registered_source_and_no_pending_intent() {
        let root = temp_dir();
        let settings_path = root.join("missing").join("settings.ron");
        let source = root.join("music");
        let mut store = SettingsStore::load(&settings_path).unwrap();
        store.settings.library.folders.push(source.clone());
        let operation = MusicSourceRemovalJournalEntry {
            operation_id: "removal-failed".to_string(),
            source: source.clone(),
            registered_roots: vec![source.clone()],
            removed_track_ids: vec![],
        };

        assert!(store.begin_music_source_removal(operation).is_err());
        assert_eq!(store.registered_music_sources(), [source]);
        assert!(!store.has_pending_music_source_removal());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_journal_completion_keeps_intent_for_the_next_restart() {
        let root = temp_dir();
        let settings_path = root.join("settings.ron");
        let source = root.join("music");
        let mut store = SettingsStore::load(&settings_path).unwrap();
        store.register_music_source(&source).unwrap();
        store
            .begin_music_source_removal(MusicSourceRemovalJournalEntry {
                operation_id: "completion-failure".to_string(),
                source: source.clone(),
                registered_roots: vec![source.clone()],
                removed_track_ids: vec![[3; 16]],
            })
            .unwrap();

        store.path = root.join("missing").join("settings.ron");
        assert!(
            store
                .complete_music_source_removal("completion-failure")
                .is_err()
        );
        assert_eq!(store.registered_music_sources(), [source.clone()]);
        assert!(store.has_pending_music_source_removal());

        let reloaded = SettingsStore::load(&settings_path).unwrap();
        assert_eq!(reloaded.registered_music_sources(), [source]);
        assert!(reloaded.has_pending_music_source_removal());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn settings_without_registered_folders_load_with_an_empty_list() {
        let root = temp_dir();
        let settings_path = root.join("settings.ron");
        fs::write(&settings_path, "(schema_version: 3)").unwrap();

        let store = SettingsStore::load(&settings_path).unwrap();
        assert!(store.registered_music_sources().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_settings_write_does_not_change_registered_sources() {
        let root = temp_dir();
        let missing_parent = root.join("missing").join("settings.ron");
        let mut store = SettingsStore::load(&missing_parent).unwrap();

        assert!(store.register_music_source(&root.join("music")).is_err());
        assert!(store.registered_music_sources().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
