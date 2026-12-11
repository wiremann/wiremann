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

    #[must_use]
    pub fn themes(&self) -> &[AvailableTheme] {
        &self.themes
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&AvailableTheme> {
        self.themes.iter().find(|theme| theme.metadata.id == id)
    }

    #[must_use]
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
