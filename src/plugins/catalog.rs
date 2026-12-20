use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    time::Duration,
};

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tar::{Archive, EntryType};
use wiremann_plugin_api::{ABI_REVISION, API_VERSION, BUILD_HASH, TARGET_TRIPLE};

use super::manifest::{validate_id, validate_text, validate_version};

const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/wiremann/plugin-registry/main/catalog.json";
const MAX_CATALOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 100 * 1024 * 1024;
const MAX_PACKAGE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 8;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum PluginCatalogError {
    #[error("plugin catalog request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("plugin catalog response could not be read: {0}")]
    Io(#[from] std::io::Error),
    #[error("plugin catalog is invalid: {0}")]
    InvalidCatalog(String),
    #[error("plugin package is invalid: {0}")]
    InvalidPackage(String),
    #[error("plugin archive checksum does not match the catalog")]
    ChecksumMismatch,
    #[error("plugin {0} version {1} is already installed")]
    AlreadyInstalled(String, String),
}

#[derive(Debug, Deserialize)]
pub struct PluginCatalog {
    pub schema_version: u32,
    pub plugins: Vec<PluginListing>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PluginListing {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub source: PluginSource,
    pub wiremann_major: u64,
    pub artifacts: Vec<PluginArtifact>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PluginSource {
    Official,
    Community,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PluginArtifact {
    pub wiremann_version: String,
    pub target: String,
    pub api_version: u32,
    pub abi_revision: u32,
    pub build_hash: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct CompatiblePlugin {
    pub listing: PluginListing,
    pub artifact: PluginArtifact,
}

impl PluginCatalog {
    pub fn fetch() -> Result<Self, PluginCatalogError> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("Wiremann/", env!("CARGO_PKG_VERSION")))
            .timeout(REQUEST_TIMEOUT)
            .https_only(true)
            .build()?;
        let response = client.get(CATALOG_URL).send()?.error_for_status()?;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_CATALOG_BYTES)
        {
            return Err(PluginCatalogError::InvalidCatalog(
                "catalog exceeds the 4 MiB limit".to_owned(),
            ));
        }

        let mut bytes = Vec::new();
        response
            .take(MAX_CATALOG_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_CATALOG_BYTES {
            return Err(PluginCatalogError::InvalidCatalog(
                "catalog exceeds the 4 MiB limit".to_owned(),
            ));
        }

        let catalog: Self = serde_json::from_slice(&bytes)
            .map_err(|error| PluginCatalogError::InvalidCatalog(error.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    #[must_use]
    pub fn compatible_plugins(&self) -> Vec<CompatiblePlugin> {
        let host_version = semver::Version::parse(env!("CARGO_PKG_VERSION"))
            .expect("Wiremann package version is valid");
        self.plugins
            .iter()
            .filter(|plugin| plugin.wiremann_major == host_version.major)
            .filter_map(|plugin| {
                plugin
                    .artifacts
                    .iter()
                    .find(|artifact| artifact_matches_host(artifact, host_version.major))
                    .map(|artifact| CompatiblePlugin {
                        listing: plugin.clone(),
                        artifact: artifact.clone(),
                    })
            })
            .collect()
    }

    fn validate(&self) -> Result<(), PluginCatalogError> {
        if self.schema_version != 1 {
            return Err(PluginCatalogError::InvalidCatalog(format!(
                "unsupported schema version {}",
                self.schema_version
            )));
        }
        if self.plugins.len() > 500 {
            return Err(PluginCatalogError::InvalidCatalog(
                "catalog contains more than 500 plugins".to_owned(),
            ));
        }

        let mut ids = HashSet::new();
        for plugin in &self.plugins {
            validate_id(&plugin.id).map_err(PluginCatalogError::InvalidCatalog)?;
            validate_text("name", &plugin.name).map_err(PluginCatalogError::InvalidCatalog)?;
            validate_version(&plugin.version).map_err(PluginCatalogError::InvalidCatalog)?;
            if plugin.id.len() > 128
                || plugin.name.chars().count() > 128
                || plugin.version.len() > 80
                || plugin
                    .author
                    .as_deref()
                    .is_some_and(|value| value.chars().count() > 128)
                || plugin
                    .description
                    .as_deref()
                    .is_some_and(|value| value.chars().count() > 1024)
            {
                return Err(PluginCatalogError::InvalidCatalog(format!(
                    "plugin {} has metadata that exceeds the size limits",
                    plugin.id
                )));
            }
            if plugin
                .author
                .as_deref()
                .is_some_and(|value| validate_text("author", value).is_err())
                || plugin
                    .description
                    .as_deref()
                    .is_some_and(|value| validate_text("description", value).is_err())
            {
                return Err(PluginCatalogError::InvalidCatalog(format!(
                    "plugin {} has invalid text metadata",
                    plugin.id
                )));
            }
            if let Some(icon_url) = &plugin.icon_url {
                if icon_url.len() > 2048 {
                    return Err(PluginCatalogError::InvalidCatalog(format!(
                        "plugin {} has an icon URL that exceeds the size limit",
                        plugin.id
                    )));
                }
                validate_https_url(icon_url).map_err(PluginCatalogError::InvalidCatalog)?;
            }
            if !ids.insert(&plugin.id) {
                return Err(PluginCatalogError::InvalidCatalog(format!(
                    "duplicate plugin ID {}",
                    plugin.id
                )));
            }
            if plugin.artifacts.is_empty() || plugin.artifacts.len() > 64 {
                return Err(PluginCatalogError::InvalidCatalog(format!(
                    "plugin {} must have between 1 and 64 artifacts",
                    plugin.id
                )));
            }

            for artifact in &plugin.artifacts {
                let host_version = semver::Version::parse(&artifact.wiremann_version)
                    .map_err(|error| PluginCatalogError::InvalidCatalog(error.to_string()))?;
                if host_version.major != plugin.wiremann_major {
                    return Err(PluginCatalogError::InvalidCatalog(format!(
                        "artifact Wiremann version does not match {} compatibility line",
                        plugin.id
                    )));
                }
                if artifact.target.is_empty()
                    || artifact.target.len() > 128
                    || artifact.target.chars().any(char::is_control)
                {
                    return Err(PluginCatalogError::InvalidCatalog(format!(
                        "plugin {} has an invalid artifact target",
                        plugin.id
                    )));
                }
                parse_build_hash(&artifact.build_hash)
                    .map_err(PluginCatalogError::InvalidCatalog)?;
                let checksum = hex::decode(&artifact.sha256).map_err(|error| {
                    PluginCatalogError::InvalidCatalog(format!(
                        "plugin {} has an invalid SHA-256 checksum: {error}",
                        plugin.id
                    ))
                })?;
                if checksum.len() != 32 {
                    return Err(PluginCatalogError::InvalidCatalog(format!(
                        "plugin {} has an invalid SHA-256 checksum length",
                        plugin.id
                    )));
                }
                validate_https_url(&artifact.url).map_err(PluginCatalogError::InvalidCatalog)?;
            }
        }
        Ok(())
    }
}

impl CompatiblePlugin {
    #[must_use]
    pub fn icon_url(&self) -> Option<String> {
        self.listing.icon_url.clone().or_else(|| {
            let artifact_url = reqwest::Url::parse(&self.artifact.url).ok()?;
            if artifact_url.host_str() != Some("github.com") {
                return None;
            }
            let mut segments = artifact_url.path_segments()?;
            let owner = segments.next()?;
            let repository = segments.next()?;
            if segments.next()? != "releases" || segments.next()? != "download" {
                return None;
            }

            Some(format!(
                "https://raw.githubusercontent.com/{owner}/{repository}/v{}/plugin/icon.png",
                self.listing.version
            ))
        })
    }

    pub fn install(&self, plugin_root: &Path) -> Result<PathBuf, PluginCatalogError> {
        validate_id(&self.listing.id).map_err(PluginCatalogError::InvalidPackage)?;
        validate_version(&self.listing.version).map_err(PluginCatalogError::InvalidPackage)?;
        if !artifact_matches_host(&self.artifact, self.listing.wiremann_major) {
            return Err(PluginCatalogError::InvalidPackage(
                "catalog artifact is incompatible with this Wiremann build".to_owned(),
            ));
        }
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("Wiremann/", env!("CARGO_PKG_VERSION")))
            .timeout(REQUEST_TIMEOUT)
            .https_only(true)
            .build()?;
        let response = client.get(&self.artifact.url).send()?.error_for_status()?;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_ARCHIVE_BYTES)
        {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive exceeds the 100 MiB limit".to_owned(),
            ));
        }

        let mut archive_bytes = Vec::new();
        response
            .take(MAX_ARCHIVE_BYTES + 1)
            .read_to_end(&mut archive_bytes)?;
        if archive_bytes.len() as u64 > MAX_ARCHIVE_BYTES {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive exceeds the 100 MiB limit".to_owned(),
            ));
        }
        if Sha256::digest(&archive_bytes).as_slice()
            != hex::decode(&self.artifact.sha256)
                .expect("catalog checksum validated before install")
        {
            return Err(PluginCatalogError::ChecksumMismatch);
        }

        fs::create_dir_all(plugin_root)?;
        let plugin_root = plugin_root.canonicalize()?;
        let staging = plugin_root.join(format!(".install-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&staging)?;
        let mut cleanup = StagingDirectory::new(staging.clone());
        extract_archive(&archive_bytes, &staging)?;
        validate_package(&staging, self)?;

        let plugin_directory = plugin_root.join(&self.listing.id);
        fs::create_dir_all(&plugin_directory)?;
        let plugin_directory = plugin_directory.canonicalize()?;
        if !plugin_directory.starts_with(&plugin_root) {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin install directory resolves outside the plugin root".to_owned(),
            ));
        }
        let destination = plugin_directory.join(&self.listing.version);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(PluginCatalogError::AlreadyInstalled(
                    self.listing.name.clone(),
                    self.listing.version.clone(),
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(PluginCatalogError::Io(error)),
        }
        fs::rename(&staging, &destination)?;
        cleanup.disarm();
        Ok(destination)
    }
}

fn artifact_matches_host(artifact: &PluginArtifact, wiremann_major: u64) -> bool {
    let host_version = semver::Version::parse(env!("CARGO_PKG_VERSION"))
        .expect("Wiremann package version is valid");
    artifact.target == TARGET_TRIPLE
        && artifact.api_version == API_VERSION
        && artifact.abi_revision == ABI_REVISION
        && parse_build_hash(&artifact.build_hash) == Ok(BUILD_HASH)
        && semver::Version::parse(&artifact.wiremann_version).is_ok_and(|version| {
            version.major == wiremann_major && version.major == host_version.major
        })
}

fn parse_build_hash(value: &str) -> Result<u64, String> {
    let digits = value.strip_prefix("0x").unwrap_or(value);
    if digits.len() != 16 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("build_hash must be 16 hexadecimal digits".to_owned());
    }
    u64::from_str_radix(digits, 16).map_err(|error| error.to_string())
}

fn validate_https_url(value: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(value).map_err(|error| error.to_string())?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("artifact URLs must use HTTPS and may not contain credentials".to_owned());
    }
    Ok(())
}

#[derive(Deserialize)]
struct PackageManifest {
    id: String,
    version: String,
    api_version: u32,
    abi_revision: u32,
    target: String,
    library: PathBuf,
    icon: Option<PathBuf>,
}

#[derive(Deserialize)]
struct PackageAbi {
    wiremann_version: String,
    wiremann_major: u64,
    api_version: u32,
    abi_revision: u32,
    build_hash: String,
    target: String,
}

fn validate_package(
    package_dir: &Path,
    plugin: &CompatiblePlugin,
) -> Result<(), PluginCatalogError> {
    let manifest: PackageManifest = toml::from_str(
        &fs::read_to_string(package_dir.join("wiremann-plugin.toml"))
            .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?,
    )
    .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?;
    if manifest.id != plugin.listing.id || manifest.version != plugin.listing.version {
        return Err(PluginCatalogError::InvalidPackage(
            "package identity does not match the catalog entry".to_owned(),
        ));
    }
    if manifest.api_version != API_VERSION
        || manifest.abi_revision != ABI_REVISION
        || manifest.target != TARGET_TRIPLE
    {
        return Err(PluginCatalogError::InvalidPackage(
            "package manifest is incompatible with this Wiremann build".to_owned(),
        ));
    }
    super::manifest::validate_library_path(&manifest.library)
        .map_err(PluginCatalogError::InvalidPackage)?;

    let abi: PackageAbi = serde_json::from_slice(
        &fs::read(package_dir.join("plugin-abi.json"))
            .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?,
    )
    .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?;
    if abi.wiremann_major != plugin.listing.wiremann_major
        || abi.wiremann_version != plugin.artifact.wiremann_version
        || abi.api_version != plugin.artifact.api_version
        || abi.abi_revision != plugin.artifact.abi_revision
        || abi.target != plugin.artifact.target
        || parse_build_hash(&abi.build_hash).map_err(PluginCatalogError::InvalidPackage)?
            != parse_build_hash(&plugin.artifact.build_hash)
                .map_err(PluginCatalogError::InvalidCatalog)?
    {
        return Err(PluginCatalogError::InvalidPackage(
            "package ABI metadata does not match the catalog artifact".to_owned(),
        ));
    }
    if !package_dir.join(&manifest.library).is_file() {
        return Err(PluginCatalogError::InvalidPackage(
            "plugin library is missing from the archive".to_owned(),
        ));
    }
    if manifest
        .icon
        .as_deref()
        .is_some_and(|icon| icon != Path::new("icon.png") || !package_dir.join(icon).is_file())
    {
        return Err(PluginCatalogError::InvalidPackage(
            "plugin icon must be included as icon.png in the archive".to_owned(),
        ));
    }
    Ok(())
}

fn extract_archive(bytes: &[u8], destination: &Path) -> Result<(), PluginCatalogError> {
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?;
    let mut seen = HashSet::new();
    let mut total_size = 0u64;
    let mut count = 0usize;
    let mut has_manifest = false;
    let mut has_abi = false;
    let mut has_library = false;

    for entry in entries {
        let mut entry =
            entry.map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?;
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive contains too many entries".to_owned(),
            ));
        }
        let path = entry
            .path()
            .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?
            .into_owned();
        let relative = validate_archive_path(&path, entry.header().entry_type())?;
        if !seen.insert(relative.clone()) {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive contains duplicate paths".to_owned(),
            ));
        }

        if entry.header().entry_type() == EntryType::Directory {
            if relative != Path::new("lib") {
                return Err(PluginCatalogError::InvalidPackage(
                    "plugin archive contains an unexpected directory".to_owned(),
                ));
            }
            fs::create_dir(destination.join(relative))?;
            continue;
        }

        if entry.header().entry_type() != EntryType::Regular {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive contains a link or unsupported file type".to_owned(),
            ));
        }
        let size = entry
            .header()
            .size()
            .map_err(|error| PluginCatalogError::InvalidPackage(error.to_string()))?;
        total_size = total_size.saturating_add(size);
        if total_size > MAX_PACKAGE_BYTES {
            return Err(PluginCatalogError::InvalidPackage(
                "extracted plugin package exceeds the 128 MiB limit".to_owned(),
            ));
        }
        let relative_string = relative.to_string_lossy();
        match relative_string.as_ref() {
            "wiremann-plugin.toml" => has_manifest = true,
            "plugin-abi.json" => has_abi = true,
            "icon.png" => {}
            _ if relative.parent() == Some(Path::new("lib")) => has_library = true,
            _ => {
                return Err(PluginCatalogError::InvalidPackage(
                    "plugin archive contains an unexpected file".to_owned(),
                ));
            }
        }
        let target = destination.join(&relative);
        if target.parent() == Some(destination.join("lib").as_path()) {
            fs::create_dir_all(target.parent().expect("library path has parent"))?;
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        let copied = std::io::copy(&mut entry, &mut output)?;
        if copied != size {
            return Err(PluginCatalogError::InvalidPackage(
                "plugin archive entry size does not match its header".to_owned(),
            ));
        }
    }
    if !has_manifest || !has_abi || !has_library {
        return Err(PluginCatalogError::InvalidPackage(
            "plugin archive is missing its manifest, ABI record or library".to_owned(),
        ));
    }
    Ok(())
}

fn validate_archive_path(
    path: &Path,
    entry_type: EntryType,
) -> Result<PathBuf, PluginCatalogError> {
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(PluginCatalogError::InvalidPackage(
            "plugin archive contains an unsafe path".to_owned(),
        ));
    }
    let count = path.components().count();
    if count == 0 || count > 2 {
        return Err(PluginCatalogError::InvalidPackage(format!(
            "plugin archive contains an unexpected path: {}",
            path.display()
        )));
    }
    let allowed = path == Path::new("wiremann-plugin.toml")
        || path == Path::new("plugin-abi.json")
        || path == Path::new("icon.png")
        || (path.components().count() == 2
            && path.parent() == Some(Path::new("lib"))
            && Path::new(path.file_name().unwrap_or_default())
                .extension()
                .and_then(|extension| extension.to_str())
                == Some(std::env::consts::DLL_EXTENSION))
        || (entry_type == EntryType::Directory && path == Path::new("lib"));
    if !allowed {
        return Err(PluginCatalogError::InvalidPackage(format!(
            "plugin archive contains an unexpected path: {}",
            path.display()
        )));
    }
    Ok(path.to_path_buf())
}

struct StagingDirectory {
    path: PathBuf,
    armed: bool,
}

impl StagingDirectory {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        if self.armed
            && let Err(error) = fs::remove_dir_all(&self.path)
        {
            tracing::warn!(path = %self.path.display(), %error, "failed to remove plugin install staging directory");
        }
    }
}
