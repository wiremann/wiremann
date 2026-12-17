//! Small Rust ABI shared by Wiremann and separately built native plugins.
//!
//! This is not a stable ABI. Host and plugins must use the same Rust build
//! fingerprint; see [`PluginAbiInfo`] and the plugin-system implementation
//! specification.

use std::{
    any::Any,
    error::Error,
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/plugin_build_info.rs"));
}

pub use generated::{
    ABI_REVISION, API_VERSION, BUILD_HASH, GPUI_BUILD_ID, RUSTC_VERSION, TARGET_TRIPLE,
};
pub use gpui;
mod host;
pub use host::{
    AlbumKey, AlbumSummary, ArtistKey, ArtistSummary, CommandService, HostRequest,
    HostRequestEnvelope, HostResponse, LibraryService, NotificationLevel, NotificationService,
    Page, PlaybackCommand, PlaybackService, PlaybackSnapshot, PlaybackState, PlaylistKey,
    PlaylistSummary, PluginCommand, PluginHost, PluginStorage, PluginTaskContext, TrackKey,
    TrackMetadata, TrackSummary,
};
pub mod ui;

/// Required dynamic-library entry points.
pub const ABI_SYMBOL: &[u8] = b"wiremann_plugin_abi\0";
pub const CREATE_SYMBOL: &[u8] = b"wiremann_plugin_create\0";

/// Compatibility information returned before any [`Plugin`] methods are called.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginAbiInfo {
    pub api_version: u32,
    pub abi_revision: u32,
    pub build_hash: u64,
}

impl PluginAbiInfo {
    #[must_use]
    pub const fn current() -> Self {
        Self {
            api_version: API_VERSION,
            abi_revision: ABI_REVISION,
            build_hash: BUILD_HASH,
        }
    }

    #[must_use]
    pub const fn is_compatible_with(self, host: Self) -> bool {
        self.api_version == host.api_version
            && self.abi_revision == host.abi_revision
            && self.build_hash == host.build_hash
    }
}

/// Function signatures required from a plugin library.
///
/// The returned trait object is Rust-ABI data. The build fingerprint must match
/// before the host calls the factory or any trait method.
pub type PluginAbiFn = unsafe extern "C" fn() -> PluginAbiInfo;
#[allow(improper_ctypes_definitions)]
pub type PluginCreateFn = unsafe extern "C" fn() -> Option<&'static dyn Plugin>;

/// Identity and cancellation signal for one activation of a plugin.
///
/// Background work should retain this value and check [`Self::is_cancelled`]
/// before applying results. The host invalidates it as soon as the activation
/// is disabled, fails, or the application begins shutting down.
#[derive(Clone)]
pub struct PluginActivation {
    generation: u64,
    cancelled: Arc<AtomicBool>,
}

impl PluginActivation {
    /// The process-local generation number for this activation.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether this activation has been invalidated.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn new(generation: u64, cancelled: Arc<AtomicBool>) -> Self {
        Self {
            generation,
            cancelled,
        }
    }
}

/// Events a plugin can declare interest in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventTopic {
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

/// Opaque, owned identifier copied from Wiremann's internal track ID.
/// Owned application events delivered on a plugin worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEvent {
    TrackChanged {
        track: TrackMetadata,
    },
    PlaybackStateChanged {
        state: PlaybackState,
    },
    /// Sampled playback position, emitted at most once per second while playing.
    PlaybackProgress {
        track: TrackMetadata,
        position: std::time::Duration,
        observed_at_unix_seconds: u64,
    },
    QueueChanged {
        tracks: Vec<TrackMetadata>,
        current_index: Option<usize>,
    },
    LibraryChanged {
        revision: u64,
    },
    PlaylistChanged {
        playlists: Vec<PlaylistSummary>,
    },
    FavoritesChanged {
        tracks: Vec<TrackKey>,
    },
    ScanProgress {
        scan_id: String,
        source: String,
        processed: usize,
        total: Option<usize>,
        finished: bool,
    },
    CommandInvoked {
        command_id: String,
    },
}

impl PluginEvent {
    #[must_use]
    pub const fn topic(&self) -> EventTopic {
        match self {
            Self::TrackChanged { .. } => EventTopic::TrackChanged,
            Self::PlaybackStateChanged { .. } => EventTopic::PlaybackStateChanged,
            Self::PlaybackProgress { .. } => EventTopic::PlaybackProgress,
            Self::QueueChanged { .. } => EventTopic::QueueChanged,
            Self::LibraryChanged { .. } => EventTopic::LibraryChanged,
            Self::PlaylistChanged { .. } => EventTopic::PlaylistChanged,
            Self::FavoritesChanged { .. } => EventTopic::FavoritesChanged,
            Self::ScanProgress { .. } => EventTopic::ScanProgress,
            Self::CommandInvoked { .. } => EventTopic::CommandInvoked,
        }
    }
}

/// A plugin implementation. Lifecycle and event methods run serially on a
/// host-managed worker; [`Plugin::create_ui`] runs on the GPUI thread.
pub trait Plugin: Send + Sync + 'static {
    /// Called once, immediately before the first activation. A failed
    /// initialization is terminal for this instance and invokes no cleanup
    /// hooks.
    fn initialize(&self) -> Result<(), PluginError>;

    /// Start one activation after successful initialization. Re-enabling a
    /// disabled plugin calls this again without calling `initialize`.
    fn on_enable(
        &self,
        _activation: PluginActivation,
        _host: PluginHost,
    ) -> Result<(), PluginError> {
        Ok(())
    }

    /// Stop the current activation. Called on disable and as cleanup after a
    /// failed `on_enable`; it is not the final process-shutdown hook.
    fn on_disable(&self) -> Result<(), PluginError> {
        Ok(())
    }

    /// Handle one event. Must not assume it runs on GPUI or an audio thread.
    fn on_event(&self, event: PluginEvent) -> Result<(), PluginError>;

    /// Called at most once after successful initialization, during final
    /// process shutdown. An active plugin is disabled first.
    fn shutdown(&self) -> Result<(), PluginError>;

    /// Create an optional plugin-owned view. Called only on Wiremann's GPUI
    /// thread. The returned view and all callbacks into this DSO must be
    /// dropped on that thread; the host keeps the library mapped for process
    /// lifetime.
    fn create_ui(&self, _cx: &mut gpui::App) -> Result<Option<gpui::AnyView>, PluginError> {
        Ok(None)
    }

    /// Create an optional view with the current host-provided UI context.
    fn create_ui_with_context(
        &self,
        cx: &mut gpui::App,
        _context: ui::PluginUiContext,
    ) -> Result<Option<gpui::AnyView>, PluginError> {
        self.create_ui(cx)
    }

    /// Receive a changed host UI context on the GPUI thread.
    ///
    /// Implementations that retain their view entity can update it through
    /// `cx` and notify it so theme changes are rendered immediately.
    fn on_ui_context_changed(
        &self,
        _cx: &mut gpui::App,
        _context: ui::PluginUiContext,
    ) -> Result<(), PluginError> {
        Ok(())
    }
}

/// Initialization failure reported by a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginError {
    pub message: String,
}

impl PluginError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for PluginError {}

/// Catch a panic inside the plugin DSO and convert it into an API error.
///
/// The host cannot reliably catch a Rust unwind that crosses independently
/// linked dynamic libraries. Plugin implementations should wrap each exported
/// trait method with this helper when built with `panic = "unwind"`.
pub fn catch_plugin_panic<T>(
    operation: &str,
    callback: impl FnOnce() -> T,
) -> Result<T, PluginError> {
    catch_unwind(AssertUnwindSafe(callback)).map_err(|panic| {
        PluginError::new(format!(
            "{operation} panicked: {}",
            panic_message(panic.as_ref())
        ))
    })
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_abi_matches_itself() {
        let current = PluginAbiInfo::current();
        assert!(current.is_compatible_with(current));
        assert_ne!(current.build_hash, 0);
        assert!(!TARGET_TRIPLE.is_empty());
        assert!(!RUSTC_VERSION.is_empty());
    }

    #[test]
    fn rejects_each_abi_mismatch() {
        let current = PluginAbiInfo::current();
        assert!(
            !PluginAbiInfo {
                api_version: current.api_version + 1,
                ..current
            }
            .is_compatible_with(current)
        );
        assert!(
            !PluginAbiInfo {
                abi_revision: current.abi_revision + 1,
                ..current
            }
            .is_compatible_with(current)
        );
        assert!(
            !PluginAbiInfo {
                build_hash: current.build_hash + 1,
                ..current
            }
            .is_compatible_with(current)
        );
    }

    #[test]
    fn event_topic_is_derived_from_event() {
        assert_eq!(
            PluginEvent::TrackChanged {
                track: TrackMetadata {
                    key: TrackKey([1; 16]),
                    title: "title".to_owned(),
                    artists: vec!["artist".to_owned()],
                    album: None,
                    duration: std::time::Duration::from_secs(120),
                },
            }
            .topic(),
            EventTopic::TrackChanged
        );
        assert_eq!(
            PluginEvent::PlaybackStateChanged {
                state: PlaybackState::Paused,
            }
            .topic(),
            EventTopic::PlaybackStateChanged
        );
    }
}
