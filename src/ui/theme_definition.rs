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

    pub fn resolve(mut self) -> Result<ResolvedTheme, ThemeDefinitionError> {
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

        self.colors
            .entry("scan_organizer_backdrop".to_string())
            .or_insert_with(|| "#00000033".to_string());
        let surface_fallback = self
            .colors
            .get("toast_bg")
            .cloned()
            .unwrap_or_else(|| "#111113".to_string());
        self.colors
            .entry("scan_organizer_surface".to_string())
            .or_insert(surface_fallback);
        let border_fallback = self
            .colors
            .get("settings_border")
            .cloned()
            .unwrap_or_else(|| "#FFFFFF14".to_string());
        self.colors
            .entry("scan_organizer_border".to_string())
            .or_insert(border_fallback);
        for (field, value) in [
            ("toast_dismiss_hover", "#FFFFFF14"),
            ("scan_organizer_heading", "#FAFAFA"),
            ("scan_organizer_text", "#FFFFFFE6"),
            ("scan_organizer_muted", "#A1A1AA"),
            ("scan_organizer_divider", "#FFFFFF14"),
            ("scan_organizer_metric_surface", "#FFFFFF0A"),
            ("scan_organizer_discovered_value", "#4ADE80"),
            ("scan_organizer_new_value", "#8AB4F8"),
            ("scan_organizer_updated_value", "#FDBA74"),
            ("scan_organizer_metric_label", "#A1A1AA"),
            ("scan_organizer_error_surface", "#FFFFFF08"),
            ("scan_organizer_error_border", "#FFFFFF14"),
            ("scan_organizer_playlist_surface", "#FFFFFF08"),
            ("scan_organizer_playlist_hover", "#FFFFFF14"),
            ("scan_organizer_playlist_border", "#FFFFFF14"),
            ("scan_organizer_playlist_placeholder_surface", "#27272A"),
            ("scan_organizer_playlist_placeholder_icon", "#A1A1AA"),
            ("scan_organizer_primary_action_bg", "#FFFFFF00"),
            ("scan_organizer_primary_action_hover", "#FAFAFA"),
            ("scan_organizer_primary_action_border", "#FFFFFFA3"),
            ("scan_organizer_primary_action_text", "#FAFAFA"),
            ("scan_organizer_primary_action_hover_text", "#18181B"),
            ("scan_organizer_secondary_action_bg", "#FFFFFF00"),
            ("scan_organizer_secondary_action_hover", "#FFFFFF0A"),
            ("scan_organizer_secondary_action_border", "#FFFFFFA3"),
            ("scan_organizer_secondary_action_text", "#FAFAFA"),
            ("scan_organizer_secondary_action_hover_text", "#FAFAFA"),
            ("scan_organizer_success", "#4ADE80"),
            ("music_sources_text", "#FAFAFA"),
            ("music_sources_muted", "#A1A1AA"),
            ("music_sources_surface", "#09090B"),
            ("music_sources_card", "#FFFFFF0A"),
            ("music_sources_card_hover", "#FFFFFF14"),
            ("music_sources_border", "#FFFFFF14"),
            ("music_sources_control", "#FFFFFF0A"),
            ("music_sources_control_hover", "#FFFFFF14"),
            ("music_sources_primary", "#FFFFFF00"),
            ("music_sources_primary_hover", "#FFFFFF"),
            ("music_sources_primary_text", "#09090B"),
            ("music_sources_primary_hover_text", "#09090B"),
            ("music_sources_available", "#4ADE80"),
            ("music_sources_unavailable", "#F87171"),
            ("music_sources_backdrop", "#00000033"),
            ("music_sources_dialog", "#111113"),
            ("music_sources_dialog_border", "#FFFFFF14"),
            ("music_sources_warning_surface", "#EF444410"),
            ("music_sources_warning_text", "#F87171"),
            ("music_sources_metric_surface", "#FFFFFF0A"),
        ] {
            self.colors
                .entry(field.to_string())
                .or_insert_with(|| value.to_string());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_themes_resolve_scan_organizer_palette() {
        let bundled = [
            include_str!("../../assets/themes/wiremann_dark.ron"),
            include_str!("../../assets/themes/wiremann_light.ron"),
            include_str!("../../assets/themes/catppuccin_frappe.ron"),
            include_str!("../../assets/themes/catppuccin_latte.ron"),
            include_str!("../../assets/themes/catppuccin_macchiato.ron"),
            include_str!("../../assets/themes/catppuccin_mocha.ron"),
            include_str!("../../assets/themes/dracula.ron"),
            include_str!("../../assets/themes/nord.ron"),
        ];

        for source in bundled {
            let resolved = ThemeDefinition::parse(source).unwrap().resolve().unwrap();
            assert_ne!(
                resolved.theme.scan_organizer_playlist_border,
                gpui::rgba(0x00000000)
            );
        }
    }

    #[test]
    fn older_themes_get_popup_and_toast_colors_from_existing_theme_colors() {
        let mut definition = ThemeDefinition::parse(BUILTIN_THEME).unwrap();
        for field in [
            "toast_dismiss_hover",
            "scan_organizer_backdrop",
            "scan_organizer_surface",
            "scan_organizer_border",
            "scan_organizer_heading",
            "scan_organizer_text",
            "scan_organizer_muted",
            "scan_organizer_divider",
            "scan_organizer_metric_surface",
            "scan_organizer_discovered_value",
            "scan_organizer_new_value",
            "scan_organizer_updated_value",
            "scan_organizer_metric_label",
            "scan_organizer_error_surface",
            "scan_organizer_error_border",
            "scan_organizer_playlist_surface",
            "scan_organizer_playlist_hover",
            "scan_organizer_playlist_border",
            "scan_organizer_playlist_placeholder_surface",
            "scan_organizer_playlist_placeholder_icon",
            "scan_organizer_primary_action_bg",
            "scan_organizer_primary_action_hover",
            "scan_organizer_primary_action_border",
            "scan_organizer_primary_action_text",
            "scan_organizer_primary_action_hover_text",
            "scan_organizer_secondary_action_bg",
            "scan_organizer_secondary_action_hover",
            "scan_organizer_secondary_action_border",
            "scan_organizer_secondary_action_text",
            "scan_organizer_secondary_action_hover_text",
            "scan_organizer_success",
        ] {
            definition.colors.remove(field);
        }

        let theme = definition.resolve().unwrap().theme;
        assert_eq!(theme.scan_organizer_surface, theme.toast_bg);
        assert_ne!(theme.toast_dismiss_hover, gpui::rgba(0x00000000));
        assert_eq!(theme.scan_organizer_border, theme.settings_border);
        assert_eq!(theme.scan_organizer_backdrop.a, 0x33_u8 as f32 / 255.0);
        assert_eq!(theme.scan_organizer_heading, gpui::rgb(0xFAFAFA));
        assert_eq!(theme.scan_organizer_primary_action_bg.a, 0.0);
        assert_eq!(
            theme.scan_organizer_primary_action_hover_text,
            gpui::rgb(0x18181B)
        );
    }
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
