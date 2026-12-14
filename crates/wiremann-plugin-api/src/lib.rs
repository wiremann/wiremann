//! Public, source-level types for native plugins linked into Wiremann.
//!
//! This crate deliberately has no dependency on the Wiremann application,
//! GPUI, or an async runtime.

use std::{error::Error, fmt, time::Duration};

/// Static identifying and display information for a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub description: &'static str,
    pub enabled_by_default: bool,
}

/// Static identifying and display information for a lyrics provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LyricsProviderDescriptor {
    /// Unique within the containing plugin.
    pub key: &'static str,
    pub name: &'static str,
    pub enabled_by_default: bool,
}

/// An implementation of the lyrics capability.
pub trait LyricsProvider: Send + Sync + 'static {
    /// Return lyrics for a query, or `None` when no match is available.
    fn fetch(&self, query: &LyricsQuery) -> Result<Option<LyricsDocument>, ProviderError>;
}

/// The metadata used to look up lyrics for a track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsQuery {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Duration,
}

/// Lyrics returned by a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsDocument {
    pub lines: Vec<LyricLine>,
    pub sync: LyricsSync,
}

/// Timing model used by a lyrics document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsSync {
    Unsynced,
    Line,
    Word,
}

/// One line of lyrics and its optional timing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub text: String,
    pub start: Option<Duration>,
    pub end: Option<Duration>,
    pub words: Vec<LyricWord>,
}

/// Timing and text for one word in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricWord {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// A provider-reported failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub message: String,
}

impl ProviderError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ProviderError {}

/// Factory signature retained in static registration for host-owned activation.
///
/// Enumerating plugin metadata reads this pointer but never invokes it. V1 does
/// not yet define activation, cancellation, or executor behavior.
pub type LyricsProviderFactory = fn() -> Result<Box<dyn LyricsProvider>, ProviderError>;

/// Static registration of one lyrics provider.
#[derive(Clone, Copy)]
pub struct LyricsProviderRegistration {
    pub descriptor: &'static LyricsProviderDescriptor,
    pub create: LyricsProviderFactory,
}

/// Static registration of one linked plugin and its capabilities.
#[derive(Clone, Copy)]
pub struct PluginRegistration {
    pub descriptor: &'static PluginDescriptor,
    pub lyrics_providers: &'static [LyricsProviderRegistration],
}
