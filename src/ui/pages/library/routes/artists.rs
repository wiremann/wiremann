use gpui::{
    App, Context, Div, Entity, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, StyledImage, Window,
    div, img, prelude::FluentBuilder, px, rems,
};
use std::sync::Arc;

use crate::{
    controller::{Controller, state::ArtistId},
    ui::{
        components::{
            image_cache::{ImageCache, image_with_loader},
            scrollbar::{RightPad, floating_scrollbar},
            text_box::{TextBoxColors, TextBoxState},
            virtual_grid::{VirtualGridScrollController, vgrid},
        },
        pages::library::LibraryRoutes,
        pages::library::routes::search::{SearchMatcher, rank_by_score, search_box, search_value},
        pages::library::sort::{
            SortCacheKey, SortControlsState, SortField, SortFingerprint, SortMenu, sort_controls,
        },
        theme::Theme,
    },
};

pub struct ArtistsSection {
    pub scroll_handle: ScrollHandle,
    pub search: Entity<TextBoxState>,
    pub grid_controller: VirtualGridScrollController,
    pub sort: Entity<SortControlsState>,
    pub sort_menu: Entity<SortMenu>,
    pub(in crate::ui::pages::library) sorted_ids: Arc<Vec<ArtistId>>,
    pub(in crate::ui::pages::library) sort_cache_key: Option<SortCacheKey>,
}

impl ArtistsSection {
    pub const SORT_FIELDS: &'static [SortField] = &[
        SortField::Name,
        SortField::AlbumCount,
        SortField::TrackCount,
    ];

    fn render_artist(id: ArtistId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let state = controller.state.read(cx).clone();

        let artist = match state.library.artists.get(&id) {
            Some(a) => a.clone(),
            None => return div(),
        };

        let image_id = artist.image_id.or_else(|| {
            artist
                .tracks
                .first()
                .and_then(|track_id| state.library.tracks.get(track_id).and_then(|t| t.image_id))
        });
        let cache = cx.global_mut::<ImageCache>();
        let thumbnail = image_id.and_then(|id| cache.get_large(&id));
        let loading = image_id
            .is_some_and(|id| cache.is_loading(id, crate::cacher::ImageKind::ThumbnailLarge))
            || artist.tracks.first().is_some_and(|id| {
                cache.is_track_loading(*id, crate::cacher::ImageKind::ThumbnailLarge)
            });

        div().p_4().size_full().child(
            div()
                .id(format!("artist_{}", artist.id.0))
                .size_full()
                .bg(theme.library_artists_section_bg)
                .rounded_xl()
                .hover(|this| this.bg(theme.library_artists_section_bg_hover))
                .cursor_pointer()
                .on_click({
                    let id = artist.id;

                    move |_, _, cx| {
                        *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Artist(id);
                    }
                })
                .flex()
                .flex_col()
                .child(
                    image_with_loader(
                        match thumbnail {
                            Some(image) => img(ImageSource::Render(image.clone()))
                                .size_full()
                                .object_fit(ObjectFit::Contain)
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border),

                            None => img("icons/placeholder.svg")
                                .bg(theme.image_placeholder_bg)
                                .text_color(theme.image_placeholder_icon)
                                .size_full()
                                .object_fit(ObjectFit::Contain)
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border),
                        },
                        loading,
                        format!("artist-loader-{}", artist.id.0),
                        &theme,
                    )
                    .w_full()
                    .aspect_square(),
                )
                .child(
                    div()
                        .h(px(56.0))
                        .w_full()
                        .flex()
                        .items_start()
                        .justify_center()
                        .flex_col()
                        .mt_1()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.library_artists_section_title_text)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(artist.name.to_string()),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.library_artists_section_meta_text)
                                .child(format!("{} Tracks", artist.tracks.len())),
                        ),
                ),
        )
    }
}

impl Render for ArtistsSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let controller = cx.global::<Controller>().clone();
        let sort = *self.sort.read(cx);
        let state = controller.state.read(cx);
        let library = &state.library;
        let mut fingerprint = SortFingerprint::default();
        for (id, artist) in &library.artists {
            fingerprint.add(id);
            match sort.field {
                SortField::AlbumCount => fingerprint.add(&artist.albums.len()),
                SortField::TrackCount => fingerprint.add(&artist.tracks.len()),
                _ => fingerprint.add(artist.name.as_ref()),
            }
        }
        let cache_key = SortCacheKey {
            field: sort.field,
            descending: sort.descending,
            fingerprint: fingerprint.finish(),
        };
        if self.sort_cache_key != Some(cache_key) {
            let mut ids = library.artists.keys().copied().collect::<Vec<_>>();
            match sort.field {
                SortField::AlbumCount => {
                    ids.sort_by_cached_key(|id| (library.artists[id].albums.len(), id.0));
                }
                SortField::TrackCount => {
                    ids.sort_by_cached_key(|id| (library.artists[id].tracks.len(), id.0));
                }
                _ => ids.sort_by_cached_key(|id| (library.artists[id].name.to_lowercase(), id.0)),
            }
            if sort.descending {
                ids.reverse();
            }
            self.sorted_ids = Arc::new(ids);
            self.sort_cache_key = Some(cache_key);
        }
        let query = search_value(&self.search, cx);
        let mut matcher = SearchMatcher::new(&query);
        let artist_ids = if query.trim().is_empty() {
            self.sorted_ids.as_ref().clone()
        } else {
            let candidates = self
                .sorted_ids
                .iter()
                .copied()
                .map(|id| (id, library.artists[&id].name.as_ref()))
                .collect::<Vec<_>>();
            let haystacks = candidates.iter().map(|(_, name)| *name).collect::<Vec<_>>();
            let scores = matcher.scores(&haystacks);
            let artist_matches = candidates
                .into_iter()
                .zip(scores)
                .filter_map(|((id, _), score)| score.map(|score| (id, score)))
                .collect();
            rank_by_score(artist_matches)
        };
        let len = artist_ids.len();
        div()
            .w_full()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .child(
                div()
                    .py_4()
                    .px_8()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(rems(2.0))
                            .font_weight(FontWeight::BOLD)
                            .tracking_tight()
                            .text_color(theme.library_artists_section_title)
                            .child("Artists")
                            .child(
                                div()
                                    .h(px(2.0))
                                    .w_16()
                                    .mt_1()
                                    .bg(theme.library_artists_section_title),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(search_box(
                                &self.search,
                                "artists_search",
                                "Search artists",
                                TextBoxColors {
                                    surface: theme.library_artists_search_surface,
                                    border: theme.library_artists_search_border,
                                    focused_border: theme.library_artists_search_focused_border,
                                    text: theme.library_artists_search_text,
                                    placeholder: theme.library_artists_search_placeholder,
                                    caret: theme.library_artists_search_caret,
                                    selection: theme.library_artists_search_selection,
                                },
                            ))
                            .child(sort_controls(
                                "artists_sort",
                                &self.sort,
                                &self.sort_menu,
                                cx,
                            )),
                    ),
            )
            .child(div().flex_1().relative().px_8().pb_4().child(if len == 0 {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .text_base()
                    .text_color(theme.library_artists_section_empty_text)
                    .child(
                        div()
                            .text_size(rems(1.4))
                            .child(if query.trim().is_empty() {
                                "No artists yet"
                            } else {
                                "No matching artists"
                            }),
                    )
                    .child(div().mt_2().text_sm().child(if query.trim().is_empty() {
                        "Add some tracks to create artists."
                    } else {
                        "Try a different search."
                    }))
            } else {
                div().size_full().child(
                    vgrid(
                        cx.entity(),
                        "artists_grid",
                        len,
                        px(280.0),
                        px(56.0),
                        px(2.0),
                        self.scroll_handle.clone(),
                        &self.grid_controller,
                        move |_, range, _, _, cx| {
                            controller.request_artist_thumbnails(&artist_ids[range.clone()], cx);

                            range
                                .map(|i| Self::render_artist(artist_ids[i], cx))
                                .collect::<Vec<_>>()
                        },
                    )
                    .scroll_past(px(128.0)),
                )
            }))
            .when(len > 0, |this| {
                this.child(floating_scrollbar(
                    "artists_scrollbar",
                    self.scroll_handle.clone(),
                    RightPad::Pad,
                ))
            })
            .child(self.sort_menu.clone())
    }
}
