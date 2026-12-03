use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use gpui::Global;
use thiserror::Error;

use crate::ui::{
    theme::Theme,
    theme_definition::{
        BUILTIN_THEME, BUILTIN_THEME_ID, ResolvedTheme, ThemeDefinition, ThemeDefinitionError,
        ThemeMetadata,
    },
};

const BUNDLED_THEMES: &[&str] = &[
    include_str!("../../assets/themes/catppuccin_latte.ron"),
    include_str!("../../assets/themes/catppuccin_frappe.ron"),
    include_str!("../../assets/themes/catppuccin_macchiato.ron"),
    include_str!("../../assets/themes/catppuccin_mocha.ron"),
    include_str!("../../assets/themes/dracula.ron"),
    include_str!("../../assets/themes/nord.ron"),
    include_str!("../../assets/themes/wiremann_light.ron"),
];

#[derive(Debug, Error)]
pub enum ThemeManagerError {
    #[error("failed to load embedded default theme: {0}")]
    Builtin(#[from] ThemeDefinitionError),
    #[error("embedded default theme ID must be `{BUILTIN_THEME_ID}`, found `{0}`")]
    InvalidBuiltinId(String),
    #[error("failed to access themes directory `{path}`: {source}")]
    Directory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Clone, Debug)]
pub struct AvailableTheme {
    pub metadata: ThemeMetadata,
    pub theme: Theme,
}

impl From<ResolvedTheme> for AvailableTheme {
    fn from(resolved: ResolvedTheme) -> Self {
        Self {
            metadata: resolved.metadata,
            theme: resolved.theme,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThemeManager {
    themes: Vec<AvailableTheme>,
}

impl ThemeManager {
    pub fn load(user_themes_dir: impl AsRef<Path>) -> Result<Self, ThemeManagerError> {
        let builtin = ThemeDefinition::parse(BUILTIN_THEME)?.resolve()?;
        if builtin.metadata.id != BUILTIN_THEME_ID {
            return Err(ThemeManagerError::InvalidBuiltinId(
                builtin.metadata.id.clone(),
            ));
        }

        let user_themes_dir = user_themes_dir.as_ref();
        fs::create_dir_all(user_themes_dir).map_err(|source| ThemeManagerError::Directory {
            path: user_themes_dir.to_path_buf(),
            source,
        })?;

        let entries =
            fs::read_dir(user_themes_dir).map_err(|source| ThemeManagerError::Directory {
                path: user_themes_dir.to_path_buf(),
                source,
            })?;
        let mut paths = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) if entry.path().extension().is_some_and(|ext| ext == "ron") => {
                    paths.push(entry.path());
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(%error, path = %user_themes_dir.display(), "failed to inspect theme directory entry");
                }
            }
        }
        paths.sort();

        let mut themes = vec![AvailableTheme::from(builtin)];
        let mut ids = HashSet::from([BUILTIN_THEME_ID.to_string()]);
        for source in BUNDLED_THEMES {
            let theme = ThemeDefinition::parse(source)?.resolve()?;
            if !ids.insert(theme.metadata.id.clone()) {
                tracing::warn!(theme_id = %theme.metadata.id, "skipping duplicate bundled theme ID");
                continue;
            }
            themes.push(AvailableTheme::from(theme));
        }
        for path in paths {
            let loaded = load_theme_file(&path);
            match loaded {
                Ok(theme) => {
                    let id = theme.metadata.id.clone();
                    if !ids.insert(id.clone()) {
                        tracing::warn!(
                            path = %path.display(),
                            theme_id = %id,
                            "skipping duplicate theme ID"
                        );
                        continue;
                    }
                    themes.push(theme);
                }
                Err(error) => {
                    tracing::warn!(
                        path = %path.display(),
                        %error,
                        "skipping invalid theme file"
                    );
                }
            }
        }

        Ok(Self { themes })
    }

    pub fn themes(&self) -> &[AvailableTheme] {
        &self.themes
    }

    pub fn get(&self, id: &str) -> Option<&AvailableTheme> {
        self.themes.iter().find(|theme| theme.metadata.id == id)
    }

    pub fn default_theme(&self) -> &AvailableTheme {
        &self.themes[0]
    }
}

impl Global for ThemeManager {}

fn load_theme_file(path: &Path) -> Result<AvailableTheme, Box<dyn std::error::Error>> {
    let source = fs::read_to_string(path)?;
    let theme = ThemeDefinition::parse(&source)?.resolve()?;
    Ok(AvailableTheme::from(theme))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_directory() -> PathBuf {
        std::env::temp_dir().join(format!("wiremann-themes-{}", uuid::Uuid::new_v4()))
    }

    fn theme_source(id: &str, name: &str) -> String {
        let colors = crate::ui::theme::THEME_COLOR_FIELDS
            .iter()
            .map(|field| format!("\"{field}\": \"#123456\""))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "(schema_version: 1, metadata: (id: {id:?}, name: {name:?}, author: \"Test\"), variables: {{}}, colors: {{{colors}}})"
        )
    }

    #[test]
    fn loads_valid_themes_and_skips_invalid_or_duplicate_files() {
        let directory = temporary_directory();
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("01-custom.ron"),
            theme_source("custom", "Custom Theme"),
        )
        .unwrap();
        fs::write(
            directory.join("02-duplicate.ron"),
            theme_source("custom", "Duplicate Theme"),
        )
        .unwrap();
        fs::write(
            directory.join("03-reserved.ron"),
            theme_source(BUILTIN_THEME_ID, "Replacement"),
        )
        .unwrap();
        fs::write(directory.join("04-invalid.ron"), "(this is not RON").unwrap();
        fs::write(directory.join("ignored.txt"), "not a theme").unwrap();

        let manager = ThemeManager::load(&directory).unwrap();
        assert_eq!(manager.themes().len(), 9);
        assert_eq!(manager.themes()[0].metadata.id, BUILTIN_THEME_ID);
        assert_eq!(manager.get("custom").unwrap().metadata.name, "Custom Theme");

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn creates_missing_user_themes_directory() {
        let directory = temporary_directory();
        let manager = ThemeManager::load(&directory).unwrap();

        assert!(directory.is_dir());
        assert_eq!(manager.themes().len(), 8);
        assert_eq!(manager.default_theme().metadata.id, BUILTIN_THEME_ID);
        for id in [
            "catppuccin_latte",
            "catppuccin_frappe",
            "catppuccin_macchiato",
            "catppuccin_mocha",
            "dracula",
            "nord",
            "wiremann_light",
        ] {
            assert!(manager.get(id).is_some(), "missing bundled theme {id}");
        }

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn wiremann_light_uses_dark_controls_and_settings_accent() {
        let directory = temporary_directory();
        let manager = ThemeManager::load(&directory).unwrap();
        let theme = &manager.get("wiremann_light").unwrap().theme;

        assert_eq!(theme.switcher_active_bg, gpui::rgb(0x050505));
        assert_eq!(theme.player_play_pause_bg, gpui::rgb(0x050505));
        assert_eq!(theme.settings_accent, gpui::rgb(0x050505));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn light_themes_keep_player_surfaces_bright() {
        let directory = temporary_directory();
        let manager = ThemeManager::load(&directory).unwrap();

        for id in ["wiremann_light", "catppuccin_latte"] {
            let theme = &manager.get(id).unwrap().theme;
            assert!(
                theme.player_bg.a >= 0.94,
                "{id} player background is too transparent"
            );
            assert!(
                theme.player_panel_bg.a >= 0.94,
                "{id} player panel background is too transparent"
            );
        }

        fs::remove_dir_all(directory).unwrap();
    }
}
