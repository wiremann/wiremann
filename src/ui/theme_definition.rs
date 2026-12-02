use std::collections::BTreeMap;

use gpui::{Rgba, rgb, rgba};
use serde::Deserialize;
use thiserror::Error;

use crate::ui::theme::{THEME_COLOR_FIELDS, Theme};

pub const THEME_SCHEMA_VERSION: u32 = 1;
pub const BUILTIN_THEME_ID: &str = "wiremann_dark";
pub const BUILTIN_THEME: &str = include_str!("../../assets/themes/wiremann_dark.ron");

#[derive(Debug, Error)]
pub enum ThemeDefinitionError {
    #[error("failed to parse theme RON: {0}")]
    Ron(#[from] ron::de::SpannedError),
    #[error("unsupported theme schema version {found}; supported version is {supported}")]
    UnsupportedSchema { found: u32, supported: u32 },
    #[error("theme metadata field `{0}` must not be empty")]
    EmptyMetadata(&'static str),
    #[error("theme is missing required color field `{0}`")]
    MissingColorField(String),
    #[error("theme contains unknown color field `{0}`")]
    UnknownColorField(String),
    #[error(
        "invalid variable name `{0}`; use letters, digits, and underscores, beginning with a letter or underscore"
    )]
    InvalidVariableName(String),
    #[error("invalid color for variable `${name}`: {reason}")]
    InvalidVariableColor { name: String, reason: String },
    #[error("invalid color for field `{field}`: {reason}")]
    InvalidFieldColor { field: String, reason: String },
    #[error("color field `{field}` references undefined variable `${variable}`")]
    UndefinedVariable { field: String, variable: String },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeMetadata {
    pub id: String,
    pub name: String,
    pub author: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeDefinition {
    schema_version: u32,
    metadata: ThemeMetadata,
    #[serde(default)]
    variables: BTreeMap<String, String>,
    colors: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedTheme {
    pub metadata: ThemeMetadata,
    pub theme: Theme,
}

impl ThemeDefinition {
    pub fn parse(source: &str) -> Result<Self, ThemeDefinitionError> {
        Ok(ron::from_str(source)?)
    }

    pub fn resolve(self) -> Result<ResolvedTheme, ThemeDefinitionError> {
        if self.schema_version != THEME_SCHEMA_VERSION {
            return Err(ThemeDefinitionError::UnsupportedSchema {
                found: self.schema_version,
                supported: THEME_SCHEMA_VERSION,
            });
        }
        for (field, value) in [
            ("id", self.metadata.id.as_str()),
            ("name", self.metadata.name.as_str()),
            ("author", self.metadata.author.as_str()),
        ] {
            if value.trim().is_empty() {
                return Err(ThemeDefinitionError::EmptyMetadata(field));
            }
        }

        let expected: std::collections::BTreeSet<_> = THEME_COLOR_FIELDS.iter().copied().collect();
        for field in &expected {
            if !self.colors.contains_key(*field) {
                return Err(ThemeDefinitionError::MissingColorField(
                    (*field).to_string(),
                ));
            }
        }
        if let Some(field) = self
            .colors
            .keys()
            .find(|field| !expected.contains(field.as_str()))
        {
            return Err(ThemeDefinitionError::UnknownColorField(field.clone()));
        }

        let mut variables = BTreeMap::new();
        for (name, value) in &self.variables {
            if !valid_variable_name(name) {
                return Err(ThemeDefinitionError::InvalidVariableName(name.clone()));
            }
            let parsed = parse_literal_color(value).map_err(|reason| {
                ThemeDefinitionError::InvalidVariableColor {
                    name: name.clone(),
                    reason,
                }
            })?;
            variables.insert(name.clone(), parsed);
        }

        let mut resolved = BTreeMap::new();
        for (field, value) in self.colors {
            let color = if let Some(variable) = value.strip_prefix('$') {
                if !valid_variable_name(variable) {
                    return Err(ThemeDefinitionError::InvalidFieldColor {
                        field,
                        reason: format!("invalid variable reference `{value}`"),
                    });
                }
                *variables
                    .get(variable)
                    .ok_or_else(|| ThemeDefinitionError::UndefinedVariable {
                        field: field.clone(),
                        variable: variable.to_string(),
                    })?
            } else {
                parse_literal_color(&value).map_err(|reason| {
                    ThemeDefinitionError::InvalidFieldColor {
                        field: field.clone(),
                        reason,
                    }
                })?
            };
            resolved.insert(field, color);
        }

        let theme = Theme::from_color_values(resolved)
            .map_err(|field| ThemeDefinitionError::MissingColorField(field))?;
        Ok(ResolvedTheme {
            metadata: self.metadata,
            theme,
        })
    }
}

fn valid_variable_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && chars.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn parse_literal_color(value: &str) -> Result<Rgba, String> {
    let Some(hex) = value.strip_prefix('#') else {
        return Err("expected a hexadecimal color in `#RRGGBB` or `#RRGGBBAA` format".to_string());
    };
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "`{value}` must contain exactly 6 or 8 hexadecimal digits"
        ));
    }

    let parsed = u32::from_str_radix(hex, 16)
        .map_err(|_| format!("`{value}` is not a valid hexadecimal color"))?;
    if hex.len() == 6 {
        Ok(rgb(parsed))
    } else {
        Ok(rgba(parsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> ThemeDefinition {
        ThemeDefinition {
            schema_version: THEME_SCHEMA_VERSION,
            metadata: ThemeMetadata {
                id: "test".to_string(),
                name: "Test".to_string(),
                author: "Tests".to_string(),
                description: None,
            },
            variables: BTreeMap::new(),
            colors: THEME_COLOR_FIELDS
                .iter()
                .map(|field| ((*field).to_string(), "#010203".to_string()))
                .collect(),
        }
    }

    #[test]
    fn embedded_theme_matches_every_runtime_default_color() {
        let theme = ThemeDefinition::parse(BUILTIN_THEME)
            .unwrap()
            .resolve()
            .unwrap()
            .theme;

        assert_eq!(theme.color_values(), Theme::default().color_values());
    }

    #[test]
    fn translucent_white_hover_surfaces_share_one_strength() {
        let colors = Theme::default().color_values();
        for field in [
            "titlebar_window_icons_bg_hover",
            "player_icons_bg_hover",
            "player_panel_tab_bg_hover",
            "player_panel_show_hide_bg_hover",
            "queue_item_bg_hover",
            "dock_icon_bg_hover",
            "library_sort_controls_hover_bg",
            "library_sort_menu_item_bg_hover",
            "library_sidebar_toggle_bg_hover",
            "library_home_section_card_bg_hover",
            "library_albums_section_bg_hover",
            "library_album_section_bg_hover",
            "library_artists_section_bg_hover",
            "library_artist_section_bg_hover",
            "settings_control_bg_hover",
            "settings_dropdown_item_bg_hover",
            "library_tracks_section_bg_hover",
            "library_playlists_section_bg_hover",
            "library_playlist_section_bg_hover",
            "library_playlist_section_button_secondary_bg_hover",
            "library_playlist_section_menu_item_bg_hover",
            "resize_handle_bg_hover",
        ] {
            assert_eq!(colors[field], rgba(0xFFFFFF14), "{field}");
        }
        assert_eq!(
            colors["player_panel_tab_text_hover"],
            rgb(0xFFFFFF),
            "text hover should share the standard white hover color"
        );
    }

    #[test]
    fn fields_accept_literals_and_variable_references() {
        let mut definition = definition();
        definition
            .variables
            .insert("accent".to_string(), "#ABCDEF80".to_string());
        definition
            .colors
            .insert("app_bg".to_string(), "#123456".to_string());
        definition
            .colors
            .insert("titlebar_bg".to_string(), "$accent".to_string());

        let theme = definition.resolve().unwrap().theme.color_values();
        assert_eq!(theme["app_bg"], rgb(0x123456));
        assert_eq!(theme["titlebar_bg"], rgba(0xABCDEF80));
    }

    #[test]
    fn missing_required_color_names_the_field() {
        let mut definition = definition();
        definition.colors.remove("app_bg");

        assert!(matches!(
            definition.resolve(),
            Err(ThemeDefinitionError::MissingColorField(field)) if field == "app_bg"
        ));
    }

    #[test]
    fn undefined_variable_names_the_field_and_reference() {
        let mut definition = definition();
        definition
            .colors
            .insert("app_bg".to_string(), "$missing".to_string());

        assert!(matches!(
            definition.resolve(),
            Err(ThemeDefinitionError::UndefinedVariable { field, variable })
                if field == "app_bg" && variable == "missing"
        ));
    }

    #[test]
    fn variables_must_be_named_and_contain_literal_colors() {
        let mut invalid_name_definition = definition();
        invalid_name_definition
            .variables
            .insert("invalid-name".to_string(), "#123456".to_string());
        assert!(matches!(
            invalid_name_definition.resolve(),
            Err(ThemeDefinitionError::InvalidVariableName(name)) if name == "invalid-name"
        ));

        let mut chained_variable_definition = definition();
        chained_variable_definition
            .variables
            .insert("accent".to_string(), "$other".to_string());
        assert!(matches!(
            chained_variable_definition.resolve(),
            Err(ThemeDefinitionError::InvalidVariableColor { name, .. }) if name == "accent"
        ));
    }

    #[test]
    fn invalid_hex_color_names_the_field() {
        let mut definition = definition();
        definition
            .colors
            .insert("app_bg".to_string(), "#12XX56".to_string());

        assert!(matches!(
            definition.resolve(),
            Err(ThemeDefinitionError::InvalidFieldColor { field, .. }) if field == "app_bg"
        ));
    }

    #[test]
    fn unsupported_schema_is_rejected() {
        let mut definition = definition();
        definition.schema_version += 1;

        assert!(matches!(
            definition.resolve(),
            Err(ThemeDefinitionError::UnsupportedSchema { found: 2, .. })
        ));
    }
}
