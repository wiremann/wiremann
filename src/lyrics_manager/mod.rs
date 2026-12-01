pub mod providers;

use std::sync::atomic::{AtomicBool, Ordering};
use std::{cmp::Reverse, sync::Arc, time::Duration};

use crate::{
    controller::{commands::LyricsCommand, events::LyricsEvent},
    errors::LyricsError,
    lyrics_manager::providers::{lrclib::LrcLib, youly::YouLY},
    settings::LyricsProvider as ProviderId,
    title::strip_search_suffixes,
};
use bitcode::{Decode, Encode};
use crossbeam_channel::{Receiver, Sender};
use tracing::{error, warn};

pub static APP_USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    " ",
    env!("CARGO_PKG_VERSION"),
    "(https://github.com/wiremann/wiremann)"
);
pub trait LyricsProvider: Send + Sync {
    fn get_lyrics(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        duration: Duration,
    ) -> Result<Option<Lyrics>, LyricsError>;

    fn name(&self) -> &'static str;

    fn endpoint(&self) -> &'static str;

    fn priority(&self) -> u8;
}

#[derive(Clone, PartialEq, Debug, Encode, Decode)]
pub struct Lyrics {
    pub lines: Arc<[LyricLine]>,
    pub sync_type: SyncType,
}

#[derive(Clone, PartialEq, Debug, Encode, Decode)]
pub struct LyricLine {
    pub text: Arc<str>,
    pub start: Option<Duration>,
    pub end: Option<Duration>,
    pub words: Option<Arc<[LyricWord]>>,
}

#[derive(Clone, PartialEq, Debug, Encode, Decode)]
pub struct LyricWord {
    pub start: Duration,
    pub end: Duration,
    pub text: Arc<str>,
}

#[derive(Clone, PartialEq, Debug, Encode, Decode)]
pub enum SyncType {
    Unsynced,
    Line,
    Word,
}

pub struct LyricsManager {
    pub tx: Sender<LyricsEvent>,
    pub rx: Receiver<LyricsCommand>,

    pub providers: Arc<Vec<(ProviderId, Box<dyn LyricsProvider>)>>,
    online_lookups_enabled: Arc<AtomicBool>,
}

impl LyricsManager {
    #[allow(unused_variables)]
    #[must_use]
    pub fn new(
        online_lookups_enabled: bool,
    ) -> (Self, Sender<LyricsCommand>, Receiver<LyricsEvent>) {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        let youly: Box<dyn LyricsProvider> = Box::new(YouLY {});
        let lrclib: Box<dyn LyricsProvider> = Box::new(LrcLib {});

        let mut providers = vec![(ProviderId::Youly, youly), (ProviderId::Lrclib, lrclib)];
        providers.sort_by_key(|(_, provider)| Reverse(provider.priority()));

        (
            Self {
                tx: event_tx,
                rx: cmd_rx,
                providers: Arc::new(providers),
                online_lookups_enabled: Arc::new(AtomicBool::new(online_lookups_enabled)),
            },
            cmd_tx,
            event_rx,
        )
    }

    #[allow(clippy::missing_errors_doc)]
    pub fn run(&mut self) -> Result<(), LyricsError> {
        loop {
            match self.rx.recv()? {
                LyricsCommand::SetOnlineLookupsEnabled(enabled) => {
                    self.online_lookups_enabled
                        .store(enabled, Ordering::Release);
                }
                LyricsCommand::GetLyrics {
                    id,
                    title,
                    artist,
                    album,
                    duration,
                    providers: requested_providers,
                } => {
                    let providers = self.providers.clone();
                    let online_lookups_enabled = self.online_lookups_enabled.clone();
                    let tx = self.tx.clone();

                    std::thread::spawn(move || {
                        let mut found = None;

                        // Filenames without metadata often trail "[Official
                        // Music Video]" or similar bracket groups that confuse
                        // search. Try the stripped title first, then the raw
                        // one as a fallback.
                        let stripped = strip_search_suffixes(&title);
                        let attempts: [&str; 2] =
                            if stripped == title.as_str() || stripped.is_empty() {
                                [title.as_str(), ""]
                            } else {
                                [stripped, title.as_str()]
                            };

                        for attempt in &attempts {
                            if attempt.is_empty() {
                                continue;
                            }

                            for provider_id in &requested_providers {
                                if !online_lookups_enabled.load(Ordering::Acquire) {
                                    break;
                                }
                                let Some((_, provider)) =
                                    providers.iter().find(|(id, _)| id == provider_id)
                                else {
                                    continue;
                                };
                                match provider.get_lyrics(
                                    attempt,
                                    artist.as_str(),
                                    album.as_str(),
                                    duration,
                                ) {
                                    Ok(Some(lyrics)) => {
                                        found = Some(lyrics);
                                        break;
                                    }
                                    Ok(None) => {
                                        warn!(provider = %provider.name(), " returned no lyrics");
                                    }
                                    Err(e) => {
                                        error!(error = ?e, provider = %provider.name(), " failed");
                                    }
                                }
                            }

                            if found.is_some() {
                                break;
                            }
                        }

                        tx.send(LyricsEvent::Lyrics(id, found)).ok();
                    });
                }
            }
        }
    }
}
