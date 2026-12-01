use gpui::{Rgba, rgb, rgba};

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    // App
    pub app_bg: Rgba,

    // Titlebar
    pub titlebar_bg: Rgba,
    pub titlebar_text: Rgba,
    pub titlebar_window_icons_text: Rgba,
    pub titlebar_window_icons_bg_hover: Rgba,

    // Page Switcher
    pub switcher_bg: Rgba,
    pub switcher_active_bg: Rgba,
    pub switcher_text: Rgba,
    pub switcher_text_hover: Rgba,
    pub switcher_text_active: Rgba,

    // Player
    pub player_bg: Rgba,
    pub player_title_text: Rgba,
    pub player_artist_text: Rgba,
    pub player_icons_text: Rgba,
    pub player_icons_text_hover: Rgba,
    pub player_icons_text_active: Rgba,
    pub player_icons_bg_hover: Rgba,
    pub player_icons_bg_active: Rgba,
    pub player_play_pause_bg: Rgba,
    pub player_play_pause_bg_hover: Rgba,
    pub player_play_pause_text: Rgba,

    // Player panel
    pub player_panel_bg: Rgba,
    pub player_panel_tab_bg: Rgba,
    pub player_panel_tab_bg_hover: Rgba,
    pub player_panel_tab_bg_active: Rgba,
    pub player_panel_tab_text: Rgba,
    pub player_panel_tab_text_hover: Rgba,
    pub player_panel_tab_text_active: Rgba,
    pub player_panel_show_hide_text: Rgba,
    pub player_panel_show_hide_text_hover: Rgba,
    pub player_panel_show_hide_bg_hover: Rgba,

    // Queue
    pub queue_item_title_text: Rgba,
    pub queue_item_current_title_text: Rgba,
    pub queue_item_artist_text: Rgba,
    pub queue_item_bg_hover: Rgba,
    pub queue_item_bg_current: Rgba,

    // Lyrics
    pub lyrics_text_active: Rgba,
    pub lyrics_text_inactive: Rgba,
    pub lyrics_loading_icon: Rgba,
    pub lyrics_loading_text: Rgba,
    pub lyrics_empty_text: Rgba,
    pub lyrics_fade_top: Rgba,
    pub lyrics_fade_bottom: Rgba,

    // Controlbar
    pub playback_slider_track_bg: Rgba,
    pub playback_slider_fill: Rgba,
    pub playback_position_text: Rgba,
    pub volume_icon_text: Rgba,
    pub volume_slider_track: Rgba,
    pub volume_slider_fill: Rgba,

    // Dock
    pub dock_surface: Rgba,
    pub dock_border: Rgba,
    pub dock_text_primary: Rgba,
    pub dock_text_secondary: Rgba,
    pub dock_icon: Rgba,
    pub dock_icon_hover: Rgba,
    pub dock_icon_active: Rgba,
    pub dock_icon_bg: Rgba,
    pub dock_icon_bg_hover: Rgba,
    pub dock_icon_bg_active: Rgba,
    pub dock_play_pause_bg: Rgba,
    pub dock_play_pause_bg_hover: Rgba,
    pub dock_play_pause_text: Rgba,
    pub dock_seek_track: Rgba,
    pub dock_seek_fill: Rgba,
    pub dock_volume_track: Rgba,
    pub dock_volume_fill: Rgba,

    // Library
    pub library_bg: Rgba,
    pub library_text: Rgba,

    // Library sort controls
    pub library_sort_controls_bg: Rgba,
    pub library_sort_controls_border: Rgba,
    pub library_sort_controls_text: Rgba,
    pub library_sort_controls_icon: Rgba,
    pub library_sort_controls_divider: Rgba,
    pub library_sort_controls_hover_bg: Rgba,
    pub library_sort_menu_bg: Rgba,
    pub library_sort_menu_border: Rgba,
    pub library_sort_menu_item_text: Rgba,
    pub library_sort_menu_item_text_selected: Rgba,
    pub library_sort_menu_item_text_hover: Rgba,
    pub library_sort_menu_item_bg_selected: Rgba,
    pub library_sort_menu_item_bg_hover: Rgba,

    // Sidebar
    pub library_sidebar_bg: Rgba,
    pub library_sidebar_item_text: Rgba,
    pub library_sidebar_group_text: Rgba,
    pub library_sidebar_item_bg_hover: Rgba,
    pub library_sidebar_item_bg_active: Rgba,
    pub library_sidebar_item_text_active: Rgba,
    pub library_sidebar_item_text_hover: Rgba,
    pub library_sidebar_item_icon_active: Rgba,
    pub library_sidebar_toggle_text: Rgba,
    pub library_sidebar_toggle_text_hover: Rgba,
    pub library_sidebar_toggle_bg: Rgba,
    pub library_sidebar_toggle_bg_hover: Rgba,

    // Library Page Home Section
    pub library_home_section_title: Rgba,
    pub library_home_section_meta: Rgba,
    pub library_home_section_see_all_text: Rgba,
    pub library_home_section_see_all_text_hover: Rgba,
    pub library_home_section_card_bg: Rgba,
    pub library_home_section_card_bg_hover: Rgba,
    pub library_home_section_card_border: Rgba,
    pub library_home_section_card_title: Rgba,
    pub library_home_section_card_meta: Rgba,

    // Library Page Albums Section
    pub library_albums_section_title: Rgba,
    pub library_albums_section_bg: Rgba,
    pub library_albums_section_bg_hover: Rgba,
    pub library_albums_section_title_text: Rgba,
    pub library_albums_section_meta_text: Rgba,
    pub library_albums_section_empty_text: Rgba,

    // Library Page Album View Section
    pub library_album_section_table_header_text: Rgba,
    pub library_album_section_table_header_border: Rgba,
    pub library_album_section_table_serial_number_text: Rgba,
    pub library_album_section_table_title: Rgba,
    pub library_album_section_table_artist: Rgba,
    pub library_album_section_table_album: Rgba,
    pub library_album_section_table_duration: Rgba,
    pub library_album_section_bg_hover: Rgba,
    pub library_album_section_header_title: Rgba,
    pub library_album_section_header_meta: Rgba,
    pub library_album_section_button_bg: Rgba,
    pub library_album_section_button_text: Rgba,
    pub library_album_section_button_secondary_bg: Rgba,
    pub library_album_section_button_secondary_text: Rgba,

    // Library Page Artists Section
    pub library_artists_section_title: Rgba,
    pub library_artists_section_bg: Rgba,
    pub library_artists_section_bg_hover: Rgba,
    pub library_artists_section_title_text: Rgba,
    pub library_artists_section_meta_text: Rgba,
    pub library_artists_section_empty_text: Rgba,

    // Library Page Artist View Section
    pub library_artist_section_table_header_text: Rgba,
    pub library_artist_section_table_header_border: Rgba,
    pub library_artist_section_table_serial_number_text: Rgba,
    pub library_artist_section_table_title: Rgba,
    pub library_artist_section_table_artist: Rgba,
    pub library_artist_section_table_album: Rgba,
    pub library_artist_section_table_duration: Rgba,
    pub library_artist_section_bg_hover: Rgba,
    pub library_artist_section_header_title: Rgba,
    pub library_artist_section_header_meta: Rgba,
    pub library_artist_section_button_bg: Rgba,
    pub library_artist_section_button_text: Rgba,
    pub library_artist_section_button_secondary_bg: Rgba,
    pub library_artist_section_button_secondary_text: Rgba,

    // Library Page Favorites Section
    pub library_favorites_section_title: Rgba,

    // Library Page Stats Section
    pub library_stats_section_title: Rgba,
    pub library_stats_banner_gradient_start: Rgba,
    pub library_stats_banner_gradient_end: Rgba,
    pub library_stats_banner_text: Rgba,
    pub library_stats_banner_muted: Rgba,
    pub library_stats_banner_accent: Rgba,
    pub library_stats_banner_button_bg: Rgba,
    pub library_stats_banner_button_text: Rgba,
    pub library_stats_banner_border: Rgba,
    pub library_stats_pill_bg: Rgba,
    pub library_stats_section_meta: Rgba,
    pub library_stats_card_bg: Rgba,
    pub library_stats_card_value: Rgba,
    pub library_stats_card_label: Rgba,
    pub library_stats_rank: Rgba,
    pub library_stats_table_text: Rgba,
    pub library_stats_table_meta: Rgba,
    pub library_stats_row_hover: Rgba,

    // Library Page Settings Section
    pub settings_sidebar_bg: Rgba,
    pub settings_sidebar_text: Rgba,
    pub settings_sidebar_text_active: Rgba,
    pub settings_sidebar_bg_active: Rgba,
    pub settings_title: Rgba,
    pub settings_text: Rgba,
    pub settings_muted: Rgba,
    pub settings_border: Rgba,
    pub settings_control_bg: Rgba,
    pub settings_control_bg_hover: Rgba,
    pub settings_dropdown_control_bg: Rgba,
    pub settings_dropdown_menu_bg: Rgba,
    pub settings_dropdown_item_bg_selected: Rgba,
    pub settings_dropdown_item_bg_hover: Rgba,
    pub settings_dropdown_item_text_hover: Rgba,
    pub settings_toggle_thumb_active_bg: Rgba,
    pub settings_toggle_thumb_inactive_bg: Rgba,
    pub settings_accent: Rgba,
    pub settings_destructive: Rgba,

    // Library Page Plugins Section
    pub library_plugins_section_title: Rgba,

    // Library Page Tracks Section
    pub library_tracks_section_title: Rgba,
    pub library_tracks_section_table_header_text: Rgba,
    pub library_tracks_section_table_header_border: Rgba,
    pub library_tracks_section_table_serial_number_text: Rgba,
    pub library_tracks_section_table_title: Rgba,
    pub library_tracks_section_table_artist: Rgba,
    pub library_tracks_section_table_album: Rgba,
    pub library_tracks_section_table_duration: Rgba,
    pub library_tracks_section_bg_hover: Rgba,

    // Library Page Playlists Section
    pub library_playlists_section_title: Rgba,
    pub library_playlists_section_bg: Rgba,
    pub library_playlists_section_bg_hover: Rgba,
    pub library_playlists_section_bg_active: Rgba,
    pub library_playlists_section_title_text: Rgba,
    pub library_playlists_section_meta_text: Rgba,
    pub library_playlists_section_empty_text: Rgba,
    pub library_playlists_section_create_button_bg: Rgba,
    pub library_playlists_section_create_button_bg_hover: Rgba,
    pub library_playlists_section_create_button_text: Rgba,

    // Library Page Playlist View Section
    pub library_playlist_section_table_header_text: Rgba,
    pub library_playlist_section_table_header_border: Rgba,
    pub library_playlist_section_table_serial_number_text: Rgba,
    pub library_playlist_section_table_title: Rgba,
    pub library_playlist_section_table_artist: Rgba,
    pub library_playlist_section_table_album: Rgba,
    pub library_playlist_section_table_duration: Rgba,
    pub library_playlist_section_bg_hover: Rgba,
    pub library_playlist_section_header_title: Rgba,
    pub library_playlist_section_header_meta: Rgba,
    pub library_playlist_section_button_bg: Rgba,
    pub library_playlist_section_button_text: Rgba,
    pub library_playlist_section_button_secondary_bg: Rgba,
    pub library_playlist_section_button_secondary_text: Rgba,
    pub library_playlist_section_button_secondary_bg_hover: Rgba,
    pub library_playlist_section_menu_bg: Rgba,
    pub library_playlist_section_menu_item_bg: Rgba,
    pub library_playlist_section_menu_item_bg_hover: Rgba,
    pub library_playlist_section_delete_text: Rgba,
    pub library_playlist_section_delete_bg_hover: Rgba,

    // Keyboard shortcuts
    pub keyboard_shortcuts_overlay_bg: Rgba,
    pub keyboard_shortcuts_dialog_bg: Rgba,
    pub keyboard_shortcuts_key_bg: Rgba,
    pub keyboard_shortcuts_text: Rgba,

    // Image loading
    pub image_loading_indicator: Rgba,
    pub image_placeholder_bg: Rgba,
    pub image_placeholder_icon: Rgba,

    // Toasts
    pub toast_bg: Rgba,
    pub toast_text: Rgba,

    pub toast_info_accent: Rgba,
    pub toast_success_accent: Rgba,
    pub toast_error_accent: Rgba,
    pub toast_progress_bg: Rgba,
    pub toast_progress_fill: Rgba,

    // Common
    pub border: Rgba,
    pub scrollbar_thumb: Rgba,
    pub resize_handle_indicator: Rgba,
    pub resize_handle_bg_hover: Rgba,
}

impl Default for Theme {
    #[allow(clippy::unreadable_literal)]
    fn default() -> Self {
        Theme {
            app_bg: rgb(0x050505),

            titlebar_bg: rgb(0x050505),
            titlebar_text: rgb(0xFFFFFF),
            titlebar_window_icons_text: rgba(0xFFFFFFCC),
            titlebar_window_icons_bg_hover: rgba(0xFFFFFF14),

            switcher_bg: rgba(0xFFFFFF0A),
            switcher_active_bg: rgb(0xF5F5F5),
            switcher_text: rgba(0xFFFFFF99),
            switcher_text_hover: rgb(0xFFFFFF),
            switcher_text_active: rgb(0x050505),

            player_bg: rgba(0x050505A0),
            player_title_text: rgb(0xFAFAFA),
            player_artist_text: rgb(0x71717A),

            player_icons_text: rgb(0x71717A),
            player_icons_text_hover: rgb(0xFFFFFF),
            player_icons_text_active: rgb(0xFFFFFF),

            player_icons_bg_hover: rgba(0xFFFFFF0F),
            player_icons_bg_active: rgba(0xFFFFFF14),

            player_play_pause_bg: rgb(0xF5F5F5),
            player_play_pause_bg_hover: rgb(0xFFFFFF),
            player_play_pause_text: rgb(0x050505),

            player_panel_bg: rgba(0x050505A0),
            player_panel_tab_bg: rgba(0xFFFFFF00),
            player_panel_tab_bg_hover: rgba(0xFFFFFF12),
            player_panel_tab_bg_active: rgba(0xFFFFFF24),

            player_panel_tab_text: rgb(0x71717A),
            player_panel_tab_text_hover: rgb(0x71717A),
            player_panel_tab_text_active: rgb(0xFAFAFA),

            player_panel_show_hide_text: rgba(0xFFFFFFCC),
            player_panel_show_hide_text_hover: rgb(0xFFFFFF),
            player_panel_show_hide_bg_hover: rgba(0xFFFFFF24),

            queue_item_title_text: rgb(0xFAFAFA),
            queue_item_current_title_text: rgb(0xFFFFFF),
            queue_item_artist_text: rgb(0x71717A),

            queue_item_bg_hover: rgba(0xFFFFFF08),
            queue_item_bg_current: rgba(0xFFFFFF10),

            lyrics_text_active: rgb(0xFFFFFF),
            lyrics_text_inactive: rgba(0xFFFFFF66),

            lyrics_loading_icon: rgba(0xFFFFFFA3),
            lyrics_loading_text: rgba(0xFFFFFFA3),

            lyrics_empty_text: rgba(0xFFFFFFA3),

            lyrics_fade_top: rgb(0x000000),
            lyrics_fade_bottom: rgb(0x000000),

            playback_slider_track_bg: rgba(0xFFFFFF14),
            playback_slider_fill: rgb(0xFAFAFA),
            playback_position_text: rgb(0x71717A),

            volume_icon_text: rgb(0x71717A),
            volume_slider_track: rgba(0xFFFFFF14),
            volume_slider_fill: rgb(0xFAFAFA),

            dock_surface: rgba(0x111111F5),
            dock_border: rgba(0xFFFFFF14),
            dock_text_primary: rgb(0xFAFAFA),
            dock_text_secondary: rgb(0x71717A),
            dock_icon: rgb(0xA1A1AA),
            dock_icon_hover: rgb(0xFFFFFF),
            dock_icon_active: rgb(0xFAFAFA),
            dock_icon_bg: rgba(0xFFFFFF00),
            dock_icon_bg_hover: rgba(0xFFFFFF10),
            dock_icon_bg_active: rgba(0xFFFFFF18),
            dock_play_pause_bg: rgb(0xF5F5F5),
            dock_play_pause_bg_hover: rgb(0xFFFFFF),
            dock_play_pause_text: rgb(0x050505),
            dock_seek_track: rgba(0xFFFFFF14),
            dock_seek_fill: rgb(0xFAFAFA),
            dock_volume_track: rgba(0xFFFFFF14),
            dock_volume_fill: rgb(0xFAFAFA),

            library_bg: rgb(0x050505),
            library_text: rgb(0xFAFAFA),

            library_sort_controls_bg: rgb(0x050505),
            library_sort_controls_border: rgba(0xFFFFFF22),
            library_sort_controls_text: rgba(0xFFFFFFE6),
            library_sort_controls_icon: rgba(0xFFFFFFB8),
            library_sort_controls_divider: rgba(0xFFFFFF22),
            library_sort_controls_hover_bg: rgba(0xFFFFFF14),
            library_sort_menu_bg: rgb(0x111113),
            library_sort_menu_border: rgba(0xFFFFFF14),
            library_sort_menu_item_text: rgba(0xFFFFFFCC),
            library_sort_menu_item_text_selected: rgb(0xFFFFFF),
            library_sort_menu_item_text_hover: rgb(0xFFFFFF),
            library_sort_menu_item_bg_selected: rgba(0xFFFFFF14),
            library_sort_menu_item_bg_hover: rgba(0xFFFFFF24),

            library_sidebar_bg: rgb(0x050505),
            library_sidebar_group_text: rgb(0x71717A),

            library_sidebar_item_bg_hover: rgba(0xFFFFFF00),
            library_sidebar_item_bg_active: rgb(0xFFFFFF),
            library_sidebar_item_text: rgb(0x71717A),
            library_sidebar_item_text_active: rgb(0xFFFFFF),
            library_sidebar_item_text_hover: rgb(0xFFFFFF),
            library_sidebar_item_icon_active: rgb(0x050505),
            library_sidebar_toggle_text: rgba(0xFFFFFFCC),
            library_sidebar_toggle_text_hover: rgb(0xFFFFFF),
            library_sidebar_toggle_bg: rgba(0x00000000),
            library_sidebar_toggle_bg_hover: rgba(0xFFFFFF24),

            library_home_section_title: rgb(0xFFFFFF),
            library_home_section_meta: rgb(0x71717A),
            library_home_section_see_all_text: rgb(0x71717A),
            library_home_section_see_all_text_hover: rgb(0xFFFFFF),
            library_home_section_card_bg: rgba(0xFFFFFF08),
            library_home_section_card_bg_hover: rgba(0xFFFFFF14),
            library_home_section_card_border: rgba(0xFFFFFF14),
            library_home_section_card_title: rgb(0xFAFAFA),
            library_home_section_card_meta: rgb(0x71717A),
            library_albums_section_title: rgb(0xFFFFFF),
            library_albums_section_bg: rgba(0xFFFFFF00),
            library_albums_section_bg_hover: rgba(0xFFFFFF08),
            library_albums_section_title_text: rgb(0xFAFAFA),
            library_albums_section_meta_text: rgb(0x71717A),
            library_albums_section_empty_text: rgb(0x71717A),

            library_album_section_table_header_text: rgb(0x71717A),
            library_album_section_table_header_border: rgba(0xFFFFFF14),
            library_album_section_table_serial_number_text: rgb(0x71717A),
            library_album_section_table_title: rgb(0xFAFAFA),
            library_album_section_table_artist: rgb(0x71717A),
            library_album_section_table_album: rgb(0x71717A),
            library_album_section_table_duration: rgb(0x71717A),
            library_album_section_bg_hover: rgba(0xFFFFFF14),
            library_album_section_header_title: rgb(0xFFFFFF),
            library_album_section_header_meta: rgb(0x71717A),
            library_album_section_button_bg: rgb(0xFAFAFA),
            library_album_section_button_text: rgb(0x09090B),
            library_album_section_button_secondary_bg: rgba(0xFFFFFF14),
            library_album_section_button_secondary_text: rgb(0xFAFAFA),

            library_artists_section_title: rgb(0xFFFFFF),
            library_artists_section_bg: rgba(0xFFFFFF00),
            library_artists_section_bg_hover: rgba(0xFFFFFF08),
            library_artists_section_title_text: rgb(0xFAFAFA),
            library_artists_section_meta_text: rgb(0x71717A),
            library_artists_section_empty_text: rgb(0x71717A),

            library_artist_section_table_header_text: rgb(0x71717A),
            library_artist_section_table_header_border: rgba(0xFFFFFF14),
            library_artist_section_table_serial_number_text: rgb(0x71717A),
            library_artist_section_table_title: rgb(0xFAFAFA),
            library_artist_section_table_artist: rgb(0x71717A),
            library_artist_section_table_album: rgb(0x71717A),
            library_artist_section_table_duration: rgb(0x71717A),
            library_artist_section_bg_hover: rgba(0xFFFFFF14),
            library_artist_section_header_title: rgb(0xFFFFFF),
            library_artist_section_header_meta: rgb(0x71717A),
            library_artist_section_button_bg: rgb(0xFAFAFA),
            library_artist_section_button_text: rgb(0x09090B),
            library_artist_section_button_secondary_bg: rgba(0xFFFFFF14),
            library_artist_section_button_secondary_text: rgb(0xFAFAFA),

            library_favorites_section_title: rgb(0xFFFFFF),
            library_stats_section_title: rgb(0xFFFFFF),
            library_stats_banner_gradient_start: rgb(0x111827),
            library_stats_banner_gradient_end: rgb(0x1F2937),
            library_stats_banner_text: rgb(0xFAFAFA),
            library_stats_banner_muted: rgba(0xFFFFFFC4),
            library_stats_banner_accent: rgba(0xFFFFFF14),
            library_stats_banner_button_bg: rgba(0xFFFFFF14),
            library_stats_banner_button_text: rgb(0xFAFAFA),
            library_stats_banner_border: rgba(0xFFFFFF14),
            library_stats_pill_bg: rgba(0x0505054D),
            library_stats_section_meta: rgb(0x71717A),
            library_stats_card_bg: rgba(0xFFFFFF0A),
            library_stats_card_value: rgb(0xFAFAFA),
            library_stats_card_label: rgb(0x71717A),
            library_stats_rank: rgb(0x71717A),
            library_stats_table_text: rgb(0xFAFAFA),
            library_stats_table_meta: rgb(0x71717A),
            library_stats_row_hover: rgba(0xFFFFFF08),
            settings_sidebar_bg: rgb(0x09090B),
            settings_sidebar_text: rgb(0xA1A1AA),
            settings_sidebar_text_active: rgb(0xFAFAFA),
            settings_sidebar_bg_active: rgba(0xFFFFFF12),
            settings_title: rgb(0xFAFAFA),
            settings_text: rgba(0xFFFFFFE6),
            settings_muted: rgb(0x71717A),
            settings_border: rgba(0xFFFFFF14),
            settings_control_bg: rgba(0xFFFFFF0A),
            settings_control_bg_hover: rgba(0xFFFFFF14),
            settings_dropdown_control_bg: rgb(0x050505),
            settings_dropdown_menu_bg: rgb(0x111113),
            settings_dropdown_item_bg_selected: rgba(0xFFFFFF14),
            settings_dropdown_item_bg_hover: rgba(0xFFFFFF24),
            settings_dropdown_item_text_hover: rgb(0xFFFFFF),
            settings_toggle_thumb_active_bg: rgb(0x050505),
            settings_toggle_thumb_inactive_bg: rgb(0x71717A),
            settings_accent: rgb(0xFAFAFA),
            settings_destructive: rgb(0xF87171),
            library_plugins_section_title: rgb(0xFFFFFF),

            library_tracks_section_title: rgb(0xFFFFFF),
            library_tracks_section_table_header_text: rgb(0x71717A),
            library_tracks_section_table_header_border: rgba(0xFFFFFF14),
            library_tracks_section_table_serial_number_text: rgb(0x71717A),
            library_tracks_section_table_title: rgb(0xFAFAFA),
            library_tracks_section_table_artist: rgb(0x71717A),
            library_tracks_section_table_album: rgb(0x71717A),
            library_tracks_section_table_duration: rgb(0x71717A),
            library_tracks_section_bg_hover: rgba(0xFFFFFF14),

            library_playlists_section_title: rgb(0xFFFFFF),
            library_playlists_section_bg: rgba(0xFFFFFF00),
            library_playlists_section_bg_hover: rgba(0xFFFFFF08),
            library_playlists_section_bg_active: rgba(0xFFFFFF10),
            library_playlists_section_title_text: rgb(0xFAFAFA),
            library_playlists_section_meta_text: rgb(0x71717A),
            library_playlists_section_empty_text: rgb(0x71717A),
            library_playlists_section_create_button_bg: rgb(0xFAFAFA),
            library_playlists_section_create_button_bg_hover: rgb(0xFFFFFF),
            library_playlists_section_create_button_text: rgb(0x050505),

            library_playlist_section_table_header_text: rgb(0x71717A),
            library_playlist_section_table_header_border: rgba(0xFFFFFF14),
            library_playlist_section_table_serial_number_text: rgb(0x71717A),
            library_playlist_section_table_title: rgb(0xFAFAFA),
            library_playlist_section_table_artist: rgb(0x71717A),
            library_playlist_section_table_album: rgb(0x71717A),
            library_playlist_section_table_duration: rgb(0x71717A),
            library_playlist_section_bg_hover: rgba(0xFFFFFF14),
            library_playlist_section_header_title: rgb(0xFFFFFF),
            library_playlist_section_header_meta: rgb(0x71717A),
            library_playlist_section_button_bg: rgb(0xFAFAFA),
            library_playlist_section_button_text: rgb(0x09090B),
            library_playlist_section_button_secondary_bg: rgba(0xFFFFFF14),
            library_playlist_section_button_secondary_text: rgb(0xFAFAFA),
            library_playlist_section_button_secondary_bg_hover: rgba(0xFFFFFF1F),
            library_playlist_section_menu_bg: rgb(0x111113),
            library_playlist_section_menu_item_bg: rgba(0xFFFFFF00),
            library_playlist_section_menu_item_bg_hover: rgba(0xFFFFFF14),
            library_playlist_section_delete_text: rgb(0xEF4444),
            library_playlist_section_delete_bg_hover: rgba(0xEF44440F),

            keyboard_shortcuts_overlay_bg: rgba(0x000000B3),
            keyboard_shortcuts_dialog_bg: rgb(0x1A1A1A),
            keyboard_shortcuts_key_bg: rgba(0xFFFFFF14),
            keyboard_shortcuts_text: rgb(0xFAFAFA),

            image_loading_indicator: rgb(0xFFFFFF),
            image_placeholder_bg: rgb(0x2C2931),
            image_placeholder_icon: rgb(0x5D5867),

            toast_bg: rgb(0x111113),
            toast_text: rgba(0xFFFFFFE6),

            toast_info_accent: rgb(0xFFFFFF),
            toast_success_accent: rgb(0x22C55E),
            toast_error_accent: rgb(0xEF4444),

            toast_progress_bg: rgba(0xFFFFFF14),
            toast_progress_fill: rgb(0xFAFAFA),

            border: rgba(0xFFFFFF22),

            scrollbar_thumb: rgba(0xFFFFFF26),
            resize_handle_indicator: rgba(0xFFFFFF26),
            resize_handle_bg_hover: rgba(0xFFFFFF10),
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct DominantColors {
    pub color1: Rgba,
    pub color2: Rgba,
    pub color3: Rgba,
    pub color4: Rgba,
}

impl Default for DominantColors {
    fn default() -> Self {
        DominantColors {
            color1: rgb(0x000000),
            color2: rgb(0x000000),
            color3: rgb(0x000000),
            color4: rgb(0x000000),
        }
    }
}

impl gpui::Global for Theme {}
impl gpui::Global for DominantColors {}
