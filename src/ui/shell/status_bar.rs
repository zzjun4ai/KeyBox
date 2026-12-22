use crate::i18n::{t, t_args};
use crate::ui::common::themed_icon;
use crate::ui::KeyBoxApp;
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// 统一 24px 底部状态栏（对齐 zzjun4ai-flat 规范：左 WebDAV 徽章 + 更新提示，右条目统计 + 版本号）
pub fn render_status_bar(app: &KeyBoxApp, cx: &mut Context<KeyBoxApp>) -> impl IntoElement {
    let theme = cx.theme();
    let bg = theme.title_bar;
    let border = theme.title_bar_border;
    let muted = theme.muted_foreground;
    let hover = theme.list_hover;
    let primary = theme.primary;
    let danger = theme.danger;

    let lang = app.appearance.language;
    let is_unlocked = app.entries.is_some();
    let total_entries = app.entries.as_ref().map_or(0, Vec::len);

    let (sync_text, sync_color) = if app.auto_sync_busy {
        (t(lang, "正在同步…"), primary)
    } else if app.auto_sync_status.failed {
        (t(lang, "WebDAV 同步失败"), danger)
    } else if !app.sync_label.is_empty() {
        (t(lang, "WebDAV 已同步"), muted)
    } else {
        (t(lang, "本地模式"), muted)
    };

    let update_badge = app.available_update_tag.clone();

    div()
        .id("status-bar")
        .h(px(24.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .bg(bg)
        .border_t_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(11.0))
        .text_color(muted)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .when(is_unlocked, |el| {
                    el.child(
                        div()
                            .id("status-webdav-badge")
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .cursor_pointer()
                            .text_color(sync_color)
                            .hover(move |s| s.bg(hover))
                            .child(themed_icon(IconName::Cloud, 12.0, sync_color))
                            .child(sync_text)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.record_activity();
                                this.open_sync(window, cx);
                            })),
                    )
                })
                .child(
                    div()
                        .id("status-update-badge")
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .cursor_pointer()
                        .text_color(if update_badge.is_some() {
                            primary
                        } else {
                            muted
                        })
                        .hover(move |s| s.bg(hover))
                        .when(update_badge.is_some(), |el| {
                            el.child(div().size(px(6.0)).rounded_full().bg(primary))
                        })
                        .child(match &update_badge {
                            Some(tag) => format!("更新可用 {tag}"),
                            None => t(lang, "检查更新"),
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.record_activity();
                            this.open_updater(window, cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .when(is_unlocked, |el| {
                    el.child(t_args(
                        lang,
                        "共 {count} 条",
                        &[("count", total_entries.to_string())],
                    ))
                })
                .when(app.is_portable, |el| {
                    el.child(
                        div()
                            .px(px(4.0))
                            .rounded(px(4.0))
                            .bg(theme.muted)
                            .text_color(muted)
                            .child("Portable"),
                    )
                })
                .child(
                    div()
                        .font_family("Consolas")
                        .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                ),
        )
}
