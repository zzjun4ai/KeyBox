use crate::appearance::Palette;
use crate::i18n::{t, t_args};
use crate::model::{Filter, KIND_LIST};
use crate::ui::common::{icon, kbd_badge, kind_icon, secondary_button, themed_icon};
use crate::ui::KeyBoxApp;
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// 渲染扁平化侧栏导航（整行 6px 圆角填充选中态，无左侧竖条）
pub fn render_sidebar(
    app: &KeyBoxApp,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    let sidebar_bg = theme.sidebar;
    let sidebar_border = theme.sidebar_border;
    let active_bg = theme.list_active;
    let active_fg = theme.accent_foreground;
    let hover_bg = theme.list_hover;
    let ink = theme.foreground;
    let muted = theme.muted_foreground;

    let lang = app.appearance.language;
    let entries = app.entries.as_deref().unwrap_or(&[]);
    let nav_h = app.appearance.nav_height();

    let count_for = |f: Filter| -> usize {
        entries
            .iter()
            .filter(|item| f.matches(&item.kind, item.favorite))
            .count()
    };

    let make_nav = |id: &str, filter: Filter, ic: IconName, label: String, count: usize| {
        let active = app.filter == filter;
        let mut row = div()
            .id(SharedString::from(id.to_owned()))
            .w_full()
            .h(px(nav_h))
            .px(px(8.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .text_size(px(13.0));

        if active {
            row = row
                .bg(active_bg)
                .text_color(active_fg)
                .font_weight(FontWeight::SEMIBOLD);
        } else {
            row = row
                .text_color(ink)
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| s.bg(hover_bg));
        }

        let ic_color = if active { active_fg } else { muted };
        row.child(themed_icon(ic, 15.0, ic_color))
            .child(div().flex_1().truncate().child(label))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(if active { active_fg } else { muted })
                    .child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.record_activity();
                this.filter = filter;
                this.selected_id = None;
                this.refresh_detail_if_needed(cx);
                cx.notify();
            }))
    };

    let mut nav = div()
        .id("sidebar-nav")
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(4.0))
                .mb(px(4.0))
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .child(themed_icon(IconName::Database, 14.0, ink))
                .child(t(lang, "保险库")),
        )
        .child(make_nav(
            "nav-all",
            Filter::All,
            IconName::LayoutGrid,
            t(lang, "全部条目"),
            count_for(Filter::All),
        ))
        .child(make_nav(
            "nav-fav",
            Filter::Favorites,
            IconName::Star,
            t(lang, "收藏"),
            count_for(Filter::Favorites),
        ))
        .child(
            div()
                .mt(px(8.0))
                .mb(px(4.0))
                .mx(px(8.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(sidebar_border)
                .text_size(px(11.0))
                .text_color(muted)
                .child(t(lang, "分类")),
        );

    for kind in KIND_LIST {
        nav = nav.child(make_nav(
            &format!("nav-kind-{}", kind.as_str()),
            Filter::Kind(kind),
            kind_icon(kind),
            t(lang, kind.label()),
            count_for(Filter::Kind(kind)),
        ));
    }

    let bottom = render_sidebar_bottom(app, palette, nav_h, cx);

    div()
        .w(px(200.0))
        .flex_shrink_0()
        .h_full()
        .bg(sidebar_bg)
        .border_r_1()
        .border_color(sidebar_border)
        .p(px(8.0))
        .flex()
        .flex_col()
        .child(nav)
        .child(bottom)
}

fn render_sidebar_bottom(
    app: &KeyBoxApp,
    palette: Palette,
    nav_h: f32,
    cx: &mut Context<KeyBoxApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    let hover_bg = theme.list_hover;
    let border = theme.sidebar_border;
    let ink = theme.foreground;
    let muted = theme.muted_foreground;
    let primary = theme.primary;
    let lang = app.appearance.language;

    let make_bottom_btn = |id: &str, ic: IconName, label: String, trailing: Option<AnyElement>| {
        let mut el = div()
            .id(SharedString::from(id.to_owned()))
            .w_full()
            .h(px(nav_h))
            .px(px(8.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .text_size(px(13.0))
            .text_color(ink)
            .hover(move |s| s.bg(hover_bg))
            .child(themed_icon(ic, 15.0, muted))
            .child(div().flex_1().truncate().child(label));
        if let Some(tr) = trailing {
            el = el.child(tr);
        }
        el
    };

    let sync_dot = if !app.sync_label.is_empty() {
        Some(
            div()
                .size(px(6.0))
                .rounded_full()
                .bg(primary)
                .into_any_element(),
        )
    } else {
        None
    };

    let mut bottom = div()
        .pt(px(8.0))
        .border_t_1()
        .border_color(border)
        .flex()
        .flex_col()
        .gap(px(2.0));

    if !app.auto_sync_status.message.is_empty() && app.auto_sync_status.failed {
        let text = t_args(
            lang,
            &app.auto_sync_status.message,
            &[("reason", t(lang, &app.auto_sync_status.reason))],
        );
        bottom = bottom.child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(palette.danger))
                        .child(text),
                )
                .child(
                    secondary_button(
                        "retry-auto-sync",
                        t(lang, "重试自动同步"),
                        None,
                        app.auto_sync_busy,
                        palette,
                    )
                    .h(px(28.0))
                    .text_size(px(12.0))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if !this.auto_sync_busy {
                            this.trigger_auto_sync(true, window, cx);
                        }
                    })),
                ),
        );
    }

    bottom
        .child(
            make_bottom_btn(
                "nav-generator",
                IconName::KeyRound,
                t(lang, "密码生成器"),
                None,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.record_activity();
                this.open_generator(window, cx);
            })),
        )
        .child(
            make_bottom_btn(
                "nav-sync",
                IconName::Cloud,
                t(lang, "WebDAV 同步"),
                sync_dot,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.record_activity();
                this.open_sync(window, cx);
            })),
        )
        .child(
            make_bottom_btn(
                "nav-appearance",
                IconName::Settings2,
                t(lang, "外观设置"),
                None,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.record_activity();
                this.open_appearance(window, cx);
            })),
        )
        .child(
            make_bottom_btn(
                "nav-lock",
                IconName::LockKeyhole,
                t(lang, "锁定"),
                Some(kbd_badge("Ctrl L", palette).into_any_element()),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.lock_vault(window, cx);
            })),
        )
        .when(!app.sync_label.is_empty(), |el| {
            let _ = icon(IconName::Cloud, 12.0, palette.muted);
            el
        })
}
