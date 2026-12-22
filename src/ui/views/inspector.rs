use crate::appearance::Palette;
use crate::i18n::{t, t_args};
use crate::model::Kind;
use crate::ui::common::{icon, icon_button, primary_button, secondary_button, text_button, tile};
use crate::ui::{format_timestamp, KeyBoxApp, Overlay};
use crate::vault::Entry;
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use uuid::Uuid;

/// 渲染条目详情检视器（拆分为空状态、标题区、字段卡片与底部操作栏，遵循扁平化规范）
pub fn render_inspector(
    app: &KeyBoxApp,
    active_id: Option<Uuid>,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> impl IntoElement {
    let bg = cx.theme().background;
    let muted = cx.theme().muted_foreground;
    let container = div()
        .id("inspector-scroll")
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .bg(bg)
        .overflow_y_scroll();

    let Some(entry) = app.detail.as_ref().filter(|e| Some(e.id) == active_id) else {
        return container.child(render_empty_inspector(app, active_id, palette, cx));
    };

    let (fields_card, row_count) = render_fields_card(app, entry, palette, cx);
    let updated_str = format_timestamp(entry.updated_at);
    let entry_for_del = entry.clone();
    let lang = app.appearance.language;

    let content = div()
        .max_w(px(720.0))
        .w_full()
        .mx_auto()
        .p(px(24.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(render_inspector_header(app, entry, palette, cx))
        .when(row_count > 0, |el| el.child(fields_card))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(t_args(lang, "最近修改 {date}", &[("date", updated_str)])),
                )
                .child(
                    text_button(
                        "detail-remove",
                        t(lang, "删除条目"),
                        Some(IconName::Trash),
                        palette.danger,
                        false,
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.record_activity();
                        this.overlay = Some(Overlay::Remove {
                            entry: entry_for_del.clone(),
                            deleting: false,
                            error: String::new(),
                        });
                        cx.notify();
                    })),
                ),
        );

    container.child(content)
}

fn render_empty_inspector(
    app: &KeyBoxApp,
    active_id: Option<Uuid>,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> AnyElement {
    let theme = cx.theme();
    let lang = app.appearance.language;
    let query_empty = app.search_input.read(cx).value().trim().is_empty();
    let total_entries = app.entries.as_ref().map_or(0, Vec::len);

    if active_id.is_some() {
        let msg = if app.detail_error.is_empty() {
            t(lang, "正在读取条目…")
        } else {
            t(lang, &app.detail_error)
        };
        let color = if app.detail_error.is_empty() {
            theme.muted_foreground
        } else {
            theme.danger
        };
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(div().text_color(color).child(msg))
            .into_any_element();
    }

    let empty_icon = if !query_empty {
        IconName::Search
    } else {
        IconName::KeyRound
    };
    let heading = if !query_empty {
        t(lang, "未找到条目")
    } else if total_entries > 0 {
        t(lang, "暂无条目")
    } else {
        t(lang, "你的保险库已就绪")
    };
    let sub = if !query_empty {
        t(lang, "试试条目名称、账号或标签。")
    } else if total_entries > 0 {
        t(lang, "选择其他分类或添加新条目。")
    } else {
        t(lang, "添加第一条记录，将登录信息和密钥保存在这里。")
    };

    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(32.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .size(px(48.0))
                        .rounded(px(8.0))
                        .bg(theme.secondary)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(empty_icon, 24.0, palette.accent_text)),
                )
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child(heading),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.muted_foreground)
                        .child(sub),
                )
                .when(query_empty, |el| {
                    el.child(
                        primary_button(
                            "empty-add",
                            t(lang, "新建条目"),
                            Some(IconName::Plus),
                            false,
                            palette,
                        )
                        .mt(px(8.0))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.record_activity();
                            this.open_new_entry(window, cx);
                        })),
                    )
                }),
        )
        .into_any_element()
}

fn render_inspector_header(
    app: &KeyBoxApp,
    entry: &Entry,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> impl IntoElement {
    let theme = cx.theme();
    let lang = app.appearance.language;
    let kind = Kind::from_str(&entry.kind);
    let detail_icon = crate::icons::resolve_entry_icon(entry);
    let title_to_copy = entry.title.clone();
    let entry_for_fav = entry.clone();
    let entry_for_edit = entry.clone();

    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .child(tile(
            &entry.kind,
            &entry.title,
            detail_icon.as_deref(),
            52.0,
            true,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.foreground)
                                .truncate()
                                .child(entry.title.clone()),
                        )
                        .child(
                            icon_button(
                                "copy-title",
                                IconName::Clipboard,
                                palette.muted,
                                false,
                                palette,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.record_activity();
                                this.copy_field(title_to_copy.clone(), false, window, cx);
                            })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme.muted_foreground)
                        .child(t(lang, kind.label())),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    icon_button(
                        "detail-fav",
                        if entry.favorite {
                            IconName::StarFill
                        } else {
                            IconName::Star
                        },
                        if entry.favorite {
                            0xd4940a
                        } else {
                            palette.muted
                        },
                        false,
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.record_activity();
                        this.toggle_favorite(entry_for_fav.clone(), window, cx);
                    })),
                )
                .child(
                    secondary_button(
                        "detail-edit",
                        t(lang, "编辑"),
                        Some(IconName::Pencil),
                        false,
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.record_activity();
                        this.open_editor(entry_for_edit.clone(), false, window, cx);
                    })),
                ),
        )
}

fn render_fields_card(
    app: &KeyBoxApp,
    entry: &Entry,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> (Div, usize) {
    let theme = cx.theme();
    let surface = theme.secondary;
    let border = theme.border;
    let ink = theme.foreground;
    let muted = theme.muted_foreground;
    let lang = app.appearance.language;
    let kind = Kind::from_str(&entry.kind);
    let default_fields = kind.default_fields();

    let mut card = div()
        .w_full()
        .rounded(px(8.0))
        .bg(surface)
        .border_1()
        .border_color(border)
        .flex()
        .flex_col();

    let mut row_count = 0usize;
    for (index, field) in entry.fields.iter().enumerate() {
        if field.value.is_empty() {
            continue;
        }
        let shown = !field.secret || app.revealed_fields.contains(&index);
        let display_label = if default_fields
            .get(index)
            .is_some_and(|(lbl, _)| *lbl == field.label)
        {
            t(lang, &field.label)
        } else {
            field.label.clone()
        };
        let display_val = if shown {
            field.value.clone()
        } else {
            "••••••••••••".to_owned()
        };
        let val_to_copy = field.value.clone();
        let is_secret = field.secret;

        let mut row = div()
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .flex_col()
            .gap(px(4.0));
        if row_count > 0 {
            row = row.border_t_1().border_color(border);
        }
        row_count += 1;

        row = row
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(display_label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(14.0))
                            .text_color(ink)
                            .when(!shown, |el| el.font_family("Consolas"))
                            .child(display_val),
                    )
                    .when(is_secret, |el| {
                        el.child(
                            icon_button(
                                ("reveal-field", index as u64),
                                if shown {
                                    IconName::EyeOff
                                } else {
                                    IconName::Eye
                                },
                                palette.muted,
                                false,
                                palette,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.record_activity();
                                if this.revealed_fields.contains(&index) {
                                    this.revealed_fields.remove(&index);
                                } else {
                                    this.revealed_fields.insert(index);
                                }
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        icon_button(
                            ("copy-field", index as u64),
                            IconName::Clipboard,
                            palette.muted,
                            false,
                            palette,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.record_activity();
                            this.copy_field(val_to_copy.clone(), is_secret, window, cx);
                        })),
                    ),
            );
        card = card.child(row);
    }

    if let Some(totp_row) = render_totp_row(app, entry, row_count > 0, palette, cx) {
        row_count += 1;
        card = card.child(totp_row);
    }

    if let Some(tags_row) = render_tags_row(app, entry, row_count > 0, palette, cx) {
        row_count += 1;
        card = card.child(tags_row);
    }

    if let Some(notes_row) = render_notes_row(app, entry, row_count > 0, palette, cx) {
        row_count += 1;
        card = card.child(notes_row);
    }

    (card, row_count)
}

fn render_totp_row(
    app: &KeyBoxApp,
    entry: &Entry,
    with_border: bool,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> Option<Div> {
    let has_otp = entry
        .fields
        .iter()
        .any(|f| f.label == "TOTP 密钥" && !f.value.is_empty());
    if !has_otp {
        return None;
    }
    let theme = cx.theme();
    let lang = app.appearance.language;
    let period = app.clock_secs / 30;
    let remaining = 30 - (app.clock_secs % 30);
    let valid_code = app
        .otp_code
        .as_ref()
        .filter(|(p_id, _)| *p_id == period)
        .map(|(_, c)| c.clone());
    let otp_text = if !app.otp_error.is_empty() {
        t(lang, &app.otp_error)
    } else {
        valid_code.clone().unwrap_or_else(|| "······".to_owned())
    };
    let otp_copy = valid_code;

    let mut row = div()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0));
    if with_border {
        row = row.border_t_1().border_color(theme.border);
    }
    Some(
        row.child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t(lang, "动态验证码")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .font_family("Consolas")
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if !app.otp_error.is_empty() {
                            palette.danger
                        } else {
                            palette.accent_text
                        }))
                        .child(otp_text),
                )
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child(t_args(
                            lang,
                            "{seconds} 秒",
                            &[("seconds", remaining.to_string())],
                        )),
                )
                .child(
                    icon_button(
                        "copy-totp",
                        IconName::Clipboard,
                        palette.muted,
                        otp_copy.is_none(),
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(code) = &otp_copy {
                            this.record_activity();
                            this.copy_field(code.clone(), true, window, cx);
                        }
                    })),
                ),
        ),
    )
}

fn render_tags_row(
    app: &KeyBoxApp,
    entry: &Entry,
    with_border: bool,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> Option<Div> {
    if entry.tags.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let tag_bg = theme.muted;
    let hover = theme.list_hover;
    let ink = theme.foreground;
    let lang = app.appearance.language;
    let tags_joined = entry.tags.join(", ");

    let mut tags_wrap = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_wrap()
        .gap(px(4.0))
        .pt(px(2.0));
    for tag in &entry.tags {
        let tag_to_copy = tag.clone();
        tags_wrap = tags_wrap.child(
            div()
                .id(SharedString::from(format!("copy-tag-{tag}")))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .bg(tag_bg)
                .text_size(px(12.0))
                .text_color(ink)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(tag.clone())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.record_activity();
                    this.copy_field(tag_to_copy.clone(), false, window, cx);
                })),
        );
    }

    let mut row = div()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0));
    if with_border {
        row = row.border_t_1().border_color(theme.border);
    }
    Some(
        row.child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t(lang, "标签")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(tags_wrap)
                .child(
                    icon_button("copy-tags", IconName::Clipboard, palette.muted, false, palette)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.record_activity();
                            this.copy_field(tags_joined.clone(), false, window, cx);
                        })),
                ),
        ),
    )
}

fn render_notes_row(
    app: &KeyBoxApp,
    entry: &Entry,
    with_border: bool,
    palette: Palette,
    cx: &mut Context<KeyBoxApp>,
) -> Option<Div> {
    if entry.notes.is_empty() {
        return None;
    }
    let theme = cx.theme();
    let lang = app.appearance.language;
    let notes_to_copy = entry.notes.clone();

    let mut row = div()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0));
    if with_border {
        row = row.border_t_1().border_color(theme.border);
    }
    Some(
        row.child(
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(t(lang, "备注")),
        )
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(14.0))
                        .text_color(theme.foreground)
                        .child(entry.notes.clone()),
                )
                .child(
                    icon_button(
                        "copy-notes",
                        IconName::Clipboard,
                        palette.muted,
                        false,
                        palette,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.record_activity();
                        this.copy_field(notes_to_copy.clone(), false, window, cx);
                    })),
                ),
        ),
    )
}
