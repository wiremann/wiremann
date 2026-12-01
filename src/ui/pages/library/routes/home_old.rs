use crate::ui::components::bounds_observer::observe_bounds;
use gpui::{
    App, Context, Div, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, Render, ScrollHandle, StatefulInteractiveElement, Styled, StyledImage,
    Window, div, gradient_color_stop, img, linear_gradient, prelude::FluentBuilder, px, rems,
};
use std::collections::HashMap;

use crate::{
    controller::{
        Controller, ListenStats,
        state::{AlbumId, ArtistId, PlaylistId, TrackId},
    },
    ui::{
        components::{
            Page,
            image_cache::{ImageCache, image_with_loader},
            scrollbar::{RightPad, floating_scrollbar},
        },
        pages::library::LibraryRoutes,
        theme::Theme,
    },
};

const ROW_COUNT: usize = 12;
const HOME_GRID_GAP: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridGeometry {
    pub columns: usize,
    pub cell_width: Pixels,
}

fn calculate_grid_geometry(
    available_width: Pixels,
    min_card_width: Pixels,
    gap: Pixels,
) -> GridGeometry {
    let available_width_px: f32 = available_width.into();
    let min_card_width_px: f32 = min_card_width.into();
    let gap_px: f32 = gap.into();

    let mut columns =
        ((available_width_px + gap_px) / (min_card_width_px + gap_px)).floor() as usize;
    if columns == 0 {
        columns = 1;
    }

    let total_gap_px = (columns as f32 - 1.0) * gap_px;
    let cell_width_px = ((available_width_px - total_gap_px) / columns as f32).max(0.0);

    GridGeometry {
        columns,
        cell_width: px(cell_width_px),
    }
}

pub struct HomeSection {
    pub scroll_handle: ScrollHandle,
    pub grid_cell_widths: HashMap<String, GridGeometry>,
}

impl HomeSection {
    fn section_header(title: &str, route: Option<LibraryRoutes>, cx: &mut App) -> Div {
        let theme = *cx.global::<Theme>();

        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::MEDIUM)
                    .tracking_tight()
                    .text_color(theme.library_home_section_title)
                    .child(title.to_string()),
            )
            .when_some(route, |this, route| {
                this.child(
                    div()
                        .id(format!(
                            "home_see_all_{}",
                            title.to_lowercase().replace(' ', "_")
                        ))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .text_sm()
                        .text_color(theme.library_home_section_see_all_text)
                        .hover(|this| {
                            this.text_color(theme.library_home_section_see_all_text_hover)
                        })
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            *cx.global_mut::<LibraryRoutes>() = route;
                        })
                        .child("See all"),
                )
            })
    }

    fn render_album_card(id: AlbumId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let state = controller.state.read(cx).clone();

        let album = match state.library.albums.get(&id) {
            Some(a) => a.clone(),
            None => return div(),
        };

        let image_id = album.image_id.or_else(|| {
            album.tracks.first().and_then(|track_id| {
                state.library.tracks.get(track_id).and_then(|t| t.image_id)
            })
        });
        let cache = cx.global_mut::<ImageCache>();
        let thumbnail = image_id.and_then(|id| cache.get_large(&id));
        let loading = image_id.is_some_and(|id| {
            cache.is_loading(id, crate::cacher::ImageKind::ThumbnailLarge)
        }) || album.tracks.first().is_some_and(|id| {
            cache.is_track_loading(*id, crate::cacher::ImageKind::ThumbnailLarge)
        });

        div().min_w(px(180.0)).flex_1().max_w(px(220.0)).child(
            div()
                .id(format!("home_album_{}", album.id.0))
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(theme.library_home_section_card_border)
                .bg(theme.library_home_section_card_bg)
                .hover(|this| this.bg(theme.library_home_section_card_bg_hover))
                .cursor_pointer()
                .on_click({
                    let id = album.id;

                    move |_, _, cx| {
                        *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Album(id);
                    }
                })
                .child(image_with_loader(match thumbnail {
                        Some(image) => img(ImageSource::Render(image.clone()))
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                        None => img("icons/placeholder.svg")
                            .bg(theme.image_placeholder_bg)
                            .text_color(theme.image_placeholder_icon)
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                    }, loading, format!("old-home-album-loader-{}", album.id.0), &theme)
                    .w_full()
                    .aspect_square())
                .child(
                    div()
                        .pt_1()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.library_home_section_card_title)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(album.name.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.library_home_section_card_meta)
                        .child(format!("{} Tracks", album.tracks.len())),
                ),
        )
    }

    fn render_artist_card(id: ArtistId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let state = controller.state.read(cx).clone();

        let artist = match state.library.artists.get(&id) {
            Some(a) => a.clone(),
            None => return div(),
        };

        let image_id = artist.image_id.or_else(|| {
            artist.tracks.first().and_then(|track_id| {
                state.library.tracks.get(track_id).and_then(|t| t.image_id)
            })
        });
        let cache = cx.global_mut::<ImageCache>();
        let thumbnail = image_id.and_then(|id| cache.get_large(&id));
        let loading = image_id.is_some_and(|id| {
            cache.is_loading(id, crate::cacher::ImageKind::ThumbnailLarge)
        }) || artist.tracks.first().is_some_and(|id| {
            cache.is_track_loading(*id, crate::cacher::ImageKind::ThumbnailLarge)
        });

        div().min_w(px(180.0)).flex_1().max_w(px(220.0)).child(
            div()
                .id(format!("home_artist_{}", artist.id.0))
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(theme.library_home_section_card_border)
                .bg(theme.library_home_section_card_bg)
                .hover(|this| this.bg(theme.library_home_section_card_bg_hover))
                .cursor_pointer()
                .on_click({
                    let id = artist.id;

                    move |_, _, cx| {
                        *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Artist(id);
                    }
                })
                .child(image_with_loader(match thumbnail {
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
                    }, loading, format!("old-home-artist-loader-{}", artist.id.0), &theme)
                    .w_full()
                    .aspect_square())
                .child(
                    div()
                        .pt_1()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.library_home_section_card_title)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(artist.name.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.library_home_section_card_meta)
                        .child(format!("{} Tracks", artist.tracks.len())),
                ),
        )
    }

    fn render_playlist_card(id: PlaylistId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let state = controller.state.read(cx).clone();

        let playlist = match state.library.playlists.get(&id) {
            Some(p) => p.clone(),
            None => return div(),
        };

        let fallback_id = playlist.tracks.first().and_then(|track_id| {
            state.library.tracks.get(track_id).and_then(|t| t.image_id)
        });
        let cache = cx.global_mut::<ImageCache>();
        let thumbnail = playlist
            .image_id
            .and_then(|id| cache.get_playlist(&id))
            .or_else(|| fallback_id.and_then(|id| cache.get(&id)));
        let loading = cache.is_playlist_loading(playlist.id)
            || playlist
                .image_id
                .is_some_and(|id| cache.is_loading(id, crate::cacher::ImageKind::Playlist))
            || fallback_id.is_some_and(|id| {
                cache.is_loading(id, crate::cacher::ImageKind::ThumbnailSmall)
            });

        div().min_w(px(180.0)).flex_1().max_w(px(220.0)).child(
            div()
                .id(format!("home_playlist_{}", playlist.id.0))
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(theme.library_home_section_card_border)
                .bg(theme.library_home_section_card_bg)
                .hover(|this| this.bg(theme.library_home_section_card_bg_hover))
                .cursor_pointer()
                .on_click({
                    let id = playlist.id;

                    move |_, _, cx| {
                        *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Playlist(id);
                    }
                })
                .child(image_with_loader(match thumbnail {
                        Some(image) => img(ImageSource::Render(image.clone()))
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                        None => img("icons/placeholder.svg")
                            .bg(theme.image_placeholder_bg)
                            .text_color(theme.image_placeholder_icon)
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                    }, loading, format!("old-home-playlist-loader-{}", playlist.id.0), &theme)
                    .w_full()
                    .aspect_square())
                .child(
                    div()
                        .pt_1()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.library_home_section_card_title)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(playlist.name.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.library_home_section_card_meta)
                        .child(format!("{} Tracks", playlist.tracks.len())),
                ),
        )
    }

    fn render_track_card(prefix: &str, id: TrackId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let state = controller.state.read(cx).clone();

        let track = match state.library.tracks.get(&id) {
            Some(t) => t.clone(),
            None => return div(),
        };

        let artist = track
            .artists(&state.library)
            .map(|artist| artist.name.to_string())
            .collect::<Vec<_>>()
            .join(", ");

        let thumbnail = track
            .image_id
            .and_then(|id| cx.global_mut::<ImageCache>().get(&id));
        let loading = track.image_id.is_some_and(|id| {
            cx.global::<ImageCache>()
                .is_loading(id, crate::cacher::ImageKind::ThumbnailSmall)
        }) || cx
            .global::<ImageCache>()
            .is_track_loading(track.id, crate::cacher::ImageKind::ThumbnailSmall);

        div().min_w(px(160.0)).flex_1().max_w(px(220.0)).child(
            div()
                .id(format!("home_{prefix}_{:?}", track.id.0))
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_xl()
                .border_1()
                .border_color(theme.library_home_section_card_border)
                .bg(theme.library_home_section_card_bg)
                .hover(|this| this.bg(theme.library_home_section_card_bg_hover))
                .cursor_pointer()
                .on_click({
                    let controller = controller.clone();
                    let id = track.id;

                    move |_, _, cx| {
                        controller.load_track(id, cx);
                        *cx.global_mut::<Page>() = Page::Player;
                    }
                })
                .child(image_with_loader(match thumbnail {
                        Some(image) => img(ImageSource::Render(image.clone()))
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                        None => img("icons/placeholder.svg")
                            .bg(theme.image_placeholder_bg)
                            .text_color(theme.image_placeholder_icon)
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                    }, loading, format!("old-home-track-loader-{:?}", track.id.0), &theme)
                    .w_full()
                    .aspect_square())
                .child(
                    div()
                        .pt_1()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.library_home_section_card_title)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(track.title.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.library_home_section_card_meta)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(artist),
                ),
        )
    }

    fn responsive_grid(
        &mut self,
        cx: &mut Context<Self>,
        section_id: &str,
        children: Vec<Div>,
        min_card_width: Pixels,
    ) -> impl IntoElement {
        let gap = px(HOME_GRID_GAP);
        let container = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_stretch()
            .justify_start()
            .gap_4()
            .py_1();

        let measured = self.grid_cell_widths.get(section_id).copied();

        // Before we've measured the container width, fall back to the
        // previous flex-wrap behavior so the UI shows something reasonable.
        match measured {
            None => {
                let children_elems = children
                    .into_iter()
                    .map(|child| child.min_w(min_card_width).flex_shrink_0())
                    .collect::<Vec<_>>();

                let grid = container.children(children_elems);

                let entity = cx.entity();
                let section_key = section_id.to_string();
                let obs_id = format!("home_grid_{}", section_key.clone());

                observe_bounds(obs_id, grid, move |bounds, _, cx| {
                    let width = bounds.size.width;
                    if width <= px(0.0) {
                        return;
                    }

                    let geometry = calculate_grid_geometry(width, min_card_width, gap);

                    entity.update(cx, |this, cx| {
                        let prev = this.grid_cell_widths.get(&section_key).copied();
                        if prev != Some(geometry) {
                            this.grid_cell_widths.insert(section_key.clone(), geometry);
                            cx.notify();
                        }
                    });
                })
            }
            Some(geometry) => {
                // Build explicit rows determined by the geometry.columns value.
                let cols = geometry.columns;
                let cell_w = geometry.cell_width;

                let mut rows: Vec<Div> = Vec::new();
                let mut iter = children.into_iter();

                loop {
                    let mut row_children: Vec<gpui::AnyElement> = Vec::new();
                    for _ in 0..cols {
                        if let Some(child) = iter.next() {
                            row_children.push(child.w(cell_w).flex_shrink_0().into_any_element());
                        } else {
                            break;
                        }
                    }

                    if row_children.is_empty() {
                        break;
                    }

                    let row = div().w_full().flex().gap_4().children(row_children);
                    rows.push(row);
                }

                let grid = div().w_full().min_w_0().flex_col().gap_4().children(rows);

                let entity = cx.entity();
                let section_key = section_id.to_string();
                let obs_id = format!("home_grid_{}", section_key.clone());

                observe_bounds(obs_id, grid, move |bounds, _, cx| {
                    let width = bounds.size.width;
                    if width <= px(0.0) {
                        return;
                    }

                    let geometry = calculate_grid_geometry(width, min_card_width, gap);

                    entity.update(cx, |this, cx| {
                        let prev = this.grid_cell_widths.get(&section_key).copied();
                        if prev != Some(geometry) {
                            this.grid_cell_widths.insert(section_key.clone(), geometry);
                            cx.notify();
                        }
                    });
                })
            }
        }
    }

    fn summary_pill(label: &str, lines: Vec<String>, theme: Theme) -> Div {
        div()
            .w_48()
            .px_4()
            .py_2()
            .rounded_lg()
            .bg(theme.library_stats_pill_bg)
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .tracking_widest()
                    .text_color(theme.library_stats_banner_muted)
                    .child(label.to_string()),
            )
            .children(lines.into_iter().map(|line| {
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.library_stats_banner_text)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(line)
            }))
    }

    fn stats_summary_banner(
        stats: &ListenStats,
        top_track: Option<(String, String)>,
        top_artist: Option<String>,
        theme: Theme,
    ) -> Div {
        div()
            .w_full()
            .relative()
            .overflow_hidden()
            .rounded_2xl()
            .border_1()
            .border_color(theme.library_stats_banner_border)
            .bg(linear_gradient(
                100.0,
                gradient_color_stop(theme.library_stats_banner_gradient_start, 0.0),
                gradient_color_stop(theme.library_stats_banner_gradient_end, 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .top(px(-80.0))
                    .right(px(120.0))
                    .size(px(240.0))
                    .rounded_full()
                    .bg(theme.library_stats_banner_accent),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .px_6()
                    .py_5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .tracking_widest()
                                    .text_color(theme.library_stats_banner_muted)
                                    .child("YOUR LISTENING"),
                            )
                            .child(
                                div()
                                    .text_size(rems(2.0))
                                    .font_weight(FontWeight::BOLD)
                                    .tracking_tight()
                                    .text_color(theme.library_stats_banner_text)
                                    .child(Self::fmt_time(stats.total_play_time)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.library_stats_banner_muted)
                                    .child(format!(
                                        "across {} tracks · {} plays",
                                        stats.total_tracks_listened, stats.total_plays
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .when_some(top_artist, |this, name| {
                                this.child(Self::summary_pill("TOP ARTIST", vec![name], theme))
                            })
                            .when_some(top_track, |this, (title, artist)| {
                                this.child(Self::summary_pill(
                                    "TOP TRACK",
                                    vec![title, artist],
                                    theme,
                                ))
                            })
                            .child(
                                div()
                                    .id("home_see_your_stats")
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme.library_stats_banner_button_bg)
                                    .text_color(theme.library_stats_banner_button_text)
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .hover(|this| this.opacity(0.85))
                                    .on_click(|_, _, cx| {
                                        *cx.global_mut::<LibraryRoutes>() = LibraryRoutes::Stats;
                                    })
                                    .child("See your stats"),
                            ),
                    ),
            )
    }

    fn fmt_time(duration: std::time::Duration) -> String {
        let total = duration.as_secs();
        let hours = total / 3600;
        let minutes = (total % 3600) / 60;
        let seconds = total % 60;

        if hours > 0 {
            format!("{hours}h {minutes:02}m")
        } else if minutes > 0 {
            format!("{minutes}m {seconds:02}s")
        } else {
            format!("{seconds}s")
        }
    }
}

impl Render for HomeSection {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let controller = cx.global::<Controller>().clone();

        let state = controller.state.read(cx).clone();

        let track_count = state.library.tracks.len();
        let album_count = state.library.albums.len();
        let artist_count = state.library.artists.len();
        let playlist_count = state.library.playlists.len();

        let top_track_ids = controller.top_tracks(cx, ROW_COUNT);
        let recent_track_ids = controller.recently_played(cx, ROW_COUNT);
        let top_artist_ids = controller.top_artists(cx, ROW_COUNT);

        let mut albums = state
            .library
            .albums
            .iter()
            .map(|(id, a)| (*id, a.name.to_string()))
            .collect::<Vec<_>>();
        albums.sort_by_key(|(_, name)| name.to_lowercase());
        let album_ids = albums
            .into_iter()
            .take(ROW_COUNT)
            .map(|(id, _)| id)
            .collect::<Vec<_>>();

        let mut artists = state
            .library
            .artists
            .iter()
            .map(|(id, a)| (*id, a.name.to_string()))
            .collect::<Vec<_>>();
        artists.sort_by_key(|(_, name)| name.to_lowercase());
        let artist_ids = artists
            .into_iter()
            .take(ROW_COUNT)
            .map(|(id, _)| id)
            .collect::<Vec<_>>();

        let mut playlists = state
            .library
            .playlists
            .iter()
            .map(|(id, p)| (*id, p.name.to_string()))
            .collect::<Vec<_>>();
        playlists.sort_by_key(|(_, name)| name.to_lowercase());
        let playlist_ids = playlists
            .into_iter()
            .take(ROW_COUNT)
            .map(|(id, _)| id)
            .collect::<Vec<_>>();

        controller.request_track_thumbnails(&top_track_ids, cx);
        controller.request_track_thumbnails(&recent_track_ids, cx);
        controller.request_artist_thumbnails(&top_artist_ids, cx);
        controller.request_album_thumbnails(&album_ids, cx);
        controller.request_artist_thumbnails(&artist_ids, cx);
        controller.request_playlist_thumbnails(&playlist_ids, cx);

        let stats = controller.listen_stats(cx);
        let has_stats = stats.total_plays > 0;

        let (home_top_track, home_top_artist) = if has_stats {
            let state = controller.state.read(cx);

            let top_track = stats.top_tracks.first().and_then(|(id, _)| {
                let track = state.library.tracks.get(id)?;

                let artist = track
                    .artists(&state.library)
                    .map(|artist| artist.name.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");

                Some((track.title.to_string(), artist))
            });

            let top_artist = stats.top_artists.first().and_then(|(id, _)| {
                let artist = state.library.artists.get(id)?;

                Some(artist.name.to_string())
            });

            (top_track, top_artist)
        } else {
            (None, None)
        };

        let mut rows: Vec<Div> = Vec::new();

        if track_count == 0 {
            rows.push(
                div()
                    .w_full()
                    .py_24()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .text_base()
                    .text_color(theme.library_albums_section_empty_text)
                    .child(div().text_size(rems(1.4)).child("Your library is empty"))
                    .child(
                        div()
                            .mt_2()
                            .text_sm()
                            .child("Add some tracks to get started."),
                    ),
            );
        } else {
            if has_stats {
                rows.push(Self::stats_summary_banner(
                    &stats,
                    home_top_track,
                    home_top_artist,
                    theme,
                ));
            }

            if !top_track_ids.is_empty() {
                let top_children = top_track_ids
                    .into_iter()
                    .map(|id| Self::render_track_card("top", id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Top Tracks",
                            Some(LibraryRoutes::Tracks),
                            cx,
                        ))
                        .child(self.responsive_grid(cx, "top_tracks", top_children, px(120.0))),
                );
            }

            if !recent_track_ids.is_empty() {
                let recent_children = recent_track_ids
                    .into_iter()
                    .map(|id| Self::render_track_card("recent", id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Recently Played",
                            Some(LibraryRoutes::Tracks),
                            cx,
                        ))
                        .child(self.responsive_grid(
                            cx,
                            "recent_tracks",
                            recent_children,
                            px(120.0),
                        )),
                );
            }

            if !top_artist_ids.is_empty() {
                let top_artist_children = top_artist_ids
                    .into_iter()
                    .map(|id| Self::render_artist_card(id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Top Artists",
                            Some(LibraryRoutes::Artists),
                            cx,
                        ))
                        .child(self.responsive_grid(
                            cx,
                            "top_artists",
                            top_artist_children,
                            px(140.0),
                        )),
                );
            }

            if !album_ids.is_empty() {
                let album_children = album_ids
                    .into_iter()
                    .map(|id| Self::render_album_card(id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Albums",
                            Some(LibraryRoutes::Albums),
                            cx,
                        ))
                        .child(self.responsive_grid(cx, "albums", album_children, px(140.0))),
                );
            }

            if !artist_ids.is_empty() {
                let artist_children = artist_ids
                    .into_iter()
                    .map(|id| Self::render_artist_card(id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Artists",
                            Some(LibraryRoutes::Artists),
                            cx,
                        ))
                        .child(self.responsive_grid(cx, "artists", artist_children, px(140.0))),
                );
            }

            if !playlist_ids.is_empty() {
                let playlist_children = playlist_ids
                    .into_iter()
                    .map(|id| Self::render_playlist_card(id, cx))
                    .collect::<Vec<_>>();

                rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(Self::section_header(
                            "Playlists",
                            Some(LibraryRoutes::Playlists),
                            cx,
                        ))
                        .child(self.responsive_grid(cx, "playlists", playlist_children, px(140.0))),
                );
            }
        }

        let scroll_handle = self.scroll_handle.clone();

        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .py_4()
                    .px_8()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .text_size(rems(2.0))
                            .font_weight(FontWeight::BOLD)
                            .tracking_tight()
                            .text_color(theme.library_home_section_title)
                            .child("Home")
                            .child(
                                div()
                                    .h(px(2.0))
                                    .w_16()
                                    .mt_1()
                                    .bg(theme.library_home_section_title),
                            ),
                    )
                    .child(
                        div()
                            .mt_1()
                            .text_sm()
                            .text_color(theme.library_home_section_meta)
                            .child(format!(
                                "{track_count} tracks · {album_count} albums · {artist_count} artists · {playlist_count} playlists"
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .relative()
                    .child(
                        div()
                            .id("home_scroll")
                            .w_full()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&scroll_handle)
                            .px_8()
                            .pb_8()
                            .pt_4()
                            .flex()
                            .flex_col()
                            .gap_y_8()
                            .children(rows),
                    ),
            )
            .child(floating_scrollbar(
                "home_scrollbar",
                scroll_handle,
                RightPad::Pad,
            ))
    }
}
