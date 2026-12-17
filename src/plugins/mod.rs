mod catalog;
mod manager;
mod manifest;
mod services;
mod ui;
mod worker;

pub use catalog::{
    CompatiblePlugin, PluginArtifact, PluginCatalog, PluginCatalogError, PluginListing,
    PluginSource,
};
pub use manager::{
    PluginEventPublisher, PluginLoadFailure, PluginManager, PluginRuntimeState, PluginStatus,
};
pub use wiremann_plugin_api::ui::PluginUiContext;

use gpui::Global;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct PluginManagerHandle(pub Arc<PluginManager>);

impl Global for PluginManagerHandle {}

/// User-installed plugin directory; overridable for development and testing.
#[must_use]
pub fn plugin_root(data_dir: &Path) -> PathBuf {
    std::env::var_os("WIREMANN_PLUGIN_DIR").map_or_else(|| data_dir.join("plugins"), PathBuf::from)
}

/// User plugins take precedence over bundled plugins with the same ID.
#[must_use]
pub fn plugin_roots(data_dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![plugin_root(data_dir)];
    match std::env::current_exe() {
        Ok(executable) => {
            if let Some(executable_dir) = executable.parent() {
                let bundled = executable_dir.join("plugins");
                if !roots.contains(&bundled) {
                    roots.push(bundled);
                }
            }
        }
        Err(error) => tracing::warn!(%error, "cannot locate bundled plugin directory"),
    }

    roots
}

#[cfg(test)]
mod tests;
