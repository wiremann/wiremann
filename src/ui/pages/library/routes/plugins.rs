use gpui::{
    AnyView, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px, rems,
};

use crate::{
    plugins::{PluginManagerHandle, PluginRuntimeState, PluginStatus},
    settings::SettingsStore,
    ui::{
        components::{
            icons::{Icons, icon},
            toggle::toggle,
        },
        theme::Theme,
    },
};

pub struct PluginsSection {
    scroll_handle: ScrollHandle,
    plugin_view: Option<(String, AnyView)>,
    view_notice: Option<String>,
}

impl PluginsSection {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            scroll_handle: ScrollHandle::new(),
            plugin_view: None,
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
                .plugin_view
                .as_ref()
                .is_some_and(|(view_plugin_id, _)| view_plugin_id == plugin_id)
        {
            this.plugin_view = None;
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

    fn create_plugin_view(plugin_id: &str, this: &mut Self, cx: &mut Context<Self>) {
        let manager = cx.global::<PluginManagerHandle>().0.clone();
        let context = crate::plugins::PluginUiContext::from(cx.global::<Theme>());
        match manager.create_plugin_view_with_context(plugin_id, &mut *cx, context) {
            Ok(Some(view)) => {
                this.plugin_view = Some((plugin_id.to_owned(), view));
                this.view_notice = None;
            }
            Ok(None) => {
                this.plugin_view = None;
                this.view_notice = Some("This plugin does not provide a view".to_owned());
            }
            Err(error) => {
                tracing::warn!(plugin = plugin_id, %error, "failed to create plugin view");
                this.plugin_view = None;
                this.view_notice = Some(error.to_string());
            }
        }
        cx.notify();
    }

    fn plugin_row(plugin: PluginStatus, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let plugin_id = plugin.id.clone();
        let enabled = plugin.desired_enabled;
        let toggle_id = plugin.id.replace('.', "-");
        let state_label = match plugin.state {
            PluginRuntimeState::Initializing => "Initializing",
            PluginRuntimeState::Enabling => "Enabling",
            PluginRuntimeState::Enabled => "Enabled",
            PluginRuntimeState::Disabling => "Disabling",
            PluginRuntimeState::Disabled => "Disabled",
            PluginRuntimeState::Failed => "Failed",
            PluginRuntimeState::ShuttingDown => "Shutting down",
            PluginRuntimeState::Stopped => "Stopped",
        };
        let state_color = match plugin.state {
            PluginRuntimeState::Enabled => theme.settings_accent,
            PluginRuntimeState::Initializing
            | PluginRuntimeState::Enabling
            | PluginRuntimeState::Disabling
            | PluginRuntimeState::Disabled
            | PluginRuntimeState::ShuttingDown
            | PluginRuntimeState::Stopped => theme.settings_muted,
            PluginRuntimeState::Failed => theme.settings_destructive,
        };
        let author = plugin.author.unwrap_or_else(|| "Unknown author".to_owned());
        let description = plugin
            .description
            .unwrap_or_else(|| "No description provided".to_owned());
        let error = plugin.error.clone();
        let view_plugin_id = plugin_id.clone();
        let enabled_plugin_id = plugin_id.clone();

        let mut left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.settings_text)
                            .child(plugin.name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.settings_muted)
                            .child(plugin.version),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.settings_muted)
                    .child(format!("{author} — {description}")),
            );
        if let Some(error) = error {
            left = left.child(
                div()
                    .mt_1()
                    .text_xs()
                    .text_color(theme.settings_destructive)
                    .child(error),
            );
        }

        div()
            .w_full()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.settings_border)
            .flex()
            .items_center()
            .gap_4()
            .child(left)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_xs().text_color(state_color).child(state_label))
                    .child(
                        div()
                            .id(format!("plugin-view-{plugin_id}"))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.settings_border)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                Self::create_plugin_view(&view_plugin_id, this, cx);
                            }))
                            .child("View"),
                    )
                    .child(toggle(&toggle_id, enabled, theme, {
                        let plugin_id = enabled_plugin_id;
                        let entity = cx.entity();
                        move |_, _, app_cx| {
                            let should_enable = !enabled;
                            entity.update(app_cx, |this, cx| {
                                Self::set_enabled(&plugin_id, should_enable, this, cx);
                            });
                        }
                    })),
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
            .pb_4()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .child(
                div()
                    .w_full()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.settings_border)
                    .bg(theme.settings_control_bg)
                    .children(if plugins.is_empty() {
                        vec![
                            div()
                                .w_full()
                                .px_4()
                                .py_5()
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

        if let Some((plugin_id, view)) = &self.plugin_view {
            content = content.child(
                div()
                    .mt_4()
                    .w_full()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.settings_border)
                    .bg(theme.settings_control_bg)
                    .child(
                        div()
                            .px_4()
                            .py_2()
                            .text_sm()
                            .text_color(theme.settings_text)
                            .child(format!("View from {plugin_id}")),
                    )
                    .child(view.clone()),
            );
        } else if let Some(notice) = &self.view_notice {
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
