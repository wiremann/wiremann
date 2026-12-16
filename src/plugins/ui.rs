use crate::ui::theme::Theme;
use wiremann_plugin_api::ui::{PluginTheme, PluginUiContext};

impl From<&Theme> for PluginUiContext {
    fn from(theme: &Theme) -> Self {
        Self {
            theme: PluginTheme {
                font_family: "Space Grotesk",
                background: theme.app_bg,
                surface: theme.settings_control_bg,
                surface_hover: theme.settings_control_bg_hover,
                text: theme.settings_text,
                muted_text: theme.settings_muted,
                border: theme.settings_border,
                accent: theme.settings_accent,
                destructive: theme.settings_destructive,
                input_background: theme.settings_control_bg,
                input_focus_border: theme.settings_accent,
                input_text: theme.settings_text,
                input_placeholder: theme.settings_muted,
                input_caret: theme.settings_text,
                input_selection: theme.settings_dropdown_item_bg_selected,
                dropdown_background: theme.settings_dropdown_menu_bg,
                dropdown_selected_background: theme.settings_dropdown_item_bg_selected,
                dropdown_hover_background: theme.settings_dropdown_item_bg_hover,
                toggle_thumb_active: theme.settings_toggle_thumb_active_bg,
                toggle_thumb_inactive: theme.settings_toggle_thumb_inactive_bg,
            },
        }
    }
}
