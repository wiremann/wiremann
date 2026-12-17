use gpui::{
    AnyView, AppContext, Context, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, StyledImage, Window,
    WindowBounds, WindowHandle, WindowOptions, div, img, px, rems, size,
};

use crate::{
    plugins::{PluginManagerHandle, PluginRuntimeState, PluginStatus},
    settings::SettingsStore,
    ui::{
        components::{
            icons::{Icons, icon},
            toggle::{ToggleColors, toggle_with_colors},
        },
        theme::Theme,
    },
};

pub struct PluginsSection {
    scroll_handle: ScrollHandle,
    plugin_window: Option<(String, WindowHandle<PluginViewWindow>)>,
    view_notice: Option<String>,
}

impl PluginsSection {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            scroll_handle: ScrollHandle::new(),
            plugin_window: None,
            view_notice: None,
        }
    }

    fn refresh(cx: &mut Context<Self>) {
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let _ = manager.refresh();
        cx.notify();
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
        if let Some((open_plugin_id, window)) = &this.plugin_window {
            if open_plugin_id == plugin_id
                && window
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
            {
                return;
            }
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
}

impl Render for PluginsSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let plugins = manager.plugins();

        let mut content = div()
            .flex_1()
            .px_8()
            .pb_6()
            .pt_2()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .children(if plugins.is_empty() {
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
                                .child("No plugins discovered"),
                        ]
                    } else {
                        plugins
                            .into_iter()
                            .map(|plugin| Self::plugin_row(plugin, &theme, cx))
                            .collect()
                    }),
            );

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
                    .child(
                        div().flex().flex_col().justify_center().child(
                            div()
                                .text_size(rems(2.0))
                                .font_weight(FontWeight::BOLD)
                                .tracking_tight()
                                .text_color(theme.library_plugins_section_title)
                                .child("Plugins")
                                .child(
                                    div()
                                        .h(px(2.0))
                                        .w_16()
                                        .mt_1()
                                        .bg(theme.library_plugins_section_title),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .id("refresh_plugins")
                            .size(px(32.0))
                            .rounded_md()
                            .border_1()
                            .border_color(theme.settings_border)
                            .bg(theme.settings_control_bg)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.settings_control_bg_hover))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(cx.listener(|_, _, _, cx| Self::refresh(cx)))
                            .child(icon(Icons::Scan).size_4().text_color(theme.settings_text)),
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
