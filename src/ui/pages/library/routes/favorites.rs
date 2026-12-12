use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, StatefulInteractiveElement, Styled, StyledImage,
    UniformListScrollHandle, Window, div, img, px, rems,
};

use crate::{
    controller::{Controller, state::TrackId},
    ui::{
        components::{
            Page,
            icons::{Icons, icon},
            image_cache::{ImageCache, image_with_loader},
            scrollbar::{RightPad, floating_scrollbar},
            text_box::{TextBoxColors, TextBoxState},
            uniform_list::uniform_list_with_scroll_past,
        },
        pages::library::routes::search::{
            SearchMatcher, focus_search_on_shortcut, rank_by_fields, search_box, search_value,
        },
        theme::Theme,
    },
};

const THUMBNAIL_MARGIN: usize = 16;

pub struct FavoritesSection {
    pub scroll_handle: UniformListScrollHandle,
    pub search: gpui::Entity<TextBoxState>,
}

impl FavoritesSection {
    fn render_track(index: usize, id: TrackId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let (track, artists, album) = {
            let state = controller.state.read(cx);

            let track = match state.library.tracks.get(&id) {
                Some(track) => track.clone(),
                None => return div().h_16(),
            };

            let artists = track
                .artists(&state.library)
                .map(|artist| artist.name.to_string())
                .collect::<Vec<_>>()
                .join(", ");

            let album = track
                .album(&state.library)
                .map_or_else(|| "Unknown".to_string(), |album| album.name.to_string());

            (track.clone(), artists, album)
        };

        let thumbnail = track
            .image_id
            .and_then(|id| cx.global_mut::<ImageCache>().get(&id));
        let loading = track.image_id.is_some_and(|id| {
            cx.global::<ImageCache>()
                .is_loading(id, crate::cacher::ImageKind::ThumbnailSmall)
        }) || cx
            .global::<ImageCache>()
            .is_track_loading(track.id, crate::cacher::ImageKind::ThumbnailSmall);

        let is_favorite = controller.is_favorite(id, cx);

        div().h_16().py_1().child(
            div()
                .id(format!("favorite_track_{:?}", track.id.0))
                .size_full()
                .flex()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .hover(|this| this.bg(theme.library_tracks_section_bg_hover))
                .on_click(move |_, _, cx| {
                    let controller = cx.global::<Controller>().clone();

                    controller.load_track(id, cx);
                    *cx.global_mut::<Page>() = Page::Player;
                })
                .child(
                    div()
                        .w_10()
                        .h_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(theme.library_tracks_section_table_serial_number_text)
                        .text_sm()
                        .font_family("JetBrains Mono")
                        .child(format!("{index:02}")),
                )
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .px_3()
                        .flex()
                        .gap_x_4()
                        .items_center()
                        .justify_start()
                        .child(
                            image_with_loader(
                                match thumbnail {
                                    Some(image) => img(ImageSource::Render(image.clone()))
                                        .object_fit(ObjectFit::Contain)
                                        .size_full()
                                        .border_1()
                                        .border_color(theme.border)
                                        .rounded_md(),
                                    None => img("icons/placeholder.svg")
                                        .bg(theme.image_placeholder_bg)
                                        .text_color(theme.image_placeholder_icon)
                                        .size_full()
                                        .object_fit(ObjectFit::Contain)
                                        .border_1()
                                        .border_color(theme.border)
                                        .rounded_md(),
                                },
                                loading,
                                format!("favorite_loader_{:?}", track.id.0),
                                &theme,
                            )
                            .w_11()
                            .h_11()
                            .flex_shrink_0(),
                        )
                        .child(
                            div().flex_1().flex().flex_col().justify_center().child(
                                div()
                                    .text_color(theme.library_tracks_section_table_title)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_base()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(track.title.to_string()),
                            ),
                        )
                        .overflow_hidden(),
                )
                .child(
                    div()
                        .w_1_3()
                        .max_w_1_3()
                        .h_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_start()
                        .text_color(theme.library_tracks_section_table_artist)
                        .text_sm()
                        .child(artists)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .child(
                    div()
                        .w_1_4()
                        .max_w_1_4()
                        .h_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_start()
                        .text_color(theme.library_tracks_section_table_album)
                        .text_sm()
                        .child(album)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis(),
                )
                .child(
                    div()
                        .w_20()
                        .max_w_20()
                        .h_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_end()
                        .font_family("JetBrains Mono")
                        .text_sm()
                        .text_color(theme.library_tracks_section_table_duration)
                        .child(format!(
                            "{:02}:{:02}",
                            track.duration.as_secs() / 60,
                            track.duration.as_secs() % 60
                        )),
                )
                .child(
                    div()
                        .id(format!("favorite_toggle_{:?}", track.id.0))
                        .w_12()
                        .h_full()
                        .px_3()
                        .flex()
                        .items_center()
                        .justify_end()
                        .cursor_pointer()
                        .text_color(if is_favorite {
                            theme.library_favorites_section_title
                        } else {
                            theme.library_tracks_section_table_serial_number_text
                        })
                        .on_click({
                            let controller = controller.clone();
                            move |_, _, cx| {
                                controller.toggle_favorite(id, cx);
                                cx.stop_propagation();
                            }
                        })
                        .child(icon(Icons::Heart).size_4()),
                ),
        )
    }
}

impl Render for FavoritesSection {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let controller = cx.global::<Controller>().clone();

        let state = controller.state.read(cx);
        let query = search_value(&self.search, cx);
        let mut matcher = SearchMatcher::new(&query);
        let favorite_ids = if query.trim().is_empty() {
            state
                .favorites
                .iter()
                .filter(|id| state.library.tracks.contains_key(id))
                .copied()
                .collect()
        } else {
            let candidates = state
                .favorites
                .iter()
                .filter(|id| state.library.tracks.contains_key(id))
                .map(|id| {
                    let track = &state.library.tracks[id];
                    let artists = track
                        .artists(&state.library)
                        .map(|artist| artist.name.to_string())
                        .collect::<Vec<_>>();
                    let album = track
                        .album(&state.library)
                        .map_or_else(|| "Unknown".to_string(), |album| album.name.to_string());
                    let fields = std::iter::once(track.title.to_string())
                        .chain(artists)
                        .chain(std::iter::once(album))
                        .collect();
                    (*id, fields)
                })
                .collect::<Vec<_>>();
            rank_by_fields(&mut matcher, candidates)
        };
        let len = favorite_ids.len();
        let _ = state;

        let scroll_handle = self.scroll_handle.clone();

        div()
            .on_key_down({
                let search = self.search.clone();
                move |event, window, cx| {
                    focus_search_on_shortcut(event, &search, window, cx);
                }
            })
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .py_4()
                    .px_12()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(rems(2.0))
                            .font_weight(FontWeight::BOLD)
                            .tracking_tight()
                            .text_color(theme.library_favorites_section_title)
                            .child("Favorites")
                            .child(
                                div()
                                    .h(px(2.0))
                                    .w_16()
                                    .mt_1()
                                    .bg(theme.library_favorites_section_title),
                            ),
                    )
                    .child(search_box(
                        &self.search,
                        "favorites_search",
                        "Search favorites",
                        TextBoxColors {
                            surface: theme.library_favorites_search_surface,
                            border: theme.library_favorites_search_border,
                            focused_border: theme.library_favorites_search_focused_border,
                            text: theme.library_favorites_search_text,
                            placeholder: theme.library_favorites_search_placeholder,
                            caret: theme.library_favorites_search_caret,
                            selection: theme.library_favorites_search_selection,
                        },
                    )),
            )
            .child(
                div()
                    .px_12()
                    .pb_2()
                    .text_sm()
                    .text_color(theme.library_tracks_section_table_header_text)
                    .child(format!("{len} tracks")),
            )
            .when(len > 0, |this| {
                this.child(
                    div()
                        .h_16()
                        .w_full()
                        .flex()
                        .items_center()
                        .text_xs()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(theme.library_tracks_section_table_header_text)
                        .border_b_1()
                        .border_color(theme.library_tracks_section_table_header_border)
                        .px_12()
                        .child(
                            div()
                                .w_10()
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child("#"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .px_3()
                                .flex()
                                .items_center()
                                .justify_start()
                                .ml(rems(3.75))
                                .child("TITLE"),
                        )
                        .child(
                            div()
                                .w_1_3()
                                .max_w_1_3()
                                .h_full()
                                .px_3()
                                .flex()
                                .items_center()
                                .justify_start()
                                .child("ARTIST"),
                        )
                        .child(
                            div()
                                .w_1_4()
                                .max_w_1_4()
                                .h_full()
                                .px_3()
                                .flex()
                                .items_center()
                                .justify_start()
                                .child("ALBUM"),
                        )
                        .child(
                            div()
                                .w_20()
                                .max_w_20()
                                .h_full()
                                .px_3()
                                .flex()
                                .items_center()
                                .justify_end()
                                .child("DURATION"),
                        )
                        .child(div().w_12().h_full()),
                )
            })
            .child(if len > 0 {
                div().flex_1().relative().px_12().pb_2().child(
                    div().id("favorites_list_container").size_full().child(
                        uniform_list_with_scroll_past(
                            "favorites",
                            len,
                            px(128.0),
                            px(64.0),
                            move |range, _, cx| {
                                let start = range.start.saturating_sub(THUMBNAIL_MARGIN);
                                let end = (range.end + THUMBNAIL_MARGIN).min(len);

                                let thumb_tracks: Vec<TrackId> =
                                    (start..end).map(|i| favorite_ids[i]).collect();

                                controller.request_track_thumbnails(&thumb_tracks, cx);

                                range
                                    .map(|i| Self::render_track(i + 1, favorite_ids[i], cx))
                                    .collect()
                            },
                        )
                        .w_full()
                        .h_full()
                        .flex()
                        .flex_col()
                        .track_scroll(&scroll_handle),
                    ),
                )
            } else {
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_base()
                    .text_color(theme.library_tracks_section_table_header_text)
                    .child(if query.trim().is_empty() {
                        "No favorites yet — hit the heart on the player to add some"
                    } else {
                        "No matching favorites"
                    })
            })
            .when(len > 0, |this| {
                this.child(floating_scrollbar(
                    "favorites_section_scrollbar",
                    scroll_handle,
                    RightPad::Pad,
                ))
            })
    }
}
