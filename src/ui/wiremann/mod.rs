mod navbar;
mod titlebar;
pub(crate) use titlebar::pick_and_scan_music_folder;

use crate::controller::Controller;
use crate::ui::animations::page_transition;
use crate::ui::components::keybinds_overlay::{KeybindsOverlay, KeybindsOverlayHandle};
use crate::ui::components::slider::{SliderEvent, SliderState};
use crate::ui::components::toasts::scanning_status::ScanningStatus;
use crate::ui::components::toasts::{ToastManager, ToastManagerHandle};
use crate::ui::helpers::slider_to_duration;
use crate::ui::pages::library::LibraryRoutes;
use crate::ui::pages::library::dock::Dock;
use crate::ui::pages::player::{
    controlbar::ControlBar,
    lyrics::{LyricsState, LyricsStateInner},
};
use crate::ui::pages::{
    library::LibraryPage,
    player::{PlayerPage, PlayerPageHandle},
};
use crate::ui::popout::{PopOutPlayer, PopOutState};
use crate::ui::theme::{DominantColors, Theme};
use crate::ui::{components, global_keybinds};
use crate::{
    app::layout::{LayoutState, LayoutStore, WindowGeometry},
    settings::{SettingsStore, StartupDestination},
};
use components::{Page, image_cache::ImageCache, window_border::window_border};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, BorrowAppContext, Context, ElementId, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, Styled, Window, div, px,
};
use std::time::Duration;
use titlebar::Titlebar;
use wgpui_motion::prelude::MotionExt;

pub struct Wiremann {
    pub titlebar: Entity<Titlebar>,
    pub player_page: Entity<PlayerPage>,
    pub library_page: Entity<LibraryPage>,
    pub dock: Entity<Dock>,
    pub toast_manager: Entity<ToastManager>,
    pub keybinds_overlay: Entity<KeybindsOverlay>,
    pub popout_player: Entity<PopOutPlayer>,
    shortcut_focus: FocusHandle,
    last_layout_snapshot: Option<(WindowGeometry, LayoutState)>,
    layout_save_generation: u64,
    base_rem_size: Option<Pixels>,
}

#[derive(Clone, Copy)]
struct PageTransitionState {
    settled: Page,
    from: Page,
    target: Page,
    generation: u64,
}

impl Wiremann {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe_global::<SettingsStore>(|this, cx| {
            let () = this.player_page.update(cx, |_, cx| cx.notify());
            let () = this.library_page.update(cx, |_, cx| cx.notify());
            cx.notify();
        })
        .detach();
        cx.observe_global::<Theme>(|this, cx| {
            let context = crate::plugins::PluginUiContext::from(cx.global::<Theme>());
            cx.global::<crate::plugins::PluginManagerHandle>()
                .0
                .clone()
                .notify_ui_context_changed(cx, context);
            let () = this.titlebar.update(cx, |_, cx| cx.notify());
            let () = this.player_page.update(cx, |page, cx| {
                page.queue.update(cx, |_, cx| cx.notify());
                page.lyrics.update(cx, |_, cx| cx.notify());
                page.controlbar.update(cx, |_, cx| cx.notify());
                cx.notify();
            });
            let () = this
                .library_page
                .update(cx, super::pages::library::LibraryPage::notify_theme_changed);
            let () = this.dock.update(cx, |_, cx| cx.notify());
            let () = this.toast_manager.update(
                cx,
                super::components::toasts::ToastManager::notify_theme_changed,
            );
            let () = this.keybinds_overlay.update(cx, |_, cx| cx.notify());
            let () = this.popout_player.update(cx, |_, cx| cx.notify());
            cx.notify();
        })
        .detach();
        let startup_destination = cx
            .global::<SettingsStore>()
            .settings
            .general
            .startup_destination;
        let vol_slider_state = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .default_value(100.0)
                .step(1.0)
        });

        let playback_slider_state = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .default_value(0.0)
                .step(1.0)
        });
        cx.subscribe(
            &vol_slider_state,
            |_, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    let controller = cx.global::<Controller>().clone();

                    controller.set_volume(*value / 100.0, cx);
                    cx.notify();
                }
            },
        )
        .detach();

        cx.subscribe(
            &playback_slider_state,
            |_, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    let controller = cx.global::<Controller>();
                    let state = controller.state.read(cx);
                    let current = if let Some(id) = state.playback.current {
                        state.library.tracks.get(&id)
                    } else {
                        None
                    };

                    let duration = if let Some(track) = current {
                        track.duration
                    } else {
                        Duration::from_secs(0)
                    };

                    controller.seek(slider_to_duration(*value, duration));

                    cx.notify();
                }
            },
        )
        .detach();

        cx.set_global(DominantColors::default());
        cx.set_global(match startup_destination {
            StartupDestination::Player => Page::Player,
            StartupDestination::LibraryHome => Page::Library,
        });
        cx.set_global(LibraryRoutes::Home);
        let image_cache_capacity = usize::from(
            cx.global::<SettingsStore>()
                .settings
                .advanced
                .image_cache_capacity_items,
        );
        cx.set_global(ImageCache::with_capacity(image_cache_capacity));
        let scanning_status = ScanningStatus::new(cx).clone();
        cx.set_global(scanning_status);
        let lyrics_state = LyricsState(cx.new(|_| LyricsStateInner::new()));
        cx.set_global(lyrics_state);

        let keybinds_overlay = KeybindsOverlay::new(cx);
        cx.set_global(KeybindsOverlayHandle(keybinds_overlay.clone()));

        global_keybinds::register_keybinds(cx);

        let titlebar = cx.new(|cx| Titlebar::new(cx));
        let controlbar =
            cx.new(|_| ControlBar::new(playback_slider_state.clone(), vol_slider_state.clone()));
        let player_page = cx.new(|cx| PlayerPage::new(cx, controlbar.clone()));
        cx.set_global(PlayerPageHandle(player_page.clone()));
        let library_page = cx.new(|cx| LibraryPage::new(cx));
        let dock = cx.new(|_| Dock::new(playback_slider_state, vol_slider_state));
        let toast_manager = cx.new(|cx| ToastManager::new(cx));
        cx.set_global(ToastManagerHandle(toast_manager.clone()));

        let popout_player = cx.new(|_| PopOutPlayer::new(controlbar));
        let shortcut_focus = cx.focus_handle();

        cx.set_global(PopOutState::default());

        cx.global::<Controller>().load_cached_app_state();

        Self {
            titlebar,
            player_page,
            library_page,
            dock,
            toast_manager,
            keybinds_overlay,
            popout_player,
            shortcut_focus,
            last_layout_snapshot: None,
            layout_save_generation: 0,
            base_rem_size: None,
        }
    }

    pub fn layout_state(&self, cx: &App) -> LayoutState {
        let library = self.library_page.read(cx).layout_state(cx);
        let player = self.player_page.read(cx).layout_state(cx);
        LayoutState {
            library_sidebar_width: library.library_sidebar_width,
            library_sidebar_collapsed: library.library_sidebar_collapsed,
            library_route: library.library_route,
            library_scroll_y: library.library_scroll_y,
            player_panel_width: player.player_panel_width,
            player_panel_visible: player.player_panel_visible,
            player_panel_tab: player.player_panel_tab,
        }
    }

    fn persist_layout_snapshot(geometry: WindowGeometry, layout: LayoutState, cx: &mut App) {
        let remember_window = cx
            .global::<SettingsStore>()
            .settings
            .general
            .remember_window_size_and_position;
        let remember_layout = cx
            .global::<SettingsStore>()
            .settings
            .general
            .remember_layout;
        let store = cx.global_mut::<LayoutStore>();
        if let Err(error) = store.save(Some(geometry), layout, remember_window, remember_layout) {
            tracing::error!(
                path = %store.path().display(),
                %error,
                "failed to save window layout"
            );
        }
    }

    fn schedule_layout_save(&mut self, window: &Window, cx: &mut Context<Self>) {
        let geometry =
            WindowGeometry::from_bounds(window.window_bounds().get_bounds(), window.is_maximized());
        let layout = self.layout_state(cx);
        let snapshot = (geometry, layout);
        if self.last_layout_snapshot == Some(snapshot) {
            return;
        }

        self.last_layout_snapshot = Some(snapshot);
        self.layout_save_generation = self.layout_save_generation.wrapping_add(1);
        let generation = self.layout_save_generation;
        cx.spawn(async move |wiremann, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(650))
                .await;
            let _ = wiremann.update(cx, |wiremann, cx| {
                if wiremann.layout_save_generation == generation {
                    Self::persist_layout_snapshot(geometry, layout, cx);
                }
            });
        })
        .detach();
    }

    pub fn notify_image_views(&mut self, cx: &mut Context<Self>) {
        match *cx.global::<Page>() {
            Page::Library => self
                .library_page
                .update(cx, super::pages::library::LibraryPage::notify_image_views),
            Page::Player => self
                .player_page
                .update(cx, super::pages::player::PlayerPage::notify_image_views),
        }
    }
}

impl Render for Wiremann {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.focused(cx).is_none() {
            window.focus(&self.shortcut_focus, cx);
        }
        let theme = *cx.global::<Theme>();
        self.schedule_layout_save(window, cx);

        let appearance = &cx.global::<SettingsStore>().settings.appearance;
        let base_rem_size = *self.base_rem_size.get_or_insert_with(|| window.rem_size());
        window.set_rem_size(px(base_rem_size.to_f64() as f32
            * f32::from(appearance.text_size_percent)
            / 100.0));
        let reduce_motion = appearance.reduce_motion;
        let page = *cx.global::<Page>();
        let popout_enabled = cx.global::<PopOutState>().enabled;

        let page_state =
            window.use_keyed_state("page_transition", cx, |_, _| PageTransitionState {
                settled: page,
                from: page,
                target: page,
                generation: 0,
            });
        if page_state.read(cx).target != page {
            page_state.update(cx, |state, _| {
                state.from = state.target;
                state.target = page;
                state.generation = state.generation.wrapping_add(1);
            });
        }
        if reduce_motion {
            page_state.update(cx, |state, _| {
                state.settled = page;
                state.from = page;
                state.target = page;
            });
        }
        let transition = *page_state.read(cx);

        let direction = match (transition.from, page) {
            (Page::Library, Page::Player) => 1.0,
            (Page::Player, Page::Library) => -1.0,
            _ => 0.0,
        };
        let is_transitioning = !reduce_motion
            && (transition.target != transition.settled || transition.from != transition.target);

        let page_el = match page {
            Page::Player => div().w_full().h_full().child(self.player_page.clone()),
            Page::Library => div().w_full().h_full().child(self.library_page.clone()),
        };

        let content = if popout_enabled {
            div()
                .id("popout_container")
                .w_full()
                .h_full()
                .min_h_0()
                .child(self.popout_player.clone())
                .into_any_element()
        } else {
            div()
                .id("animation_container")
                .w_full()
                .h_full()
                .min_h_0()
                .map(move |this| {
                    if is_transitioning {
                        let page_state = page_state.clone();
                        let generation = transition.generation;
                        let offset = 360.0 * direction;

                        this.child(
                            page_el
                                .motion(ElementId::NamedInteger("page_slide".into(), generation))
                                .transition(page_transition())
                                .enter(move |style| style.left(px(offset)).opacity(0.0))
                                .base(|style| style.left(px(0.0)).opacity(1.0))
                                .on_settle(move |(), _, cx| {
                                    page_state.update(cx, |state, cx| {
                                        if state.generation == generation && state.target == page {
                                            state.settled = page;
                                            state.from = page;
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                        .into_any_element()
                    } else {
                        this.child(page_el).into_any_element()
                    }
                })
                .into_any_element()
        };

        window_border().child(
            div()
                .id("main_container")
                .track_focus(&self.shortcut_focus)
                .on_action({
                    let library_page = self.library_page.clone();
                    let player_page = self.player_page.clone();
                    move |_: &global_keybinds::FocusSearch, window, cx| match *cx.global::<Page>() {
                        Page::Library => {
                            library_page.update(cx, |library, cx| {
                                library.focus_search(window, cx);
                            });
                        }
                        Page::Player => {
                            player_page.update(cx, |player, cx| {
                                player.focus_search(window, cx);
                            });
                        }
                    }
                })
                .size_full()
                .font_family("Space Grotesk")
                .relative()
                .flex()
                .flex_col()
                .justify_center()
                .items_center()
                .bg(theme.app_bg)
                .child(self.titlebar.clone())
                .child(content)
                .when(!popout_enabled && page == Page::Library, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_4()
                            .w_full()
                            .flex()
                            .justify_center()
                            .px_2()
                            .child(self.dock.clone()),
                    )
                })
                .when(!popout_enabled, |this| {
                    this.child(self.toast_manager.clone())
                })
                .when(!popout_enabled, |this| {
                    this.child(self.keybinds_overlay.clone())
                })
                .into_any_element(),
        )
    }
}
