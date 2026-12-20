use gpui::{
    AnyView, AppContext, Context, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBounds, WindowHandle, WindowOptions, div, img, prelude::FluentBuilder, px, size,
};
use std::collections::HashSet;
use wgpui_motion::prelude::MotionExt;

use crate::{
    app::AppPaths,
    plugins::{
        CompatiblePlugin, PluginCatalog, PluginManagerHandle, PluginRuntimeState, PluginSource,
        PluginStatus, plugin_root,
    },
    settings::SettingsStore,
    ui::{
        animations::snappy_interaction_transition,
        components::{
            icons::{Icons, icon},
            text_box::{TextBox, TextBoxColors, TextBoxState},
            toggle::{ToggleColors, toggle_with_colors},
        },
        pages::library::routes::search::{SearchMatcher, rank_by_fields, search_value},
        theme::Theme,
    },
};

pub struct PluginsSection {
    scroll_handle: ScrollHandle,
    plugin_window: Option<(String, WindowHandle<PluginViewWindow>)>,
    view_notice: Option<String>,
    active_tab: PluginTab,
    catalog: Option<Vec<CompatiblePlugin>>,
    catalog_loading: bool,
    catalog_error: Option<String>,
    install_notice: Option<String>,
    installing: Option<String>,
    search: gpui::Entity<TextBoxState>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PluginTab {
    Installed,
    Discover,
}

impl PluginsSection {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            scroll_handle: ScrollHandle::new(),
            plugin_window: None,
            view_notice: None,
            active_tab: PluginTab::Installed,
            catalog: None,
            catalog_loading: false,
            catalog_error: None,
            install_notice: None,
            installing: None,
            search: cx.new(TextBoxState::new),
        }
    }

    fn refresh(this: &mut Self, cx: &mut Context<Self>) {
        if this.active_tab == PluginTab::Discover {
            this.catalog = None;
            Self::load_catalog(this, cx);
            return;
        }
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let _ = manager.refresh();
        cx.notify();
    }

    fn select_tab(tab: PluginTab, this: &mut Self, cx: &mut Context<Self>) {
        this.active_tab = tab;
        this.install_notice = None;
        if tab == PluginTab::Discover && this.catalog.is_none() {
            Self::load_catalog(this, cx);
        }
        cx.notify();
    }

    fn load_catalog(this: &mut Self, cx: &mut Context<Self>) {
        if this.catalog_loading {
            return;
        }
        this.catalog_loading = true;
        this.catalog_error = None;
        cx.spawn(async move |this, cx| {
            let result = smol::unblock(PluginCatalog::fetch).await;
            let _ = this.update(cx, |this, cx| {
                this.catalog_loading = false;
                match result {
                    Ok(catalog) => {
                        this.catalog = Some(catalog.compatible_plugins());
                    }
                    Err(error) => {
                        this.catalog_error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn install_plugin(plugin: CompatiblePlugin, this: &mut Self, cx: &mut Context<Self>) {
        if this.installing.is_some() {
            return;
        }
        let plugin_id = plugin.listing.id.clone();
        let plugin_name = plugin.listing.name.clone();
        let version = plugin.listing.version.clone();
        let was_disabled = {
            let store = cx.global_mut::<SettingsStore>();
            let was_disabled = store.settings.plugins.disabled.contains(&plugin_id);
            store.settings.plugins.disabled.insert(plugin_id.clone());
            if let Err(error) = store.save() {
                if !was_disabled {
                    store.settings.plugins.disabled.remove(&plugin_id);
                }
                this.catalog_error = Some(format!(
                    "Could not save the disabled-by-default preference: {error}"
                ));
                cx.notify();
                return;
            }
            was_disabled
        };
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        manager.remember_disabled(&plugin_id);
        let root = plugin_root(&cx.global::<AppPaths>().data);
        this.installing = Some(plugin_id.clone());
        this.catalog_error = None;
        this.install_notice = None;
        cx.spawn(async move |this, cx| {
            let result = smol::unblock(move || {
                let package_path = plugin.install(&root)?;
                let loaded = manager.refresh();
                Ok::<_, crate::plugins::PluginCatalogError>((package_path, loaded))
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.installing = None;
                match result {
                    Ok((_, loaded)) => {
                        this.install_notice = Some(if loaded > 0 {
                            format!(
                                "{plugin_name} {version} was installed disabled. Enable it from Installed."
                            )
                        } else {
                            format!(
                                "{plugin_name} {version} was installed, but could not be loaded. Check Installed for details."
                            )
                        });
                        this.active_tab = PluginTab::Installed;
                    }
                    Err(error) => {
                        tracing::error!(
                            plugin = %plugin_id,
                            error = %error,
                            "plugin installation failed"
                        );
                        if !was_disabled {
                            let store = cx.global_mut::<SettingsStore>();
                            store.settings.plugins.disabled.remove(&plugin_id);
                            if let Err(save_error) = store.save() {
                                tracing::error!(
                                    %save_error,
                                    plugin = %plugin_id,
                                    "failed to roll back plugin disabled preference"
                                );
                            }
                        }
                        this.catalog_error = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_enabled(plugin_id: &str, enabled: bool, this: &mut Self, cx: &mut Context<Self>) {
        if !enabled
            && this
                .plugin_window
                .as_ref()
                .is_some_and(|(id, _)| id == plugin_id)
        {
            Self::close_plugin_window(this, cx);
            this.view_notice = None;
        }

        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let changed = if enabled {
            manager.enable(plugin_id)
        } else {
            manager.disable_plugin(plugin_id)
        };
        if changed {
            let store = cx.global_mut::<SettingsStore>();
            if enabled {
                store.settings.plugins.disabled.remove(plugin_id);
            } else {
                store.settings.plugins.disabled.insert(plugin_id.to_owned());
            }
            if let Err(error) = store.save() {
                tracing::error!(%error, plugin = plugin_id, "failed to persist plugin state");
            }
        }
        cx.notify();
    }

    fn close_plugin_window(this: &mut Self, cx: &mut Context<Self>) {
        if let Some((_, window)) = this.plugin_window.take() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn create_plugin_view(
        plugin_id: &str,
        plugin_name: &str,
        this: &mut Self,
        cx: &mut Context<Self>,
    ) {
        if let Some((open_plugin_id, window)) = &this.plugin_window
            && open_plugin_id == plugin_id
            && window
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
        {
            return;
        }
        Self::close_plugin_window(this, cx);

        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let context = crate::plugins::PluginUiContext::from(cx.global::<Theme>());
        match manager.create_plugin_view_with_context(plugin_id, &mut *cx, context) {
            Ok(Some(view)) => {
                let plugin_id = plugin_id.to_owned();
                let title = format!("{plugin_name} — Wiremann Plugin");
                let background = context.theme.background;
                let font_family = context.theme.font_family;
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::centered(size(px(720.0), px(520.0)), cx)),
                    window_min_size: Some(size(px(420.0), px(320.0))),
                    ..WindowOptions::default()
                };
                match cx.open_window(options, move |window, cx| {
                    window.set_window_title(&title);
                    cx.new(|_| PluginViewWindow {
                        view,
                        background,
                        font_family,
                    })
                }) {
                    Ok(window) => {
                        this.plugin_window = Some((plugin_id, window));
                        this.view_notice = None;
                    }
                    Err(error) => {
                        tracing::warn!(plugin = %plugin_id, %error, "failed to open plugin view window");
                        this.view_notice = Some(format!("Could not open plugin view: {error}"));
                    }
                }
            }
            Ok(None) => {
                this.view_notice = Some("This plugin does not provide a view".to_owned());
            }
            Err(error) => {
                tracing::warn!(plugin = plugin_id, %error, "failed to create plugin view");
                this.view_notice = Some(error.to_string());
            }
        }
        cx.notify();
    }

    fn plugin_row(plugin: PluginStatus, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let plugin_id = plugin.id.clone();
        let enabled = plugin.desired_enabled;
        let state_label = match plugin.state {
            PluginRuntimeState::Initializing => "Initializing",
            PluginRuntimeState::Enabling => "Enabling",
            PluginRuntimeState::Enabled => "Running",
            PluginRuntimeState::Disabling => "Disabling",
            PluginRuntimeState::Disabled => "Disabled",
            PluginRuntimeState::Failed => "Failed",
            PluginRuntimeState::ShuttingDown => "Shutting down",
            PluginRuntimeState::Stopped => "Stopped",
        };
        let (state_bg, state_text) = match plugin.state {
            PluginRuntimeState::Enabled => (
                theme.library_plugins_status_running_bg,
                theme.library_plugins_status_running_text,
            ),
            PluginRuntimeState::Disabled => (
                theme.library_plugins_status_disabled_bg,
                theme.library_plugins_status_disabled_text,
            ),
            PluginRuntimeState::Failed => (
                theme.library_plugins_status_failed_bg,
                theme.library_plugins_status_failed_text,
            ),
            PluginRuntimeState::Initializing
            | PluginRuntimeState::Enabling
            | PluginRuntimeState::Disabling
            | PluginRuntimeState::ShuttingDown
            | PluginRuntimeState::Stopped => (
                theme.library_plugins_status_pending_bg,
                theme.library_plugins_status_pending_text,
            ),
        };
        let author = plugin.author.unwrap_or_else(|| "Unknown author".to_owned());
        let description = plugin
            .description
            .unwrap_or_else(|| "No description provided".to_owned());
        let error = plugin.error.clone();
        let view_plugin_id = plugin_id.clone();
        let view_plugin_name = plugin.name.clone();
        let toggle_id = plugin.id.replace('.', "-");
        let action_label = plugin.action_label.unwrap_or_else(|| "View".to_owned());

        let title = div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.library_plugins_title_text)
                    .child(plugin.name),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .bg(state_bg)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(state_text)
                    .child(state_label),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.library_plugins_metadata_text)
                    .child(plugin.version),
            );
        let mut details = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap_1()
            .child(div().flex().items_center().gap_3().child(title))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.library_plugins_metadata_text)
                    .child(format!("by {author}")),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.library_plugins_description_text)
                    .child(description),
            );
        if let Some(error) = error {
            details = details.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_xs()
                    .text_color(theme.library_plugins_error_text)
                    .child(error),
            );
        }

        let plugin_icon = match plugin.icon_path {
            Some(path) => img(path)
                .w(px(88.0))
                .self_stretch()
                .rounded_lg()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .w(px(88.0))
                .self_stretch()
                .rounded_lg()
                .border_1()
                .border_color(theme.library_plugins_icon_border)
                .bg(theme.library_plugins_icon_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    icon(Icons::Plugins)
                        .size_7()
                        .text_color(theme.library_plugins_icon),
                )
                .into_any_element(),
        };

        div()
            .w_full()
            .px_3()
            .py_3()
            .rounded_lg()
            .border_1()
            .border_color(theme.library_plugins_card_border)
            .bg(theme.library_plugins_card_bg)
            .flex()
            .items_stretch()
            .gap_4()
            .child(plugin_icon)
            .child(details)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .child(
                        div()
                            .id(format!("plugin-view-{plugin_id}"))
                            .px_4()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.library_plugins_action_border)
                            .bg(theme.library_plugins_action_bg)
                            .text_sm()
                            .text_color(theme.library_plugins_action_text)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.library_plugins_action_bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                Self::create_plugin_view(
                                    &view_plugin_id,
                                    &view_plugin_name,
                                    this,
                                    cx,
                                );
                            }))
                            .child(action_label),
                    )
                    .children(plugin.commands.into_iter().map(|command| {
                        let plugin_id = plugin_id.clone();
                        let command_id = command.id.clone();
                        div()
                            .id(format!("plugin-command-{plugin_id}-{command_id}"))
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.library_plugins_action_border)
                            .bg(theme.library_plugins_action_bg)
                            .text_sm()
                            .text_color(theme.library_plugins_action_text)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.library_plugins_action_bg_hover))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let manager = cx.global::<PluginManagerHandle>().0.clone();
                                if !manager.invoke_command(&plugin_id, &command_id) {
                                    tracing::warn!(
                                        plugin = %plugin_id,
                                        command = %command_id,
                                        "plugin command could not be invoked"
                                    );
                                }
                                cx.notify();
                            }))
                            .child(command.label)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.library_plugins_toggle_label)
                                    .child(if enabled { "Disable" } else { "Enable" }),
                            )
                            .child(toggle_with_colors(
                                &toggle_id,
                                enabled,
                                ToggleColors {
                                    active_track: theme.library_plugins_toggle_active_bg,
                                    inactive_track: theme.library_plugins_toggle_inactive_bg,
                                    border: theme.library_plugins_toggle_border,
                                    active_thumb: theme.library_plugins_toggle_thumb_active_bg,
                                    inactive_thumb: theme.library_plugins_toggle_thumb_inactive_bg,
                                },
                                {
                                    let plugin_id = plugin_id.clone();
                                    let entity = cx.entity();
                                    move |_, _, app_cx| {
                                        let should_enable = !enabled;
                                        entity.update(app_cx, |this, cx| {
                                            Self::set_enabled(&plugin_id, should_enable, this, cx);
                                        });
                                    }
                                },
                            )),
                    ),
            )
    }

    fn discover_row(
        plugin: &CompatiblePlugin,
        installed_ids: &HashSet<String>,
        installing_id: Option<&str>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let id = plugin.listing.id.clone();
        let name = plugin.listing.name.clone();
        let version = plugin.listing.version.clone();
        let author = plugin
            .listing
            .author
            .clone()
            .unwrap_or_else(|| "Unknown author".to_owned());
        let description = plugin
            .listing
            .description
            .clone()
            .unwrap_or_else(|| "No description provided".to_owned());
        let installed = installed_ids.contains(&id);
        let is_installing = installing_id == Some(id.as_str());
        let is_installing_any = installing_id.is_some();
        let button_label = if is_installing {
            "Installing…"
        } else if installed {
            "Installed"
        } else {
            "Install"
        };
        let install_plugin = (*plugin).clone();
        let plugin_icon = plugin
            .icon_url()
            .map(|url| {
                img(url)
                    .object_fit(ObjectFit::Contain)
                    .size_full()
                    .into_any_element()
            })
            .unwrap_or_else(|| {
                icon(Icons::Plugins)
                    .size_6()
                    .text_color(theme.library_plugins_icon)
                    .into_any_element()
            });

        div()
            .w_full()
            .px_4()
            .py_4()
            .rounded_lg()
            .border_1()
            .border_color(theme.library_plugins_discover_card_border)
            .bg(theme.library_plugins_discover_card_bg)
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .size(px(64.0))
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.library_plugins_icon_border)
                    .bg(theme.library_plugins_icon_bg)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(plugin_icon),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.library_plugins_discover_title)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.library_plugins_discover_metadata)
                                    .child(format!("v{version}")),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.library_plugins_discover_metadata)
                            .child(format!(
                                "by {author} · Wiremann {}.x",
                                plugin.listing.wiremann_major
                            )),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.library_plugins_discover_description)
                            .child(description),
                    ),
            )
            .child(
                div()
                    .id(format!("plugin-install-{id}"))
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.library_plugins_discover_action_border)
                    .bg(theme.library_plugins_discover_action_bg)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.library_plugins_discover_action_text)
                    .when(!installed && !is_installing_any, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(theme.library_plugins_discover_action_bg_hover))
                    })
                    .when(installed || is_installing_any, |this| this.opacity(0.55))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !installed && !is_installing_any {
                            Self::install_plugin(install_plugin.clone(), this, cx);
                        }
                    }))
                    .child(button_label),
            )
    }

    fn tab_button(
        label: &'static str,
        tab_icon: Icons,
        id: &'static str,
        active: bool,
        tab: PluginTab,
        theme: &Theme,
        entity: gpui::Entity<Self>,
    ) -> impl IntoElement {
        let theme = *theme;
        div()
            .id(id)
            .px_3()
            .py(px(6.0))
            .flex()
            .items_center()
            .gap_2()
            .rounded_full()
            .bg(if active {
                theme.switcher_active_bg
            } else {
                theme.switcher_bg
            })
            .text_sm()
            .text_color(if active {
                theme.switcher_text_active
            } else {
                theme.switcher_text
            })
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                entity.update(cx, |this, cx| {
                    if this.active_tab != tab {
                        Self::select_tab(tab, this, cx);
                    }
                });
            })
            .motion(format!(
                "plugins_tab_{}",
                match tab {
                    PluginTab::Installed => "installed",
                    PluginTab::Discover => "discover",
                }
            ))
            .transition(snappy_interaction_transition())
            .while_hovered(move |style| {
                if active {
                    style
                } else {
                    style.text_color(theme.switcher_text_hover)
                }
            })
            .child(icon(tab_icon).size_4())
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
    }
}

impl Render for PluginsSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let mut content = div()
            .flex_1()
            .px_8()
            .pb_6()
            .pt_2()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle);

        match self.active_tab {
            PluginTab::Installed => {
                let query = search_value(&self.search, cx);
                let mut matcher = SearchMatcher::new(&query);
                let plugins = rank_by_fields(
                    &mut matcher,
                    manager
                        .plugins()
                        .into_iter()
                        .map(|plugin| {
                            let fields = vec![
                                plugin.id.clone(),
                                plugin.name.clone(),
                                plugin.author.clone().unwrap_or_default(),
                                plugin.description.clone().unwrap_or_default(),
                            ];
                            (plugin, fields)
                        })
                        .collect(),
                );
                content = content.child(div().w_full().flex().flex_col().gap_3().children(
                    if plugins.is_empty() {
                        vec![
                            div()
                                .w_full()
                                .px_4()
                                .py_8()
                                .rounded_lg()
                                .border_1()
                                .border_color(theme.settings_border)
                                .bg(theme.settings_control_bg)
                                .text_sm()
                                .text_color(theme.settings_muted)
                                .child("No plugins installed"),
                        ]
                    } else {
                        plugins
                            .into_iter()
                            .map(|plugin| Self::plugin_row(plugin, &theme, cx))
                            .collect()
                    },
                ));
            }
            PluginTab::Discover => {
                let query = search_value(&self.search, cx);
                let mut matcher = SearchMatcher::new(&query);
                let plugins = rank_by_fields(
                    &mut matcher,
                    self.catalog
                        .clone()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|plugin| {
                            let fields = vec![
                                plugin.listing.id.clone(),
                                plugin.listing.name.clone(),
                                plugin.listing.author.clone().unwrap_or_default(),
                                plugin.listing.description.clone().unwrap_or_default(),
                            ];
                            (plugin, fields)
                        })
                        .collect(),
                );
                let installed_ids = manager
                    .plugins()
                    .into_iter()
                    .map(|plugin| plugin.id)
                    .collect::<HashSet<_>>();
                let mut discover = div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .px_4()
                            .py_3()
                            .rounded_lg()
                            .border_1()
                            .border_color(theme.library_plugins_discover_warning_border)
                            .bg(theme.library_plugins_discover_warning_bg)
                            .text_sm()
                            .text_color(theme.library_plugins_discover_warning_text)
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .child("Native plugins run code with Wiremann's permissions. Install only plugins you trust; SHA-256 checks the download but does not authenticate its publisher."),
                            ),
                    );
                if self.catalog_loading {
                    discover = discover.child(
                        div()
                            .py_8()
                            .text_sm()
                            .text_color(theme.library_plugins_discover_metadata)
                            .child("Loading plugin catalog…"),
                    );
                } else if plugins.is_empty() && self.catalog_error.is_none() {
                    discover = discover.child(
                        div()
                            .py_8()
                            .text_sm()
                            .text_color(theme.library_plugins_discover_metadata)
                            .child("No plugins are currently compatible with this Wiremann build."),
                    );
                } else {
                    for (source, label) in [
                        (PluginSource::Official, "Official"),
                        (PluginSource::Community, "Community"),
                    ] {
                        let source_plugins = plugins
                            .iter()
                            .filter(|plugin| plugin.listing.source == source)
                            .collect::<Vec<_>>();
                        if source_plugins.is_empty() {
                            continue;
                        }
                        discover = discover.child(
                            div()
                                .mt_2()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.library_plugins_discover_title)
                                .child(label),
                        );
                        discover = discover.children(source_plugins.into_iter().map(|plugin| {
                            Self::discover_row(
                                plugin,
                                &installed_ids,
                                self.installing.as_deref(),
                                &theme,
                                cx,
                            )
                        }));
                    }
                }
                content = content.child(discover);
            }
        }

        if let Some(notice) = &self.view_notice {
            content = content.child(
                div()
                    .mt_4()
                    .px_4()
                    .py_2()
                    .text_sm()
                    .text_color(theme.settings_muted)
                    .child(notice.clone()),
            );
        }
        if let Some(notice) = &self.install_notice {
            content = content.child(
                div()
                    .mt_4()
                    .px_4()
                    .py_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.library_plugins_discover_notice_border)
                    .bg(theme.library_plugins_discover_notice_bg)
                    .text_sm()
                    .text_color(theme.library_plugins_discover_notice_text)
                    .child(notice.clone()),
            );
        }
        if self.active_tab == PluginTab::Discover
            && let Some(error) = &self.catalog_error
        {
            content = content.child(
                div()
                    .mt_4()
                    .px_4()
                    .py_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.library_plugins_discover_error_border)
                    .bg(theme.library_plugins_discover_error_bg)
                    .text_sm()
                    .text_color(theme.library_plugins_discover_error_text)
                    .child(error.clone()),
            );
        }

        let entity = cx.entity();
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
                    .items_center()
                    .justify_between()
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.switcher_bg)
                            .p_1()
                            .child(Self::tab_button(
                                "Installed",
                                Icons::MonitorDown,
                                "plugins-installed-tab",
                                self.active_tab == PluginTab::Installed,
                                PluginTab::Installed,
                                &theme,
                                entity.clone(),
                            ))
                            .child(Self::tab_button(
                                "Discover",
                                Icons::SearchSparkles,
                                "plugins-discover-tab",
                                self.active_tab == PluginTab::Discover,
                                PluginTab::Discover,
                                &theme,
                                entity,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_3()
                            .flex_1()
                            .child(
                                div().w(px(240.0)).flex_shrink_0().child(
                                    TextBox::new(
                                        &self.search,
                                        "plugins_search",
                                        TextBoxColors {
                                            surface: theme.library_tracks_search_surface,
                                            border: theme.library_tracks_search_border,
                                            focused_border: theme
                                                .library_tracks_search_focused_border,
                                            text: theme.library_tracks_search_text,
                                            placeholder: theme.library_tracks_search_placeholder,
                                            caret: theme.library_tracks_search_caret,
                                            selection: theme.library_tracks_search_selection,
                                        },
                                    )
                                    .icon(Icons::Search)
                                    .placeholder("Search plugins")
                                    .on_change({
                                        let entity = cx.entity();
                                        move |_, _, cx| entity.update(cx, |_, cx| cx.notify())
                                    }),
                                ),
                            ),
                    ),
            )
            .child(
                div().w_full().px_8().pb_3().flex().justify_end().child(
                    div()
                        .id("refresh_plugins")
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.settings_border)
                        .bg(theme.settings_control_bg)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.settings_control_bg_hover))
                        .flex()
                        .items_center()
                        .gap_2()
                        .on_click(cx.listener(|this, _, _, cx| Self::refresh(this, cx)))
                        .child(
                            icon(Icons::RefreshCw)
                                .size_4()
                                .text_color(theme.settings_text),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.settings_text)
                                .child("Refresh"),
                        ),
                ),
            )
            .child(content)
    }
}

struct PluginViewWindow {
    view: AnyView,
    background: gpui::Rgba,
    font_family: &'static str,
}

impl Render for PluginViewWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .font_family(self.font_family)
            .bg(self.background)
            .child(self.view.clone())
    }
}
