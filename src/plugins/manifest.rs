use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use semver::Version;
use serde::Deserialize;
use wiremann_plugin_api::{ABI_REVISION, API_VERSION, EventTopic, TARGET_TRIPLE};

use super::manager::PluginLoadFailure;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    id: String,
    name: String,
    version: String,
    author: Option<String>,
    description: Option<String>,
    icon: Option<PathBuf>,
    action_label: Option<String>,
    api_version: u32,
    abi_revision: u32,
    target: String,
    library: PathBuf,
    events: Vec<RawEventTopic>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawEventTopic {
    TrackChanged,
    PlaybackStateChanged,
    PlaybackProgress,
    QueueChanged,
    LibraryChanged,
    PlaylistChanged,
    FavoritesChanged,
    ScanProgress,
    CommandInvoked,
}

#[derive(Debug)]
pub(super) struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub icon_path: Option<PathBuf>,
    pub action_label: Option<String>,
    pub events: Vec<EventTopic>,
    pub library_path: PathBuf,
}

pub(super) fn read_and_validate(package_dir: &Path) -> Result<PluginManifest, PluginLoadFailure> {
    let manifest_path = package_dir.join("wiremann-plugin.toml");
    let raw = fs::read_to_string(&manifest_path).map_err(|error| {
        PluginLoadFailure::new(
            manifest_path.clone(),
            format!("cannot read plugin manifest: {error}"),
        )
    })?;
    let raw: RawManifest = toml::from_str(&raw).map_err(|error| {
        PluginLoadFailure::new(
            manifest_path.clone(),
            format!("invalid plugin manifest: {error}"),
        )
    })?;

    validate_id(&raw.id).map_err(|error| {
        PluginLoadFailure::new(manifest_path.clone(), format!("invalid plugin id: {error}"))
    })?;
    validate_text("name", &raw.name)
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;
    let author = raw
        .author
        .as_deref()
        .map(|author| validate_text("author", author).map(|()| author.to_owned()))
        .transpose()
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;
    let description = raw
        .description
        .as_deref()
        .map(|description| {
            validate_text("description", description).map(|()| description.to_owned())
        })
        .transpose()
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;
    let action_label = raw
        .action_label
        .as_deref()
        .map(|label| validate_text("action_label", label).map(|()| label.to_owned()))
        .transpose()
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;
    validate_version(&raw.version)
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;

    let directory_id = package_dir
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    if directory_id != Some(raw.id.as_str()) {
        return Err(PluginLoadFailure::new(
            manifest_path.clone(),
            "plugin ID must match its parent directory".to_owned(),
        ));
    }
    if package_dir.file_name().and_then(|name| name.to_str()) != Some(raw.version.as_str()) {
        return Err(PluginLoadFailure::new(
            manifest_path.clone(),
            "plugin version must match its package directory".to_owned(),
        ));
    }

    if raw.api_version != API_VERSION {
        return Err(PluginLoadFailure::new(
            manifest_path.clone(),
            format!(
                "unsupported plugin API version {}; host supports {}",
                raw.api_version, API_VERSION
            ),
        ));
    }
    if raw.abi_revision != ABI_REVISION {
        return Err(PluginLoadFailure::new(
            manifest_path.clone(),
            format!(
                "plugin ABI revision {} does not match host revision {}",
                raw.abi_revision, ABI_REVISION
            ),
        ));
    }
    if raw.target != TARGET_TRIPLE {
        return Err(PluginLoadFailure::new(
            manifest_path.clone(),
            format!(
                "plugin target {} does not match host target {}",
                raw.target, TARGET_TRIPLE
            ),
        ));
    }

    validate_library_path(&raw.library).map_err(|error| {
        PluginLoadFailure::new(
            manifest_path.clone(),
            format!("invalid library path: {error}"),
        )
    })?;
    let icon_path = raw
        .icon
        .as_deref()
        .map(|icon| resolve_icon_path(package_dir, icon))
        .transpose()
        .map_err(|error| PluginLoadFailure::new(manifest_path.clone(), error))?;

    if raw.events.is_empty() {
        return Err(PluginLoadFailure::new(
            manifest_path,
            "plugin must declare at least one event topic".to_owned(),
        ));
    }
    let events = raw
        .events
        .into_iter()
        .map(|event| match event {
            RawEventTopic::TrackChanged => EventTopic::TrackChanged,
            RawEventTopic::PlaybackStateChanged => EventTopic::PlaybackStateChanged,
            RawEventTopic::PlaybackProgress => EventTopic::PlaybackProgress,
            RawEventTopic::QueueChanged => EventTopic::QueueChanged,
            RawEventTopic::LibraryChanged => EventTopic::LibraryChanged,
            RawEventTopic::PlaylistChanged => EventTopic::PlaylistChanged,
            RawEventTopic::FavoritesChanged => EventTopic::FavoritesChanged,
            RawEventTopic::ScanProgress => EventTopic::ScanProgress,
            RawEventTopic::CommandInvoked => EventTopic::CommandInvoked,
        })
        .collect();

    Ok(PluginManifest {
        id: raw.id,
        name: raw.name,
        version: raw.version,
        author,
        description,
        icon_path,
        action_label,
        events,
        library_path: raw.library,
    })
}

fn resolve_icon_path(package_dir: &Path, icon: &Path) -> Result<PathBuf, String> {
    if icon.as_os_str().is_empty()
        || icon
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("plugin icon must be a package-relative path".to_owned());
    }

    let package_root = package_dir
        .canonicalize()
        .map_err(|error| format!("cannot resolve plugin package directory for icon: {error}"))?;
    let icon_path = package_dir
        .join(icon)
        .canonicalize()
        .map_err(|error| format!("cannot resolve plugin icon: {error}"))?;
    if !icon_path.starts_with(package_root) {
        return Err("plugin icon resolves outside its package".to_owned());
    }
    Ok(icon_path)
}

pub(super) fn validate_id(id: &str) -> Result<(), String> {
    let segments = id.split('.');
    let segments: Vec<_> = segments.collect();
    if segments.len() < 2
        || segments.iter().any(|segment| {
            segment.is_empty()
                || !segment.as_bytes()[0].is_ascii_lowercase()
                || !segment
                    .as_bytes()
                    .last()
                    .is_some_and(u8::is_ascii_alphanumeric)
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
    {
        return Err("expected a reverse-DNS identifier using lowercase ASCII".to_owned());
    }
    Ok(())
}

pub(super) fn validate_text(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(format!("plugin {field} must be non-empty printable text"));
    }
    Ok(())
}

pub(super) fn validate_version(version: &str) -> Result<(), String> {
    Version::parse(version)
        .map(|_| ())
        .map_err(|error| format!("invalid plugin SemVer {version:?}: {error}"))
}

pub(super) fn validate_library_path(path: &Path) -> Result<(), String> {
    let components: Vec<_> = path.components().collect();
    if components.len() != 2
        || components[0] != Component::Normal("lib".as_ref())
        || !matches!(components[1], Component::Normal(_))
    {
        return Err("expected a package-relative lib/<filename> path".to_owned());
    }

    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "library filename must be UTF-8".to_owned())?;
    if Path::new(filename).extension().and_then(|ext| ext.to_str())
        != Some(std::env::consts::DLL_EXTENSION)
    {
        return Err(format!(
            "library filename must use the current platform extension .{}",
            std::env::consts::DLL_EXTENSION
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        sync::atomic::{AtomicU64, Ordering},
    };

    use super::read_and_validate;

    static NEXT_TEST: AtomicU64 = AtomicU64::new(0);

    fn write_manifest(package_dir: &Path, contents: &str) {
        fs::create_dir_all(package_dir).unwrap();
        fs::write(package_dir.join("wiremann-plugin.toml"), contents).unwrap();
    }

    fn manifest() -> String {
        format!(
            r#"
id = "org.example.logger"
name = "Logger"
version = "1.0.0"
author = "Wiremann"
description = "Test plugin"
api_version = 1
abi_revision = {}
target = "{}"
library = "lib/logger.{}"
events = ["track_changed", "playback_state_changed"]
"#,
            wiremann_plugin_api::ABI_REVISION,
            wiremann_plugin_api::TARGET_TRIPLE,
            std::env::consts::DLL_EXTENSION
        )
    }

    #[test]
    fn validates_manifest_before_library_loading() {
        let id = NEXT_TEST.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "wiremann-manifest-test-{}-{id}",
            std::process::id()
        ));
        let package_dir = root.join("org.example.logger/1.0.0");
        write_manifest(&package_dir, &manifest());
        let parsed = read_and_validate(&package_dir).unwrap();
        assert_eq!(parsed.id, "org.example.logger");
        assert_eq!(parsed.events.len(), 2);
        assert_eq!(parsed.author.as_deref(), Some("Wiremann"));
        assert_eq!(parsed.description.as_deref(), Some("Test plugin"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_missing_or_malformed_manifest() {
        let root =
            std::env::temp_dir().join(format!("wiremann-missing-manifest-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        assert!(read_and_validate(&root).is_err());
        fs::write(root.join("wiremann-plugin.toml"), "id = [").unwrap();
        assert!(read_and_validate(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_abi_target_and_path_mismatches() {
        let root =
            std::env::temp_dir().join(format!("wiremann-invalid-manifest-{}", std::process::id()));
        let package_dir = root.join("org.example.logger/1.0.0");
        for contents in [
            manifest().replace("api_version = 1", "api_version = 2"),
            manifest().replace(
                &format!("abi_revision = {}", wiremann_plugin_api::ABI_REVISION),
                &format!("abi_revision = {}", wiremann_plugin_api::ABI_REVISION + 1),
            ),
            manifest().replace(
                &format!("target = \"{}\"", wiremann_plugin_api::TARGET_TRIPLE),
                &format!(
                    "target = \"{}\"",
                    if wiremann_plugin_api::TARGET_TRIPLE == "aarch64-unknown-linux-gnu" {
                        "x86_64-unknown-linux-gnu"
                    } else {
                        "aarch64-unknown-linux-gnu"
                    }
                ),
            ),
            manifest().replace("lib/logger.", "../logger."),
            format!("{}\nunknown = true", manifest()),
        ] {
            write_manifest(&package_dir, &contents);
            assert!(read_and_validate(&package_dir).is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_invalid_ids_versions_and_package_directory_names() {
        let root = std::env::temp_dir().join(format!(
            "wiremann-invalid-plugin-metadata-{}",
            std::process::id()
        ));
        let package_dir = root.join("org.example.logger/1.0.0");
        for contents in [
            manifest().replace("org.example.logger", "Org.example.logger"),
            manifest().replace("version = \"1.0.0\"", "version = \"1.0\""),
        ] {
            write_manifest(&package_dir, &contents);
            assert!(read_and_validate(&package_dir).is_err());
        }

        let mismatched_package = root.join("org.example.logger/2.0.0");
        write_manifest(&mismatched_package, &manifest());
        assert!(read_and_validate(&mismatched_package).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
