use crate::{
    controller::{
        Controller,
        state::{PlaylistId, TrackId},
    },
    ui::{
        components::{
            Page,
            bounds_observer::observe_bounds,
            icons::{Icons, icon},
            image_cache::{ImageCache, image_with_loader},
            scrollbar::{RightPad, floating_scrollbar},
            uniform_list::uniform_list_with_scroll_past,
        },
        pages::library::LibraryRoutes,
        theme::Theme,
    },
};
use gpui::Entity;
use gpui::prelude::FluentBuilder;
use gpui::{
    App, Bounds, Context, Div, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, StyledImage,
    UniformListScrollHandle, Window, div, img, px, rems, rgba,
};

const THUMBNAIL_MARGIN: usize = 16;

pub struct PlaylistViewSection {
    pub playlist_id: Entity<Option<PlaylistId>>,
    pub menu_open: Entity<bool>,
    pub menu_button_bounds: Option<Bounds<Pixels>>,
    pub root_bounds: Option<Bounds<Pixels>>,
    pub scroll_handle: UniformListScrollHandle,
}

impl PlaylistViewSection {
    fn render_track(index: usize, id: TrackId, cx: &mut App) -> Div {
        let controller = cx.global::<Controller>().clone();
        let theme = *cx.global::<Theme>();

        let (track, _, artists, album, _image_id) = {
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

            (
                track.clone(),
                Some(id) == state.playback.current,
                artists,
                album,
                track.image_id,
            )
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

        div().h_16().py_1().child(
            div()
                .id(format!("track_{:?}", track.id.0))
                .size_full()
                .flex()
                .items_center()
                .rounded_md()
                .cursor_pointer()
                .hover(|this| this.bg(theme.library_playlist_section_bg_hover))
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
                        .text_color(theme.library_playlist_section_table_serial_number_text)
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
                                format!("playlist-track-loader_{:?}", track.id.0),
                                &theme,
                            )
                            .w_11()
                            .h_11()
                            .flex_shrink_0(),
                        )
                        .child(
                            div().flex_1().flex().flex_col().justify_center().child(
                                div()
                                    .text_color(theme.library_playlist_section_table_title)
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
                        .text_color(theme.library_playlist_section_table_artist)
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
                        .text_color(theme.library_playlist_section_table_album)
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
                        .text_color(theme.library_playlist_section_table_duration)
                        .child(format!(
                            "{:02}:{:02}",
                            track.duration.as_secs() / 60,
                            track.duration.as_secs() % 60
                        )),
                ),
        )
    }
}

impl Render for PlaylistViewSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let controller = cx.global::<Controller>().clone();

        let state = controller.state.read(cx).clone();

        let Some(playlist) = self
            .playlist_id
            .read(cx)
            .as_ref()
            .and_then(|id| state.library.playlists.get(id))
        else {
            return div().into_any_element();
        };

        controller.request_playlist_thumbnails(&[playlist.id], cx);

        let cache = cx.global_mut::<ImageCache>();
        let thumbnail = playlist.image_id.and_then(|id| cache.get_playlist(&id));
        let loading = cache.is_playlist_loading(playlist.id)
            || playlist
                .image_id
                .is_some_and(|id| cache.is_loading(id, crate::cacher::ImageKind::Playlist));

        let track_ids = playlist.tracks.clone();
        let len = track_ids.len();
        let _ = state;

        let scroll_handle = self.scroll_handle.clone();

        let playlist_name = playlist.name.to_string();

        let menu_open = *self.menu_open.read(cx);
        let menu_open_handle = self.menu_open.clone();
        let has_folder = playlist.folder_path.is_some();
        let playlist_id = playlist.id;

        let dropdown_position = match (self.menu_button_bounds, self.root_bounds) {
            (Some(button), Some(root)) => {
                let top = button.origin.y + button.size.height - root.origin.y;
                let right = root.origin.x + root.size.width - (button.origin.x + button.size.width);
                Some((top, right))
            }
            _ => None,
        };

        let entity = cx.entity();

        observe_bounds(
            "playlist_section_root",
            div()
                .w_full()
                .h_full()
                .relative()
                .flex()
                .flex_col()
                .font_family("Space Grotesk")
            .when(menu_open, {
                let menu_open_handle = menu_open_handle.clone();
                move |this| {
                    this.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .bg(rgba(0x00000000))
                            .block_mouse_except_scroll()
                            .on_click(move |_, _, cx| {
                                menu_open_handle.update(cx, |open, cx| {
                                    *open = false;
                                    cx.notify();
                                });
                            }),
                    )
                }
            })
            .child(
                div()
                    .px_12()
                    .py_8()
                    .flex()
                    .gap_8()
                    .items_end()
                    .child(image_with_loader(match thumbnail {
                            Some(image) => img(ImageSource::Render(image.clone()))
                                .size_full()
                                .object_fit(ObjectFit::Contain)
                                .rounded_xl()
                                .border_1()
                                .border_color(theme.border),

                            None => img("icons/placeholder.svg")
                                .bg(theme.image_placeholder_bg)
                                .text_color(theme.image_placeholder_icon)
                                .size_full()
                                .object_fit(ObjectFit::Contain)
                                .rounded_xl()
                                .border_1()
                                .border_color(theme.border),
                        }, loading, format!("playlist-view-loader-{}", playlist.id.0), &theme)
                        .size_64()
                        .flex_shrink_0())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_end()
                            .gap_2()
                            .pb_2()
                            .child(
                                div()
                                    .text_size(rems(3.2))
                                    .font_family("Space Grotesk")
                                    .font_weight(FontWeight::BOLD)
                                    .tracking_tight()
                                    .truncate()
                                    .text_ellipsis()
                                    .text_color(theme.library_playlist_section_header_title)
                                    .child(playlist_name),
                            )
                            .when_some(playlist.folder_path.clone(), |this, path| {
                                this.child(
                                    div()
                                        .text_base()
                                        .text_color(theme.library_playlist_section_header_meta)
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .max_w_96()
                                        .child(path.to_string_lossy().to_string()),
                                )
                            })
                            .child(
                                div()
                                    .text_base()
                                    .text_color(theme.library_playlist_section_header_meta)
                                    .child(format!("{len} Tracks")),
                            )
                            .child(
                                div()
                                    .mt_3()
                                    .flex()
                                    .gap_3()
                                    .child(
                                        div()
                                            .id("playlist_play_button")
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap_x_3()
                                            .px_8()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(theme.library_playlist_section_button_bg)
                                            .text_color(theme.library_playlist_section_button_text)
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .child(icon(Icons::Play).size_4())
                                            .child("Play")
                                            .on_click({
                                                let id = playlist.id;
                                                move |_, _, cx| {
                                                    let controller =
                                                        cx.global::<Controller>().clone();
                                                    controller.load_playlist(id, cx);
                                                    *cx.global_mut::<Page>() = Page::Player;
                                                }
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("playlist_shuffle_button")
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap_x_3()
                                            .px_8()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(theme.library_playlist_section_button_secondary_bg)
                                            .text_color(
                                                theme
                                                    .library_playlist_section_button_secondary_text,
                                            )
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .child(icon(Icons::Shuffle).size_4())
                                            .child("Shuffle")
                                            .on_click({
                                                let id = playlist.id;
                                                move |_, _, cx| {
                                                    let controller =
                                                        cx.global::<Controller>().clone();
                                                    controller.load_playlist(id, cx);
                                                    controller.set_shuffle(cx);
                                                    *cx.global_mut::<Page>() = Page::Player;
                                                }
                                            }),
                                    )
                                    .child(
                                        observe_bounds(
                                            "playlist_more_button_bounds",
                                            div()
                                                .id("playlist_more_button")
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .px_4()
                                                .py_2()
                                                .rounded_lg()
                                                .bg(theme.library_playlist_section_button_secondary_bg)
                                                .text_color(
                                                    theme
                                                        .library_playlist_section_button_secondary_text,
                                                )
                                                .cursor_pointer()
                                                .hover(|this| {
                                                    this.bg(
                                                        theme.library_playlist_section_button_secondary_bg_hover,
                                                    )
                                                })
                                                .child(icon(Icons::Ellipsis).size_4())
                                                .on_click({
                                                    let menu_open_handle = menu_open_handle.clone();
                                                    move |_, _, cx| {
                                                        menu_open_handle.update(cx, |open, cx| {
                                                            *open = !*open;
                                                            cx.notify();
                                                        });
                                                    }
                                                }),
                                            {
                                                let entity = entity.clone();
                                                move |bounds, _, cx| {
                                                    entity.update(cx, |this, cx| {
                                                        this.menu_button_bounds = Some(bounds);
                                                        cx.notify();
                                                    });
                                                }
                                            },
                                        )
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .h_16()
                    .w_full()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme.library_playlist_section_table_header_text)
                    .border_b_1()
                    .border_color(theme.library_playlist_section_table_header_border)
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
                            // Align header with title text after accounting for thumbnail size and padding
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
                    ),
            )
            .child(
                div().flex_1().relative().px_12().pb_2().child(
                    div().id("tracks_list_container").size_full().child(
                        uniform_list_with_scroll_past(
                            "tracks",
                            len,
                            px(128.0),
                            px(64.0),
                            move |range, _, cx| {
                            let start = range.start.saturating_sub(THUMBNAIL_MARGIN);
                            let end = (range.end + THUMBNAIL_MARGIN).min(len);

                            let thumb_tracks: Vec<TrackId> =
                                (start..end).map(|i| track_ids[i]).collect();

                            controller.request_track_thumbnails(&thumb_tracks, cx);

                            range
                                .map(|i| Self::render_track(i + 1, track_ids[i], cx))
                                .collect()
                            },
                        )
                        .w_full()
                        .h_full()
                        .flex()
                        .flex_col()
                        .track_scroll(&scroll_handle),
                    ),
                ),
            )
            .child(floating_scrollbar(
                "tracks_section_scrollbar",
                scroll_handle,
                RightPad::Pad,
            ))
            .when(menu_open, {
                let menu_open_handle = menu_open_handle.clone();
                move |this| {
                    let Some((top, right)) = dropdown_position else {
                        return this;
                    };

                    this.child(
                        div()
                            .id("playlist_more_dropdown")
                            .absolute()
                            .top(top)
                            .right(right)
                            .min_w(px(180.0))
                            .bg(theme.library_playlist_section_menu_bg)
                            .border_1()
                            .border_color(theme.border)
                            .rounded_md()
                            .py_1()
                            .overflow_hidden()
                            .when(has_folder, {
                                let menu_open_handle = menu_open_handle.clone();
                                move |this| {
                                    this.child(
                                        div()
                                            .id("playlist_rescan")
                                            .flex()
                                            .items_center()
                                            .gap_x_2()
                                            .px_3()
                                            .py_2()
                                            .text_sm()
                                            .text_color(
                                                theme
                                                    .library_playlist_section_button_secondary_text,
                                            )
                                            .bg(theme.library_playlist_section_menu_item_bg)
                                            .hover(|this| {
                                                this.bg(
                                                    theme.library_playlist_section_menu_item_bg_hover,
                                                )
                                            })
                                            .cursor_pointer()
                                            .child(icon(Icons::Scan).size_4())
                                            .child("Refresh / Rescan")
                                            .on_click({
                                                let menu_open_handle = menu_open_handle.clone();
                                                let id = playlist_id;
                                                move |_, _, cx| {
                                                    let controller =
                                                        cx.global::<Controller>().clone();
                                                    controller.rescan_playlist(id, cx);
                                                    menu_open_handle.update(cx, |open, cx| {
                                                        *open = false;
                                                        cx.notify();
                                                    });
                                                }
                                            }),
                                    )
                                }
                            })
                            .when(has_folder, |this| {
                                this.child(div().w_full().h(px(1.0)).my_1().bg(theme.border))
                            })
                            .child(
                                div()
                                    .id("playlist_delete")
                                    .flex()
                                    .items_center()
                                    .gap_x_2()
                                    .px_3()
                                    .py_2()
                                    .text_sm()
                                    .text_color(theme.library_playlist_section_delete_text)
                                    .hover(|this| {
                                        this.bg(theme.library_playlist_section_delete_bg_hover)
                                    })
                                    .cursor_pointer()
                                    .child(icon(Icons::Trash).size_4())
                                    .child("Delete Playlist")
                                    .on_click({
                                        let menu_open_handle = menu_open_handle.clone();
                                        let id = playlist_id;
                                        move |_, _, cx| {
                                            let controller =
                                                cx.global::<Controller>().clone();
                                            controller.delete_playlist(id, cx);
                                            menu_open_handle.update(cx, |open, cx| {
                                                *open = false;
                                                cx.notify();
                                            });
                                            *cx.global_mut::<LibraryRoutes>() =
                                                LibraryRoutes::Playlists;
                                        }
                                    }),
                            ),
                    )
                }
            }),
            {
                let entity = entity.clone();
                move |bounds, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.root_bounds = Some(bounds);
                        cx.notify();
                    });
                }
            },
        )
        .into_any_element()
    }
}
