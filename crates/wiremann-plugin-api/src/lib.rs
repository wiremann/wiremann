//! Small Rust ABI shared by Wiremann and separately built native plugins.
//!
//! This is not a stable ABI. Host and plugins must use the same Rust build
//! fingerprint; see [`PluginAbiInfo`] and the plugin-system implementation
//! specification.

use std::{error::Error, fmt};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/plugin_build_info.rs"));
}

pub use generated::{ABI_REVISION, API_VERSION, BUILD_HASH, RUSTC_VERSION, TARGET_TRIPLE};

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

/// Events a plugin can declare interest in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventTopic {
    TrackChanged,
    PlaybackStateChanged,
}

/// Opaque, owned identifier copied from Wiremann's internal track ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrackKey(pub [u8; 16]);

/// Public playback states. No Wiremann controller or audio types cross the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
}

/// Owned application events delivered on a plugin worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEvent {
    TrackChanged { track: TrackKey },
    PlaybackStateChanged { state: PlaybackState },
}

impl PluginEvent {
    #[must_use]
    pub const fn topic(&self) -> EventTopic {
        match self {
            Self::TrackChanged { .. } => EventTopic::TrackChanged,
            Self::PlaybackStateChanged { .. } => EventTopic::PlaybackStateChanged,
        }
    }
}

/// A plugin implementation. All methods are invoked on its host-managed worker.
pub trait Plugin: Send + Sync + 'static {
    /// Called once on the worker before events are dispatched.
    fn initialize(&self) -> Result<(), PluginError>;

    /// Return the event topics this plugin wants to receive.
    fn subscriptions(&self) -> &'static [EventTopic];

    /// Handle one event. Must not assume it runs on GPUI or an audio thread.
    fn on_event(&self, event: PluginEvent);

    /// Called on the worker during orderly shutdown.
    fn shutdown(&self);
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
                track: TrackKey([1; 16]),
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
