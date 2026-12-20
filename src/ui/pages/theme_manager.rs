use std::ops::Range;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    WindowBounds, WindowOptions, div, px, size,
};
use wgpui_motion::prelude::MotionExt;

use crate::{
    settings::SettingsStore,
    ui::{
        animations::{page_transition, snappy_interaction_transition},
        components::{
            icons::Icons,
            scrollbar::{RightPad, floating_scrollbar},
            virtual_grid::{VirtualGridScrollController, vgrid},
        },
        theme::Theme,
        theme_manager::{AvailableTheme, ThemeManager},
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeManagerTab {
    Installed,
    Discover,
}

pub struct ThemeManagerView {
    selected_tab: ThemeManagerTab,
    transition_generation: u64,
    scroll_handle: ScrollHandle,
    grid_controller: VirtualGridScrollController,
}

impl ThemeManagerView {
    fn new() -> Self {
        Self {
            selected_tab: ThemeManagerTab::Installed,
            transition_generation: 0,
            scroll_handle: ScrollHandle::new(),
            grid_controller: VirtualGridScrollController::new(),
        }
    }

    fn tab_button(
        &self,
        label: &'static str,
        icon: Icons,
        tab: ThemeManagerTab,
        entity: Entity<Self>,
        theme: &Theme,
    ) -> impl IntoElement {
        let theme = *theme;
        let selected = self.selected_tab == tab;
        div()
            .id(match tab {
                ThemeManagerTab::Installed => "theme_manager_installed_tab",
                ThemeManagerTab::Discover => "theme_manager_discover_tab",
            })
            .px_3()
            .py(px(6.0))
            .flex()
            .items_center()
            .gap_2()
            .rounded_full()
            .bg(if selected {
                theme.switcher_active_bg
            } else {
                theme.switcher_bg
            })
            .text_color(if selected {
                theme.switcher_text_active
            } else {
                theme.switcher_text
            })
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                entity.update(cx, |view, cx| {
                    if view.selected_tab != tab {
                        view.selected_tab = tab;
                        view.transition_generation = view.transition_generation.wrapping_add(1);
                        cx.notify();
                    }
                });
            })
            .motion(format!(
                "theme_manager_tab_{}",
                match tab {
                    ThemeManagerTab::Installed => "installed",
                    ThemeManagerTab::Discover => "discover",
                }
            ))
            .transition(snappy_interaction_transition())
            .while_hovered(move |style| {
                if selected {
                    style
                } else {
                    style.text_color(theme.switcher_text_hover)
                }
            })
            .child(icon.icon().size_4())
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
    }

    fn installed_grid(
        &self,
        entity: Entity<Self>,
        themes: Vec<AvailableTheme>,
        active_theme_id: String,
        theme: &Theme,
    ) -> impl IntoElement {
        let scroll_handle = self.scroll_handle.clone();
        let grid_controller = self.grid_controller.clone();
        let card_theme = *theme;
        let card_entity = entity.clone();
        let grid = vgrid(
            entity,
            "theme_manager_installed_grid",
            themes.len(),
            px(280.0),
            px(0.0),
            px(8.0),
            scroll_handle.clone(),
            &grid_controller,
            move |_, range: Range<usize>, _, _, _| {
                themes
                    .iter()
                    .skip(range.start)
                    .take(range.len())
                    .map(|available| {
                        theme_card(
                            available,
                            available.metadata.id == active_theme_id,
                            &card_theme,
                            card_entity.clone(),
                        )
                    })
                    .collect()
            },
        )
        .fixed_row_height(px(136.0));

        div()
            .relative()
            .size_full()
            .child(grid)
            .child(floating_scrollbar(
                "theme_manager_scrollbar",
                scroll_handle,
                RightPad::Pad,
            ))
    }
}

impl Render for ThemeManagerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let themes = cx.global::<ThemeManager>().themes().to_vec();
        let active_theme_id = cx
            .global::<SettingsStore>()
            .settings
            .appearance
            .theme_id
            .clone();
        let entity = cx.entity();
        let tabs = div().w_full().flex().justify_center().child(
            div()
                .flex()
                .gap_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .bg(theme.switcher_bg)
                .p_1()
                .child(self.tab_button(
                    "Installed",
                    Icons::MonitorDown,
                    ThemeManagerTab::Installed,
                    entity.clone(),
                    &theme,
                ))
                .child(self.tab_button(
                    "Discover",
                    Icons::SearchSparkles,
                    ThemeManagerTab::Discover,
                    entity.clone(),
                    &theme,
                )),
        );

        let content = match self.selected_tab {
            ThemeManagerTab::Installed => self
                .installed_grid(entity, themes, active_theme_id, &theme)
                .into_any_element(),
            ThemeManagerTab::Discover => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .flex_col()
                .gap_3()
                .child(
                    Icons::SearchSparkles
                        .icon()
                        .size_8()
                        .text_color(theme.theme_manager_empty_text),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.theme_manager_empty_text)
                        .child("Coming soon"),
                )
                .into_any_element(),
        };
        let content = div()
            .size_full()
            .motion(ElementId::NamedInteger(
                "theme_manager_content".into(),
                self.transition_generation,
            ))
            .transition(page_transition())
            .enter(|style| style.top(px(8.0)).opacity(0.0))
            .base(|style| style.top(px(0.0)).opacity(1.0))
            .child(content);

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .bg(theme.theme_manager_bg)
            .font_family("Space Grotesk")
            .motion("theme_manager_window")
            .transition(page_transition())
            .enter(|style| style.top(px(12.0)).opacity(0.0))
            .base(|style| style.top(px(0.0)).opacity(1.0))
            .px_6()
            .py_5()
            .child(tabs)
            .child(div().flex_1().min_h_0().child(content))
    }
}

fn theme_card(
    available: &AvailableTheme,
    active: bool,
    theme: &Theme,
    entity: Entity<ThemeManagerView>,
) -> AnyElement {
    let theme = *theme;
    let theme_id = available.metadata.id.clone();
    let motion_id = format!("theme_manager_card_{theme_id}");
    let colors = available.theme.preview_colors();
    let active_border = if active {
        theme.theme_manager_card_border_active
    } else {
        theme.theme_manager_card_border
    };
    div()
        .p_3()
        .size_full()
        .child(
            div()
                .id(format!("theme_card_{}", available.metadata.id))
                .size_full()
                .overflow_hidden()
                .flex()
                .flex_col()
                .rounded_lg()
                .border_1()
                .border_color(active_border)
                .bg(theme.theme_manager_card_bg)
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    activate_theme(&theme_id, cx);
                    entity.update(cx, |_, cx| cx.notify());
                })
                .motion(motion_id)
                .transition(snappy_interaction_transition())
                .while_hovered(move |style| {
                    style
                        .bg(theme.theme_manager_card_bg_hover)
                        .border_color(theme.theme_manager_card_border_active)
                })
                .child(
                    div()
                        .p_2()
                        .w_full()
                        .flex()
                        .gap_2()
                        .rounded_md()
                        .bg(theme.theme_manager_tab_bg)
                        .children(colors.into_iter().map(|color| {
                            div()
                                .flex_1()
                                .h(px(28.0))
                                .rounded_md()
                                .bg(color)
                                .border_1()
                                .border_color(theme.theme_manager_swatch_border)
                        })),
                )
                .child(
                    div()
                        .w_full()
                        .px_2()
                        .py_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.theme_manager_header_text)
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(available.metadata.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.theme_manager_muted_text)
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(format!("By {}", available.metadata.author)),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .rounded_full()
                                .px_2()
                                .py_1()
                                .bg(theme.theme_manager_badge_bg)
                                .text_xs()
                                .text_color(theme.theme_manager_badge_text)
                                .child("Installed"),
                        ),
                ),
        )
        .into_any_element()
}

fn activate_theme(theme_id: &str, cx: &mut App) {
    let Some(theme) = cx
        .global::<ThemeManager>()
        .get(theme_id)
        .map(|available| available.theme)
    else {
        tracing::error!(%theme_id, "selected theme is no longer available");
        return;
    };

    cx.set_global(theme);
    let store = cx.global_mut::<SettingsStore>();
    store.settings.appearance.theme_id = theme_id.to_string();
    if let Err(error) = store.save() {
        tracing::error!(
            path = %store.path().display(),
            %error,
            "failed to save selected theme"
        );
    }
}

pub fn open_theme_manager(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(960.0), px(720.0)), cx)),
        window_min_size: Some(size(px(680.0), px(520.0))),
        ..WindowOptions::default()
    };
    if let Err(error) = cx.open_window(options, |window, cx| {
        window.set_window_title("Theme Manager");
        cx.new(|_| ThemeManagerView::new())
    }) {
        tracing::error!(%error, "failed to open theme manager window");
    }
}
