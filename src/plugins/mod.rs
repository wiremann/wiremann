mod manager;
mod manifest;

pub use manager::{PluginEventPublisher, PluginLoadFailure, PluginManager};

use std::path::{Path, PathBuf};

/// Development override; normal installs use `<AppPaths.data>/plugins`.
#[must_use]
pub fn plugin_root(data_dir: &Path) -> PathBuf {
    std::env::var_os("WIREMANN_PLUGIN_DIR").map_or_else(|| data_dir.join("plugins"), PathBuf::from)
}

#[cfg(test)]
mod tests;
