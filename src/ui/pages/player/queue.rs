use crate::controller::state::{ArtistId, TrackId};
use crate::controller::{Controller, state::Track};
use crate::ui::animations::page_transition;
use crate::ui::components::icons::Icons;
use crate::ui::components::image_cache::{ImageCache, image_with_loader};
use crate::ui::components::text_box::{TextBox, TextBoxColors, TextBoxState};
use crate::ui::pages::library::search::{SearchMatcher, rank_by_score, search_value};
use crate::ui::theme::Theme;
use ahash::AHashMap;
use gpui::{
    App, AppContext, Context, Entity, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, ScrollStrategy, StatefulInteractiveElement, Styled, StyledImage,
    UniformListScrollHandle, Window, div, img, px, transparent_black, uniform_list,
};
use std::sync::Arc;
use wgpui_motion::prelude::MotionExt;

const THUMBNAIL_MARGIN: usize = 16;

struct ItemData {
    id: TrackId,
    title: String,
    artists: Vec<ArtistId>,
}

#[allow(unused)]
pub struct Item {
    data: ItemData,
    idx: usize,
}

impl Item {
    pub fn new(cx: &mut App, track: Arc<Track>, idx: usize) -> Entity<Self> {
        cx.new(move |_| {
            let track = track.clone();

            let data = ItemData {
                id: track.id,
                title: track.title.to_string(),
                artists: track.artists.clone(),
            };

            Self { data, idx }
        })
    }
}

impl Render for Item {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image_id = {
            let state = cx.global::<Controller>().state.read(cx);
            state
                .library
                .tracks
                .get(&self.data.id)
                .and_then(|t| t.image_id)
        };

        let thumbnail = image_id.and_then(|id| cx.global_mut::<ImageCache>().get(&id));
        let loading = image_id.is_some_and(|id| {
            cx.global::<ImageCache>()
                .is_loading(id, crate::cacher::ImageKind::ThumbnailSmall)
        }) || cx
            .global::<ImageCache>()
            .is_track_loading(self.data.id, crate::cacher::ImageKind::ThumbnailSmall);

        let theme = *cx.global::<Theme>();
        let state = cx.global::<Controller>().state.read(cx);

        let is_current = Some(&self.data.id) == state.playback.current.as_ref();

        div()
            .id(format!("track_item_{:?}", self.data.id.0))
            .h(px(64.))
            .w_full()
            .flex()
            .items_center()
            .p_3()
            .gap_4()
            .mb_2()
            .rounded_lg()
            .cursor_pointer()
            .child(
                image_with_loader(
                    match thumbnail {
                        Some(image) => img(ImageSource::Render(image.clone()))
                            .object_fit(ObjectFit::Contain)
                            .size_full()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                        None => img("icons/placeholder.svg")
                            .bg(theme.image_placeholder_bg)
                            .text_color(theme.image_placeholder_icon)
                            .object_fit(ObjectFit::Contain)
                            .size_full()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border),
                    },
                    loading,
                    format!("queue_loader_{:?}_{}", self.data.id.0, self.idx),
                    &theme,
                )
                .size_12()
                .flex_shrink_0(),
            )
            .child(
                div()
                    .flex_col()
                    .flex_1()
                    .child(
                        div()
                            .text_base()
                            .truncate()
                            .text_color(if is_current {
                                theme.queue_item_current_title_text
                            } else {
                                theme.queue_item_title_text
                            })
                            .child(self.data.title.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .truncate()
                            .text_color(theme.queue_item_artist_text)
                            .child(
                                self.data
                                    .artists
                                    .iter()
                                    .filter_map(|id| state.library.artist(*id))
                                    .map(|artist| artist.name.as_ref())
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            ),
                    ),
            )
    }
}

#[derive(Clone)]
pub struct Queue {
    pub views: Entity<AHashMap<(TrackId, usize), Entity<Item>>>,
    pub scroll_handle: UniformListScrollHandle,
    pub stop_auto_scroll: Entity<bool>,
    search: Entity<TextBoxState>,

    last_tracks: Vec<TrackId>,
    last_order: Vec<usize>,
    last_current: Option<TrackId>,
}

impl Queue {
    pub fn new(cx: &mut App, scroll_handle: UniformListScrollHandle) -> Entity<Self> {
        cx.new(|cx| {
            let search = cx.new(TextBoxState::new);
            cx.observe(&search, |_, _, cx| cx.notify()).detach();
            Self {
                views: cx.new(|_| AHashMap::new()),
                scroll_handle,
                stop_auto_scroll: cx.new(|_| false),
                search,

                last_tracks: vec![],
                last_order: vec![],
                last_current: None,
            }
        })
    }

    fn get_or_create_item(
        views: &Entity<AHashMap<(TrackId, usize), Entity<Item>>>,
        track: Arc<Track>,
        idx: usize,
        cx: &mut App,
    ) -> Entity<Item> {
        let key = (track.id, idx);
        views.update(cx, |this, cx| {
            this.entry(key)
                .or_insert_with(|| Item::new(cx, track, idx))
                .clone()
        })
    }

    pub fn scroll_to_item(&self, cx: &mut App) {
        let controller = cx.global::<Controller>();
        let state = controller.state.read(cx);

        let idx = if let Some(current) = &state.playback.current {
            state
                .queue
                .order
                .iter()
                .position(|&i| state.queue.tracks[i] == *current)
                .unwrap_or(0)
        } else {
            0
        };

        if !self.stop_auto_scroll.read(cx) {
            self.scroll_handle
                .scroll_to_item(idx, ScrollStrategy::Nearest);
        }
    }
}

impl Render for Queue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let views = self.views.clone();
        let stop_auto_scroll = self.stop_auto_scroll.clone();

        let controller = cx.global::<Controller>().clone();

        let state = controller.state.read(cx).clone();

        let tracks = state.queue.tracks.clone();
        let order = state.queue.order.clone();
        let current = state.playback.current;
        let query = search_value(&self.search, cx);
        let mut matcher = SearchMatcher::new(&query);

        let queue_changed = self.last_tracks != tracks || self.last_order != order;
        let current_changed = self.last_current != current;

        if queue_changed {
            self.views.update(cx, |map, _| map.clear());

            self.last_tracks.clone_from(&tracks);
            self.last_order.clone_from(&order);
        }

        if current_changed {
            self.last_current = current;
            let items = self.views.read(cx).values().cloned().collect::<Vec<_>>();
            cx.defer(move |cx| {
                for item in items {
                    item.update(cx, |_, cx| cx.notify());
                }
            });
        }

        if (queue_changed || current_changed) && !self.stop_auto_scroll.read(cx) {
            let this = self.clone();
            cx.defer(move |cx| {
                this.scroll_to_item(cx);
            });
        }

        let tracks = self.last_tracks.clone();
        let queue_order = self.last_order.clone();
        let visible_order = if query.trim().is_empty() {
            (0..queue_order.len()).collect()
        } else {
            let candidates = queue_order
                .iter()
                .enumerate()
                .filter_map(|(position, &track_index)| {
                    let track = state.library.tracks.get(&tracks[track_index])?;
                    let artists = track
                        .artists(&state.library)
                        .map(|artist| artist.name.as_ref())
                        .collect::<Vec<_>>()
                        .join(" ");
                    Some((position, format!("{} {artists}", track.title)))
                })
                .collect::<Vec<_>>();
            let haystacks = candidates
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>();
            let scores = matcher.scores(&haystacks);
            let visible_matches = candidates
                .into_iter()
                .zip(scores)
                .filter_map(|((position, _), score)| score.map(|score| (position, score)))
                .collect();
            rank_by_score(visible_matches)
        };
        let len = visible_order.len();
        let scroll_handle = self.scroll_handle.clone();
        let theme = *cx.global::<Theme>();
        div()
            .id("queue_container")
            .on_hover(move |hovered, _, cx| stop_auto_scroll.update(cx, |this, _| *this = *hovered))
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().px_3().py_2().child(
                    TextBox::new(
                        &self.search,
                        "queue_search",
                        TextBoxColors {
                            surface: theme.queue_search_surface,
                            border: theme.queue_search_border,
                            focused_border: theme.queue_search_focused_border,
                            text: theme.queue_search_text,
                            placeholder: theme.queue_search_placeholder,
                            caret: theme.queue_search_caret,
                            selection: theme.queue_search_selection,
                        },
                    )
                    .icon(Icons::Search)
                    .placeholder("Search queue"),
                ),
            )
            .child(
                uniform_list("queue", len, move |range, _, cx| {
                    let visible_tracks: Vec<TrackId> = range
                        .clone()
                        .map(|i| tracks[queue_order[visible_order[i]]])
                        .collect();

                    let start = range.start.saturating_sub(THUMBNAIL_MARGIN);
                    let end = (range.end + THUMBNAIL_MARGIN).min(len);

                    let thumb_tracks: Vec<TrackId> = (start..end)
                        .map(|i| tracks[queue_order[visible_order[i]]])
                        .collect();

                    controller.request_track_thumbnails(&thumb_tracks, cx);

                    views.update(cx, |map, _| {
                        map.retain(|(id, _), _| visible_tracks.contains(id));
                    });

                    range
                        .map(|i| {
                            let state = cx.global::<Controller>().state.read(cx).clone();
                            let theme = *cx.global::<Theme>();

                            let real_index = &tracks[queue_order[visible_order[i]]];

                            if let Some(track) = state.library.tracks.get(real_index) {
                                let is_current = Some(&track.id) == state.playback.current.as_ref();
                                let id = track.id;

                                div()
                                    .id(format!("track_{:?}_{i}", track.id.0))
                                    .w_full()
                                    .rounded_lg()
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        cx.global::<Controller>().load_audio(&id, cx);
                                    })
                                    .motion(format!("queue_track_{:?}", track.id.0))
                                    .transition(page_transition())
                                    .base(|style| {
                                        style.border_1().border_color(transparent_black())
                                    })
                                    .when(!is_current, move |motion| {
                                        motion.while_hovered(move |style| {
                                            style.bg(theme.queue_item_bg_hover)
                                        })
                                    })
                                    .variant_when(is_current, move |style| {
                                        style
                                            .bg(theme.queue_item_bg_current)
                                            .border_color(theme.border)
                                    })
                                    .child(Queue::get_or_create_item(&views, track.clone(), i, cx))
                                    .into_any_element()
                            } else {
                                div()
                                    .id("undefined")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child("Track not loaded...")
                                    .into_any_element()
                            }
                        })
                        .collect()
                })
                .w_full()
                .h_full()
                .flex()
                .flex_col()
                .track_scroll(&scroll_handle),
            )
    }
}
