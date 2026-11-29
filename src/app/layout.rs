use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::ui::pages::library::LibraryRoutes;
use gpui::{Global, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

pub const LAYOUT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl WindowGeometry {
    pub fn from_bounds(bounds: gpui::Bounds<gpui::Pixels>, maximized: bool) -> Self {
        Self {
            x: bounds.origin.x.to_f64() as f32,
            y: bounds.origin.y.to_f64() as f32,
            width: bounds.size.width.to_f64() as f32,
            height: bounds.size.height.to_f64() as f32,
            maximized,
        }
    }

    pub fn window_bounds(self, cx: &gpui::App) -> Option<WindowBounds> {
        if !self.is_valid() {
            return None;
        }

        let displays = cx.displays();
        let display = displays.iter().find(|display| {
            let bounds = display.visible_bounds();
            let left = bounds.origin.x.to_f64() as f32;
            let top = bounds.origin.y.to_f64() as f32;
            let right = left + bounds.size.width.to_f64() as f32;
            let bottom = top + bounds.size.height.to_f64() as f32;

            self.x + 80.0 > left
                && self.x < right - 80.0
                && self.y + 80.0 > top
                && self.y < bottom - 80.0
        })?;

        let visible = display.visible_bounds();
        let max_width = (visible.size.width.to_f64() as f32).max(460.0);
        let max_height = (visible.size.height.to_f64() as f32).max(717.0);
        let width = self.width.clamp(460.0, max_width);
        let height = self.height.clamp(717.0, max_height);
        let left = visible.origin.x.to_f64() as f32;
        let top = visible.origin.y.to_f64() as f32;
        let right = left + visible.size.width.to_f64() as f32;
        let bottom = top + visible.size.height.to_f64() as f32;
        let x = self.x.clamp(left - width + 80.0, right - 80.0);
        let y = self.y.clamp(top, bottom - 80.0);
        let bounds = gpui::Bounds::new(point(px(x), px(y)), size(px(width), px(height)));

        Some(if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        })
    }

    fn is_valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && (-16_384.0..=16_384.0).contains(&self.x)
            && (-16_384.0..=16_384.0).contains(&self.y)
            && (460.0..=8_192.0).contains(&self.width)
            && (717.0..=8_192.0).contains(&self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutState {
    pub library_sidebar_width: f32,
    pub library_sidebar_collapsed: bool,
    pub library_route: LibraryRoutes,
    pub library_scroll_y: f32,
    pub player_panel_width: f32,
    pub player_panel_visible: bool,
    pub player_panel_tab: PlayerPanelTab,
}

impl LayoutState {
    fn validate(&mut self) {
        if !self.library_sidebar_width.is_finite() {
            self.library_sidebar_width = Self::default().library_sidebar_width;
        }
        self.library_sidebar_width = self.library_sidebar_width.clamp(220.0, 420.0);
        if !self.library_scroll_y.is_finite() {
            self.library_scroll_y = 0.0;
        }
        self.library_scroll_y = self.library_scroll_y.clamp(0.0, 1_000_000.0);

        if !self.player_panel_width.is_finite() {
            self.player_panel_width = Self::default().player_panel_width;
        }
        self.player_panel_width = self.player_panel_width.clamp(360.0, 760.0);
    }
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            library_sidebar_width: 256.0,
            library_sidebar_collapsed: false,
            library_route: LibraryRoutes::Home,
            library_scroll_y: 0.0,
            player_panel_width: 480.0,
            player_panel_visible: true,
            player_panel_tab: PlayerPanelTab::Queue,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerPanelTab {
    Lyrics,
    #[default]
    Queue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct LayoutFile {
    schema_version: u32,
    window: Option<WindowGeometry>,
    layout: LayoutState,
}

impl Default for LayoutFile {
    fn default() -> Self {
        Self {
            schema_version: LAYOUT_SCHEMA_VERSION,
            window: None,
            layout: LayoutState::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LayoutStore {
    file: LayoutFile,
    path: PathBuf,
    writable: bool,
}

impl LayoutStore {
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        if !path.exists() {
            return Self {
                file: LayoutFile::default(),
                path,
                writable: true,
            };
        }

        let result = fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|contents| {
                ron::from_str::<LayoutFile>(&contents).map_err(|error| error.to_string())
            });

        match result {
            Ok(mut file) if file.schema_version <= LAYOUT_SCHEMA_VERSION => {
                file.schema_version = LAYOUT_SCHEMA_VERSION;
                file.layout.validate();
                Self {
                    file,
                    path,
                    writable: true,
                }
            }
            Ok(file) => {
                tracing::warn!(
                    path = %path.display(),
                    schema_version = file.schema_version,
                    "layout file has an unsupported future schema; leaving it untouched"
                );
                Self {
                    file: LayoutFile::default(),
                    path,
                    writable: false,
                }
            }
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "failed to read layout file; leaving it untouched"
                );
                Self {
                    file: LayoutFile::default(),
                    path,
                    writable: false,
                }
            }
        }
    }

    pub fn window_geometry(&self) -> Option<WindowGeometry> {
        self.file.window
    }

    pub fn layout(&self) -> LayoutState {
        self.file.layout
    }

    pub fn save(
        &mut self,
        window: Option<WindowGeometry>,
        layout: LayoutState,
        remember_window: bool,
        remember_layout: bool,
    ) -> Result<(), LayoutStoreError> {
        if !self.writable || (!remember_window && !remember_layout) {
            return Ok(());
        }

        if remember_window {
            self.file.window = window;
        }
        if remember_layout {
            let mut layout = layout;
            layout.validate();
            self.file.layout = layout;
        }
        self.file.schema_version = LAYOUT_SCHEMA_VERSION;

        let contents = ron::ser::to_string_pretty(&self.file, ron::ser::PrettyConfig::default())?;
        write_atomic(&self.path, contents.as_bytes())?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Global for LayoutStore {}

#[derive(Debug, thiserror::Error)]
pub enum LayoutStoreError {
    #[error("failed to serialize layout RON: {0}")]
    Serialize(#[from] ron::Error),
    #[error("failed to write layout file: {0}")]
    Io(#[from] std::io::Error),
}

fn write_atomic(path: &Path, contents: &[u8]) -> Result<(), std::io::Error> {
    let temporary_path = path.with_extension("ron.tmp");
    {
        let mut file = fs::File::create(&temporary_path)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    fs::rename(temporary_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_layout_path() -> PathBuf {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "wiremann-layout-{}-{timestamp}.ron",
            std::process::id()
        ))
    }

    #[test]
    fn layout_store_round_trips_layout_and_window_state() {
        let path = temporary_layout_path();
        let mut store = LayoutStore::load(&path);
        let window = WindowGeometry {
            x: 120.0,
            y: 80.0,
            width: 1400.0,
            height: 900.0,
            maximized: false,
        };
        let layout = LayoutState {
            library_sidebar_width: 300.0,
            library_sidebar_collapsed: true,
            library_route: LibraryRoutes::Tracks,
            library_scroll_y: 342.0,
            player_panel_width: 600.0,
            player_panel_visible: false,
            player_panel_tab: PlayerPanelTab::Lyrics,
        };

        store.save(Some(window), layout, true, true).unwrap();
        let loaded = LayoutStore::load(&path);

        assert_eq!(loaded.window_geometry(), Some(window));
        assert_eq!(loaded.layout(), layout);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn layout_store_does_not_replace_future_schema() {
        let path = temporary_layout_path();
        let contents = "(schema_version: 2)";
        fs::write(&path, contents).unwrap();
        let mut store = LayoutStore::load(&path);

        store
            .save(
                Some(WindowGeometry::default()),
                LayoutState::default(),
                true,
                true,
            )
            .unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn layout_values_are_clamped_before_being_saved() {
        let path = temporary_layout_path();
        let mut store = LayoutStore::load(&path);

        store
            .save(
                None,
                LayoutState {
                    library_sidebar_width: 900.0,
                    library_scroll_y: f32::INFINITY,
                    player_panel_width: 20.0,
                    ..LayoutState::default()
                },
                false,
                true,
            )
            .unwrap();

        let layout = LayoutStore::load(&path).layout();
        assert_eq!(layout.library_sidebar_width, 420.0);
        assert_eq!(layout.library_scroll_y, 0.0);
        assert_eq!(layout.player_panel_width, 360.0);
        fs::remove_file(path).unwrap();
    }
}
