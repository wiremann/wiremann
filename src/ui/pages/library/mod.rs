pub(crate) mod dock;
mod helpers;
mod routes;
pub(crate) use routes::search;
mod sidebar;
mod sort;

use crate::controller::state::{AlbumId, ArtistId, PlaylistId};
use crate::ui::animations::page_transition;
use crate::ui::components::resize_handle::{ResizeHandle, ResizeSide, ResizeState};
use crate::ui::components::text_box::TextBoxState;
use crate::ui::components::virtual_grid::VirtualGridScrollController;
use crate::ui::pages::library::routes::album::AlbumViewSection;
use crate::ui::pages::library::routes::albums::AlbumsSection;
use crate::ui::pages::library::routes::artist::ArtistViewSection;
use crate::ui::pages::library::routes::artists::ArtistsSection;
use crate::ui::pages::library::routes::favorites::FavoritesSection;
use crate::ui::pages::library::routes::home::HomeSection;
use crate::ui::pages::library::routes::playlist::PlaylistViewSection;
use crate::ui::pages::library::routes::playlists::PlaylistsSection;
use crate::ui::pages::library::routes::plugins::PluginsSection;
use crate::ui::pages::library::routes::settings::SettingsSection;
use crate::ui::pages::library::routes::stats::StatsSection;
use crate::ui::pages::library::routes::tracks::TracksSection;
use crate::ui::pages::library::sidebar::{COLLAPSED_SIDEBAR_WIDTH, Sidebar};
use crate::ui::pages::library::sort::{SortControlsState, SortField, SortMenu};
use crate::ui::theme::Theme;
use crate::{
    app::layout::{LayoutState, LayoutStore},
    settings::{LibrarySortCollection, LibrarySortField, SettingsStore, SortPreference},
};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, ElementId, Entity, Global, InteractiveElement, IntoElement,
    ParentElement, Point, Render, ScrollHandle, Styled, UniformListScrollHandle, Window, div, px,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use wgpui_motion::prelude::MotionExt;

#[repr(u64)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum LibraryRoutes {
    // Discovery
    Home,
    Favorites,
    Stats,

    // Collection
    Tracks,
    Albums,
    Artists,
    Playlists,

    // Individual item views
    Album(AlbumId),
    Artist(ArtistId),
    Playlist(PlaylistId),

    // System
    Settings,
    Plugins,
}

#[derive(Clone, Copy)]
struct LibraryTransitionState {
    settled: LibraryRoutes,
    from: LibraryRoutes,
    target: LibraryRoutes,
    generation: u64,
}

#[derive(Clone)]
pub struct LibraryPage {
    sidebar: Entity<Sidebar>,
    sidebar_collapsed: Entity<bool>,
    sidebar_auto_collapsed: bool,
    pending_scroll_restore: bool,
    sidebar_width: Entity<ResizeState>,
    album: Entity<AlbumViewSection>,
    albums: Entity<AlbumsSection>,
    artist: Entity<ArtistViewSection>,
    artists: Entity<ArtistsSection>,
    playlist: Entity<PlaylistViewSection>,
    playlists: Entity<PlaylistsSection>,
    favorites: Entity<FavoritesSection>,
    home: Entity<HomeSection>,
    tracks: Entity<TracksSection>,
    plugins: Entity<PluginsSection>,
    settings: Entity<SettingsSection>,
    stats: Entity<StatsSection>,
}

impl LibraryRoutes {
    #[must_use]
    pub const fn index(self) -> i32 {
        match self {
            Self::Home => 0,
            Self::Favorites => 1,
            Self::Stats => 2,

            Self::Tracks => 3,
            Self::Albums => 4,
            Self::Artists => 5,
            Self::Playlists => 6,

            Self::Album(_) => 7,
            Self::Artist(_) => 8,
            Self::Playlist(_) => 9,

            Self::Settings => 10,
            Self::Plugins => 11,
        }
    }
}

fn initial_sort(
    saved: &std::collections::BTreeMap<LibrarySortCollection, SortPreference>,
    collection: LibrarySortCollection,
    default_field: SortField,
) -> SortControlsState {
    saved.get(&collection).map_or(
        SortControlsState {
            field: default_field,
            descending: false,
        },
        |saved| SortControlsState {
            field: match saved.field {
                LibrarySortField::Title => SortField::Title,
                LibrarySortField::Artist => SortField::Artist,
                LibrarySortField::Album => SortField::Album,
                LibrarySortField::Duration => SortField::Duration,
                LibrarySortField::FileName => SortField::FileName,
                LibrarySortField::Name => SortField::Name,
                LibrarySortField::TrackCount => SortField::TrackCount,
                LibrarySortField::AlbumCount => SortField::AlbumCount,
            },
            descending: saved.descending,
        },
    )
}

fn observe_sort_preferences<T: 'static>(
    cx: &mut Context<T>,
    sort: &Entity<SortControlsState>,
    collection: LibrarySortCollection,
) {
    cx.observe(sort, move |_, sort, cx| {
        let value = *sort.read(cx);
        let store = cx.global_mut::<SettingsStore>();
        if !store.settings.library.remember_sorting_choices {
            return;
        }

        store.settings.library.sort_choices.insert(
            collection,
            SortPreference {
                field: match value.field {
                    SortField::Title => LibrarySortField::Title,
                    SortField::Artist => LibrarySortField::Artist,
                    SortField::Album => LibrarySortField::Album,
                    SortField::Duration => LibrarySortField::Duration,
                    SortField::FileName => LibrarySortField::FileName,
                    SortField::Name => LibrarySortField::Name,
                    SortField::TrackCount => LibrarySortField::TrackCount,
                    SortField::AlbumCount => LibrarySortField::AlbumCount,
                },
                descending: value.descending,
            },
        );
        if let Err(error) = store.save() {
            tracing::error!(
                path = %store.path().display(),
                %error,
                "failed to save library sort preference"
            );
        }
    })
    .detach();
}

impl LibraryPage {
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match *cx.global::<LibraryRoutes>() {
            LibraryRoutes::Tracks => {
                self.tracks.update(cx, |section, cx| {
                    section
                        .search
                        .update(cx, |search, cx| search.focus(window, cx));
                });
                true
            }
            LibraryRoutes::Albums => {
                self.albums.update(cx, |section, cx| {
                    section
                        .search
                        .update(cx, |search, cx| search.focus(window, cx));
                });
                true
            }
            LibraryRoutes::Artists => {
                self.artists.update(cx, |section, cx| {
                    section
                        .search
                        .update(cx, |search, cx| search.focus(window, cx));
                });
                true
            }
            LibraryRoutes::Playlists => {
                self.playlists.update(cx, |section, cx| {
                    section
                        .search
                        .update(cx, |search, cx| search.focus(window, cx));
                });
                true
            }
            LibraryRoutes::Favorites => {
                self.favorites.update(cx, |section, cx| {
                    section
                        .search
                        .update(cx, |search, cx| search.focus(window, cx));
                });
                true
            }
            LibraryRoutes::Settings => self
                .settings
                .update(cx, |settings, cx| settings.focus_search(window, cx)),
            _ => false,
        }
    }

    pub fn restore_output_device(&mut self, device_id: Option<String>, cx: &mut Context<Self>) {
        self.settings.update(cx, |settings, cx| {
            settings.restore_output_device(device_id, cx);
        });
    }

    pub fn notify_theme_changed(&mut self, cx: &mut Context<Self>) {
        self.sidebar.update(cx, |_, cx| cx.notify());
        self.album.update(cx, |_, cx| cx.notify());
        self.albums.update(cx, |section, cx| {
            section.sort_menu.update(cx, |_, cx| cx.notify());
            cx.notify();
        });
        self.artist.update(cx, |_, cx| cx.notify());
        self.artists.update(cx, |section, cx| {
            section.sort_menu.update(cx, |_, cx| cx.notify());
            cx.notify();
        });
        self.playlist.update(cx, |_, cx| cx.notify());
        self.playlists.update(cx, |section, cx| {
            section.sort_menu.update(cx, |_, cx| cx.notify());
            cx.notify();
        });
        self.favorites.update(cx, |_, cx| cx.notify());
        self.home.update(cx, |_, cx| cx.notify());
        self.tracks.update(cx, |section, cx| {
            section.sort_menu.update(cx, |_, cx| cx.notify());
            cx.notify();
        });
        self.plugins.update(cx, |_, cx| cx.notify());
        self.settings.update(cx, |_, cx| cx.notify());
        self.stats.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    pub fn new(cx: &mut App) -> Self {
        let settings = cx.global::<SettingsStore>().settings.clone();
        let remember_layout = cx
            .global::<SettingsStore>()
            .settings
            .general
            .remember_layout;
        let sort_choices = if settings.library.remember_sorting_choices {
            settings.library.sort_choices.clone()
        } else {
            BTreeMap::default()
        };
        let albums_sort = initial_sort(
            &sort_choices,
            LibrarySortCollection::Albums,
            SortField::Name,
        );
        let artists_sort = initial_sort(
            &sort_choices,
            LibrarySortCollection::Artists,
            SortField::Name,
        );
        let playlists_sort = initial_sort(
            &sort_choices,
            LibrarySortCollection::Playlists,
            SortField::Name,
        );
        let tracks_sort = initial_sort(
            &sort_choices,
            LibrarySortCollection::Tracks,
            SortField::Title,
        );
        let saved_layout = if remember_layout {
            cx.global::<LayoutStore>().layout()
        } else {
            LayoutState::default()
        };
        *cx.global_mut::<LibraryRoutes>() = saved_layout.library_route;
        let sidebar_collapsed = cx.new(|_| saved_layout.library_sidebar_collapsed);
        LibraryPage {
            sidebar: cx.new(|_| Sidebar {
                collapsed: sidebar_collapsed.clone(),
            }),
            sidebar_collapsed,
            sidebar_auto_collapsed: false,
            pending_scroll_restore: remember_layout,
            sidebar_width: cx.new(|_| {
                ResizeState::new(
                    ResizeSide::Left,
                    saved_layout.library_sidebar_width,
                    220.0,
                    420.0,
                )
            }),
            album: cx.new(|cx| AlbumViewSection {
                album_id: cx.new(|_| None),
                scroll_handle: UniformListScrollHandle::new(),
            }),
            albums: cx.new(|cx| {
                let sort = cx.new(|_| albums_sort);
                let search = cx.new(TextBoxState::new);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                observe_sort_preferences(cx, &sort, LibrarySortCollection::Albums);
                AlbumsSection {
                    scroll_handle: ScrollHandle::new(),
                    search,
                    grid_controller: VirtualGridScrollController::new(),
                    sort_menu: cx.new(|_| {
                        SortMenu::new(
                            "albums_sort",
                            sort.clone(),
                            AlbumsSection::SORT_FIELDS,
                            px(150.0),
                            px(72.0),
                            px(32.0),
                        )
                    }),
                    sort,
                    sorted_ids: Arc::default(),
                    sort_cache_key: None,
                }
            }),
            artist: cx.new(|cx| ArtistViewSection {
                artist_id: cx.new(|_| None),
                scroll_handle: UniformListScrollHandle::new(),
            }),
            artists: cx.new(|cx| {
                let sort = cx.new(|_| artists_sort);
                let search = cx.new(TextBoxState::new);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                observe_sort_preferences(cx, &sort, LibrarySortCollection::Artists);
                ArtistsSection {
                    scroll_handle: ScrollHandle::new(),
                    search,
                    grid_controller: VirtualGridScrollController::new(),
                    sort_menu: cx.new(|_| {
                        SortMenu::new(
                            "artists_sort",
                            sort.clone(),
                            ArtistsSection::SORT_FIELDS,
                            px(116.0),
                            px(72.0),
                            px(32.0),
                        )
                    }),
                    sort,
                    sorted_ids: Arc::default(),
                    sort_cache_key: None,
                }
            }),
            playlist: cx.new(|cx| PlaylistViewSection {
                playlist_id: cx.new(|_| None),
                menu_open: cx.new(|_| false),
                menu_button_bounds: None,
                root_bounds: None,
                scroll_handle: UniformListScrollHandle::new(),
            }),
            playlists: cx.new(|cx| {
                let sort = cx.new(|_| playlists_sort);
                let search = cx.new(TextBoxState::new);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                observe_sort_preferences(cx, &sort, LibrarySortCollection::Playlists);
                PlaylistsSection {
                    scroll_handle: ScrollHandle::new(),
                    search,
                    grid_controller: VirtualGridScrollController::new(),
                    sort_menu: cx.new(|_| {
                        SortMenu::new(
                            "playlists_sort",
                            sort.clone(),
                            PlaylistsSection::SORT_FIELDS,
                            px(116.0),
                            px(72.0),
                            px(220.0),
                        )
                    }),
                    sort,
                    sorted_ids: Arc::default(),
                    sort_cache_key: None,
                }
            }),
            favorites: cx.new(|cx| {
                let search = cx.new(TextBoxState::new);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                FavoritesSection {
                    scroll_handle: UniformListScrollHandle::new(),
                    search,
                }
            }),
            home: cx.new(|cx| HomeSection {
                scroll_handle: ScrollHandle::new(),
                avail_width: cx.new(|_| 800.0),
            }),
            tracks: cx.new(|cx| {
                let sort = cx.new(|_| tracks_sort);
                let search = cx.new(TextBoxState::new);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                observe_sort_preferences(cx, &sort, LibrarySortCollection::Tracks);
                TracksSection {
                    scroll_handle: UniformListScrollHandle::new(),
                    search,
                    sort_menu: cx.new(|_| {
                        SortMenu::new(
                            "tracks_sort",
                            sort.clone(),
                            TracksSection::SORT_FIELDS,
                            px(184.0),
                            px(72.0),
                            px(48.0),
                        )
                    }),
                    sort,
                    sorted_ids: Arc::default(),
                    sort_cache_key: None,
                }
            }),
            plugins: cx.new(PluginsSection::new),
            settings: cx.new(SettingsSection::new),
            stats: cx.new(|_| StatsSection {
                scroll_handle: ScrollHandle::new(),
            }),
        }
    }

    pub fn notify_image_views(&mut self, cx: &mut Context<Self>) {
        match *cx.global::<LibraryRoutes>() {
            LibraryRoutes::Home => self.home.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Favorites => self.favorites.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Stats => self.stats.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Tracks => self.tracks.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Albums => self.albums.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Artists => self.artists.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Playlists => self.playlists.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Album(_) => self.album.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Artist(_) => self.artist.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Playlist(_) => self.playlist.update(cx, |_, cx| cx.notify()),
            LibraryRoutes::Settings | LibraryRoutes::Plugins => {}
        }
    }

    pub fn layout_state(&self, cx: &App) -> LayoutState {
        let route = *cx.global::<LibraryRoutes>();
        LayoutState {
            library_sidebar_width: self.sidebar_width.read(cx).width(),
            library_sidebar_collapsed: *self.sidebar_collapsed.read(cx)
                && !self.sidebar_auto_collapsed,
            library_route: route,
            library_scroll_y: (-self.current_scroll_offset(route, cx).y.to_f64() as f32).max(0.0),
            ..LayoutState::default()
        }
    }

    fn current_scroll_offset(&self, route: LibraryRoutes, cx: &App) -> Point<gpui::Pixels> {
        match route {
            LibraryRoutes::Home => self.home.read(cx).scroll_handle.offset(),
            LibraryRoutes::Favorites => self
                .favorites
                .read(cx)
                .scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
            LibraryRoutes::Stats => self.stats.read(cx).scroll_handle.offset(),
            LibraryRoutes::Tracks => self
                .tracks
                .read(cx)
                .scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
            LibraryRoutes::Albums => self.albums.read(cx).scroll_handle.offset(),
            LibraryRoutes::Artists => self.artists.read(cx).scroll_handle.offset(),
            LibraryRoutes::Playlists => self.playlists.read(cx).scroll_handle.offset(),
            LibraryRoutes::Album(_) => self
                .album
                .read(cx)
                .scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
            LibraryRoutes::Artist(_) => self
                .artist
                .read(cx)
                .scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
            LibraryRoutes::Playlist(_) => self
                .playlist
                .read(cx)
                .scroll_handle
                .0
                .borrow()
                .base_handle
                .offset(),
            LibraryRoutes::Settings => Point::new(px(0.0), self.settings.read(cx).scroll_offset()),
            LibraryRoutes::Plugins => Point::default(),
        }
    }

    fn restore_scroll_offset(&self, route: LibraryRoutes, y: f32, cx: &mut Context<Self>) {
        let offset = Point::new(px(0.0), px(-y));
        match route {
            LibraryRoutes::Home => self
                .home
                .update(cx, |page, _| page.scroll_handle.set_offset(offset)),
            LibraryRoutes::Favorites => self.favorites.update(cx, |page, _| {
                page.scroll_handle.0.borrow().base_handle.set_offset(offset);
            }),
            LibraryRoutes::Stats => self
                .stats
                .update(cx, |page, _| page.scroll_handle.set_offset(offset)),
            LibraryRoutes::Tracks => self.tracks.update(cx, |page, _| {
                page.scroll_handle.0.borrow().base_handle.set_offset(offset);
            }),
            LibraryRoutes::Albums => self
                .albums
                .update(cx, |page, _| page.scroll_handle.set_offset(offset)),
            LibraryRoutes::Artists => self
                .artists
                .update(cx, |page, _| page.scroll_handle.set_offset(offset)),
            LibraryRoutes::Playlists => self
                .playlists
                .update(cx, |page, _| page.scroll_handle.set_offset(offset)),
            LibraryRoutes::Album(_) => self.album.update(cx, |page, _| {
                page.scroll_handle.0.borrow().base_handle.set_offset(offset);
            }),
            LibraryRoutes::Artist(_) => self.artist.update(cx, |page, _| {
                page.scroll_handle.0.borrow().base_handle.set_offset(offset);
            }),
            LibraryRoutes::Playlist(_) => self.playlist.update(cx, |page, _| {
                page.scroll_handle.0.borrow().base_handle.set_offset(offset);
            }),
            LibraryRoutes::Settings => self.settings.update(cx, |page, _| {
                page.set_scroll_offset(offset);
            }),
            LibraryRoutes::Plugins => {}
        }
    }
}

impl Render for LibraryPage {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();

        // let controller = cx.global::<Controller>().clone();
        // let state = controller.state.read(cx);

        // let tracks_fp = fingerprint_tracks(state.library.tracks.keys().copied());
        // let playlists_fp = fingerprint_playlists(state.library.playlists.keys().copied());

        // let combined_fp = tracks_fp ^ playlists_fp;

        let section = *cx.global::<LibraryRoutes>();
        if self.pending_scroll_restore {
            let saved = cx.global::<LayoutStore>().layout();
            if saved.library_route == section {
                self.restore_scroll_offset(section, saved.library_scroll_y, cx);
            }
            self.pending_scroll_restore = false;
        }

        let sidebar_width = self.sidebar_width.read(cx).width();
        let sidebar_resizing = self.sidebar_width.read(cx).is_resizing();
        let mut sidebar_collapsed = *self.sidebar_collapsed.read(cx);
        if section == LibraryRoutes::Settings
            && window.bounds().size.width < px(900.0)
            && !sidebar_collapsed
        {
            self.sidebar_collapsed.update(cx, |collapsed, cx| {
                if !*collapsed {
                    *collapsed = true;
                    cx.notify();
                }
            });
            self.sidebar_auto_collapsed = true;
            sidebar_collapsed = true;
        } else if section == LibraryRoutes::Settings
            && window.bounds().size.width >= px(900.0)
            && self.sidebar_auto_collapsed
        {
            self.sidebar_collapsed.update(cx, |collapsed, cx| {
                if *collapsed {
                    *collapsed = false;
                    cx.notify();
                }
            });
            self.sidebar_auto_collapsed = false;
            sidebar_collapsed = false;
        }

        let section_el = match section {
            LibraryRoutes::Home => div().w_full().h_full().child(self.home.clone()),
            LibraryRoutes::Favorites => div().w_full().h_full().child(self.favorites.clone()),
            LibraryRoutes::Stats => div().w_full().h_full().child(self.stats.clone()),
            LibraryRoutes::Tracks => div().w_full().h_full().child(self.tracks.clone()),
            LibraryRoutes::Albums => div().w_full().h_full().child(self.albums.clone()),
            LibraryRoutes::Artists => div().w_full().h_full().child(self.artists.clone()),
            LibraryRoutes::Playlists => div().w_full().h_full().child(self.playlists.clone()),
            LibraryRoutes::Settings => div().w_full().h_full().child(self.settings.clone()),
            LibraryRoutes::Plugins => div().w_full().h_full().child(self.plugins.clone()),
            LibraryRoutes::Album(id) => {
                self.album.update(cx, |this, cx| {
                    this.album_id.update(cx, |this, _| *this = Some(id));
                    cx.notify();
                });
                div().w_full().h_full().child(self.album.clone())
            }
            LibraryRoutes::Artist(id) => {
                self.artist.update(cx, |this, cx| {
                    this.artist_id.update(cx, |this, _| *this = Some(id));
                    cx.notify();
                });
                div().w_full().h_full().child(self.artist.clone())
            }
            LibraryRoutes::Playlist(id) => {
                self.playlist.update(cx, |this, cx| {
                    if *this.playlist_id.read(cx) != Some(id) {
                        this.playlist_id.update(cx, |this, _| *this = Some(id));
                        this.menu_open.update(cx, |open, cx| {
                            *open = false;
                            cx.notify();
                        });
                    }
                    cx.notify();
                });
                div().w_full().h_full().child(self.playlist.clone())
            }
        };
        let reduce_motion = cx
            .global::<SettingsStore>()
            .settings
            .appearance
            .reduce_motion;
        let transition_state =
            window.use_keyed_state("library_transition", cx, |_, _| LibraryTransitionState {
                settled: section,
                from: section,
                target: section,
                generation: 0,
            });
        if transition_state.read(cx).target != section {
            transition_state.update(cx, |state, _| {
                state.from = state.target;
                state.target = section;
                state.generation = state.generation.wrapping_add(1);
            });
        }
        if reduce_motion {
            transition_state.update(cx, |state, _| {
                state.settled = section;
                state.from = section;
                state.target = section;
            });
        }
        let transition = *transition_state.read(cx);

        let direction = (section.index() - transition.from.index()).signum() as f32;
        let is_transitioning = !reduce_motion
            && (transition.target != transition.settled || transition.from != transition.target);

        let sidebar_container = div()
            .w(px(if sidebar_collapsed {
                COLLAPSED_SIDEBAR_WIDTH
            } else {
                sidebar_width
            }))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .child(self.sidebar.clone());
        let sidebar_container = if sidebar_resizing {
            sidebar_container.into_any_element()
        } else {
            sidebar_container
                .motion(ElementId::NamedInteger(
                    "library_sidebar_width".into(),
                    self.sidebar_width.read(cx).motion_generation(),
                ))
                .transition(page_transition())
                .into_any_element()
        };

        let library_section = div()
            .id("library_page_content")
            .w_full()
            .h_full()
            .map(move |this| {
                if is_transitioning {
                    let transition_state = transition_state.clone();
                    let generation = transition.generation;

                    this.child(section_el)
                        .motion(ElementId::NamedInteger(
                            "library_section".into(),
                            generation,
                        ))
                        .transition(page_transition())
                        .enter(move |style| style.top(px(360.0 * direction)).opacity(0.0))
                        .base(|style| style.top(px(0.0)).opacity(1.0))
                        .on_settle(move |(), _, cx| {
                            transition_state.update(cx, |state, cx| {
                                if state.generation == generation && state.target == section {
                                    state.settled = section;
                                    state.from = section;
                                    cx.notify();
                                }
                            });
                        })
                        .into_any_element()
                } else {
                    this.child(section_el).into_any_element()
                }
            });

        div()
            .size_full()
            .bg(theme.library_bg)
            .text_color(theme.library_text)
            .px_2()
            .pt_2()
            .flex()
            .child(sidebar_container)
            .when(!sidebar_collapsed, |this| {
                this.child(ResizeHandle::new(&self.sidebar_width))
            })
            .child(
                div()
                    .id("library_content_area")
                    .w_full()
                    .h_full()
                    .child(library_section),
            )
    }
}

impl Global for LibraryRoutes {}
