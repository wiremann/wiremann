use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use gpui::Global;

#[derive(Clone)]
pub struct AppPaths {
    pub cache: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
}

impl Global for AppPaths {}

pub fn open_folder(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;

    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer.exe");

    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");

    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = Command::new("xdg-open");

    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    return Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "opening folders is not supported on this platform",
    ));

    #[cfg(any(target_os = "windows", target_os = "macos", unix))]
    {
        command.arg(path).spawn().map(|_| ())
    }
}

#[must_use]
pub fn get_app_paths() -> AppPaths {
    let project_dir = directories::ProjectDirs::from("app", "wiremann", "wiremann")
        .expect("Couldn't get application paths");

    let cache = project_dir.cache_dir().to_path_buf();
    let config = project_dir.config_dir().to_path_buf();
    let data = project_dir.data_dir().to_path_buf();
    let state = project_dir
        .state_dir()
        .unwrap_or_else(|| project_dir.data_local_dir())
        .to_path_buf();

    AppPaths {
        cache,
        config,
        data,
        state,
    }
}

pub fn ensure_app_paths(app_paths: &AppPaths) {
    fs::create_dir_all(app_paths.cache.as_path()).expect("failed to create cache directory");

    fs::create_dir_all(app_paths.config.as_path()).expect("failed to create config directory");

    fs::create_dir_all(app_paths.data.as_path()).expect("failed to create data directory");

    fs::create_dir_all(app_paths.state.as_path()).expect("failed to create state directory");
}
