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
            ("library_plugins_card_bg", "#09090B"),
            ("library_plugins_card_border", "#FFFFFF14"),
            ("library_plugins_title_text", "#FAFAFA"),
            ("library_plugins_metadata_text", "#71717A"),
            ("library_plugins_description_text", "#A1A1AA"),
            ("library_plugins_error_text", "#F87171"),
            ("library_plugins_icon_bg", "#111113"),
            ("library_plugins_icon_border", "#FFFFFF14"),
            ("library_plugins_icon", "#71717A"),
            ("library_plugins_status_running_bg", "#4ADE8018"),
            ("library_plugins_status_running_text", "#4ADE80"),
            ("library_plugins_status_disabled_bg", "#F8717118"),
            ("library_plugins_status_disabled_text", "#F87171"),
            ("library_plugins_status_failed_bg", "#EF444426"),
            ("library_plugins_status_failed_text", "#F87171"),
            ("library_plugins_status_pending_bg", "#FFFFFF0A"),
            ("library_plugins_status_pending_text", "#A1A1AA"),
            ("library_plugins_action_bg", "#FFFFFF0A"),
            ("library_plugins_action_bg_hover", "#FFFFFF14"),
            ("library_plugins_action_border", "#FFFFFF22"),
            ("library_plugins_action_text", "#FAFAFA"),
            ("library_plugins_toggle_active_bg", "#22C55E"),
            ("library_plugins_toggle_inactive_bg", "#FFFFFF0A"),
            ("library_plugins_toggle_border", "#FFFFFF22"),
            ("library_plugins_toggle_thumb_active_bg", "#FFFFFF"),
            ("library_plugins_toggle_thumb_inactive_bg", "#71717A"),
            ("library_plugins_toggle_label", "#A1A1AA"),
            ("library_plugins_discover_tab_bg", "#FFFFFF08"),
            ("library_plugins_discover_tab_active_bg", "#FFFFFF1A"),
            ("library_plugins_discover_tab_border", "#FFFFFF14"),
            ("library_plugins_discover_tab_text", "#A1A1AA"),
            ("library_plugins_discover_tab_active_text", "#FAFAFA"),
            ("library_plugins_discover_card_bg", "#111113"),
            ("library_plugins_discover_card_border", "#FFFFFF14"),
            ("library_plugins_discover_title", "#FAFAFA"),
            ("library_plugins_discover_metadata", "#A1A1AA"),
            ("library_plugins_discover_description", "#D4D4D8"),
            ("library_plugins_discover_action_bg", "#FFFFFF0A"),
            ("library_plugins_discover_action_bg_hover", "#FFFFFF14"),
            ("library_plugins_discover_action_border", "#FFFFFF22"),
            ("library_plugins_discover_action_text", "#FAFAFA"),
            ("library_plugins_discover_warning_bg", "#F59E0B12"),
            ("library_plugins_discover_warning_border", "#F59E0B40"),
            ("library_plugins_discover_warning_text", "#FCD34D"),
            ("library_plugins_discover_notice_bg", "#4ADE8018"),
            ("library_plugins_discover_notice_border", "#4ADE8040"),
            ("library_plugins_discover_notice_text", "#4ADE80"),
            ("library_plugins_discover_error_bg", "#F8717118"),
            ("library_plugins_discover_error_border", "#F8717140"),
            ("library_plugins_discover_error_text", "#FCA5A5"),
        ] {
            self.colors
                .entry(field.to_string())
                .or_insert_with(|| value.to_string());
        }
        for (field, source) in [
            ("queue_search_surface", "player_panel_bg"),
            ("queue_search_border", "border"),
            ("queue_search_focused_border", "player_panel_tab_bg_active"),
            ("queue_search_text", "queue_item_title_text"),
            ("queue_search_placeholder", "queue_item_artist_text"),
            ("queue_search_caret", "player_panel_tab_bg_active"),
            ("queue_search_selection", "queue_item_bg_hover"),
            ("library_tracks_search_surface", "library_sort_controls_bg"),
            (
                "library_tracks_search_border",
                "library_sort_controls_border",
            ),
            (
                "library_tracks_search_focused_border",
                "library_tracks_section_title",
            ),
            (
                "library_tracks_search_text",
                "library_tracks_section_table_title",
            ),
            (
                "library_tracks_search_placeholder",
                "library_tracks_section_table_header_text",
            ),
            (
                "library_tracks_search_caret",
                "library_tracks_section_title",
            ),
            (
                "library_tracks_search_selection",
                "library_tracks_section_bg_hover",
            ),
            ("library_albums_search_surface", "library_albums_section_bg"),
            (
                "library_albums_search_border",
                "library_sort_controls_border",
            ),
            (
                "library_albums_search_focused_border",
                "library_albums_section_title",
            ),
            (
                "library_albums_search_text",
                "library_albums_section_title_text",
            ),
            (
                "library_albums_search_placeholder",
                "library_albums_section_meta_text",
            ),
            (
                "library_albums_search_caret",
                "library_albums_section_title",
            ),
            (
                "library_albums_search_selection",
                "library_albums_section_bg_hover",
            ),
            (
                "library_artists_search_surface",
                "library_artists_section_bg",
            ),
            (
                "library_artists_search_border",
                "library_sort_controls_border",
            ),
            (
                "library_artists_search_focused_border",
                "library_artists_section_title",
            ),
            (
                "library_artists_search_text",
                "library_artists_section_title_text",
            ),
            (
                "library_artists_search_placeholder",
                "library_artists_section_meta_text",
            ),
            (
                "library_artists_search_caret",
                "library_artists_section_title",
            ),
            (
                "library_artists_search_selection",
                "library_artists_section_bg_hover",
            ),
            (
                "library_playlists_search_surface",
                "library_playlists_section_bg",
            ),
            (
                "library_playlists_search_border",
                "library_sort_controls_border",
            ),
            (
                "library_playlists_search_focused_border",
                "library_playlists_section_title",
            ),
            (
                "library_playlists_search_text",
                "library_playlists_section_title_text",
            ),
            (
                "library_playlists_search_placeholder",
                "library_playlists_section_meta_text",
            ),
            (
                "library_playlists_search_caret",
                "library_playlists_section_title",
            ),
            (
                "library_playlists_search_selection",
                "library_playlists_section_bg_hover",
            ),
            ("library_favorites_search_surface", "library_bg"),
            (
                "library_favorites_search_border",
                "library_tracks_section_table_header_border",
            ),
            (
                "library_favorites_search_focused_border",
                "library_favorites_section_title",
            ),
            (
                "library_favorites_search_text",
                "library_tracks_section_table_title",
            ),
            (
                "library_favorites_search_placeholder",
                "library_tracks_section_table_header_text",
            ),
            (
                "library_favorites_search_caret",
                "library_favorites_section_title",
            ),
            (
                "library_favorites_search_selection",
                "library_tracks_section_bg_hover",
            ),
        ] {
            if !self.colors.contains_key(field)
                && let Some(value) = self.colors.get(source).cloned()
            {
                self.colors.insert(field.to_string(), value);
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

        let theme =
            Theme::from_color_values(resolved).map_err(ThemeDefinitionError::MissingColorField)?;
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
