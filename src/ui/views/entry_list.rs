use crate::i18n::{t, t_args};
use crate::model::Kind;
use crate::store::Summary;
use crate::ui::common::{icon, tile};
use crate::ui::KeyBoxApp;
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use uuid::Uuid;

/// 渲染条目列表视图（使用稳定 Uuid 作为 ElementId 以命中 gpui-fast 增量布局缓存）
pub fn render_entry_list(
    app: &KeyBoxApp,
    visible: &[Summary],
    active_id: Option<Uuid>,
    cx: &mut Context<KeyBoxApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    let surface = theme.secondary;
    let border = theme.border;
    let ink = theme.foreground;
    let muted = theme.muted_foreground;
    let selection = theme.list_active;
    let selection_ink = theme.accent_foreground;
    let hover = theme.list_hover;

    let lang = app.appearance.language;
    let query_empty = app.search_input.read(cx).value().trim().is_empty();
    let row_h = app.appearance.row_height();
    let row_pad = app.appearance.row_padding();
    let tile_sz = app.appearance.tile_size();

    let mut list = div()
        .id("entry-list-scroll")
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(8.0))
        .pb(px(8.0))
        .flex()
        .flex_col()
        .gap(px(2.0));

    if visible.is_empty() {
        list = list.child(
            div()
                .px(px(8.0))
                .py(px(12.0))
                .text_size(px(13.0))
                .text_color(muted)
                .child(if query_empty {
                    t(lang, "这里还没有条目")
                } else {
                    t(lang, "没有匹配的条目")
                }),
        );
    } else {
        for item in visible {
            let id = item.id;
            let selected = active_id == Some(id);
            let subtitle = if item.subtitle.is_empty() {
                t(lang, Kind::from_str(&item.kind).label())
            } else {
                item.subtitle.clone()
            };

            // 使用稳定业务 ID（Uuid 低 64 位）而非循环索引，最大化 gpui-fast 布局缓存命中
            let stable_key = id.as_u128() as u64;
            let mut row = div()
                .id(("entry-row", stable_key))
                .w_full()
                .min_h(px(row_h))
                .px(px(8.0))
                .py(px(row_pad))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .cursor_pointer();

            if selected {
                row = row.bg(selection).text_color(selection_ink);
            } else {
                row = row
                    .border_b_1()
                    .border_color(border)
                    .text_color(ink)
                    .hover(move |s| s.bg(hover));
            }

            row = row
                .child(tile(&item.kind, &item.title, item.icon.as_deref(), tile_sz, false))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(13.0))
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if selected { selection_ink } else { muted })
                                .truncate()
                                .child(subtitle),
                        ),
                )
                .when(item.favorite, |el| {
                    el.child(icon(IconName::StarFill, 14.0, 0xd4940a))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.record_activity();
                    this.selected_id = Some(id);
                    this.refresh_detail_if_needed(cx);
                    cx.notify();
                }));

            list = list.child(row);
        }
    }

    div()
        .w(px(280.0))
        .flex_shrink_0()
        .h_full()
        .bg(surface)
        .border_r_1()
        .border_color(border)
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(16.0))
                .pt(px(12.0))
                .pb(px(8.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink)
                        .child(t(lang, app.filter.label())),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(t_args(
                            lang,
                            "共 {count} 条",
                            &[("count", visible.len().to_string())],
                        )),
                ),
        )
        .child(list)
}
