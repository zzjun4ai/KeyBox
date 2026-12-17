use crate::appearance::{Appearance, Density, Palette, ThemePreference};
use crate::i18n::{t, Language};
use crate::ui::common::*;
use gpui_kit::assets::IconName;
use gpui_kit::*;

pub enum AppearanceEvent {
    Changed(Appearance),
    Close,
}

impl EventEmitter<AppearanceEvent> for AppearanceModal {}

pub struct AppearanceModal {
    value: Appearance,
    palette: Palette,
}

impl AppearanceModal {
    pub fn new(value: Appearance, palette: Palette) -> Self {
        Self { value, palette }
    }

    pub fn sync_style(&mut self, value: Appearance, palette: Palette) {
        self.value = value;
        self.palette = palette;
    }

    fn option_pill(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        leading_icon: Option<IconName>,
        selected: bool,
        palette: Palette,
    ) -> Stateful<Div> {
        let mut el = div()
            .id(id)
            .flex_1()
            .h(px(38.0))
            .px(px(12.0))
            .rounded(px(9.0))
            .border_1()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .cursor_pointer()
            .text_size(px(13.5));

        if selected {
            el = el
                .bg(rgb(palette.selection))
                .border_color(rgb(palette.accent))
                .text_color(rgb(palette.selection_ink))
                .font_weight(FontWeight::BOLD);
        } else {
            el = el
                .bg(rgb(palette.surface))
                .border_color(rgb(palette.line))
                .text_color(rgb(palette.ink))
                .hover(move |s| s.bg(rgb(palette.hover)));
        }

        if let Some(ic) = leading_icon {
            let color = if selected {
                palette.selection_ink
            } else {
                palette.muted
            };
            el = el.child(icon(ic, 15.0, color));
        }

        el.child(label.into())
    }
}

impl Render for AppearanceModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let lang = self.value.language;
        let current = self.value;

        div()
            .w(px(460.0))
            .max_w_full()
            .rounded(px(16.0))
            .bg(rgb(p.surface))
            .border_1()
            .border_color(rgb(p.line))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(20.0))
                    .py(px(14.0))
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(t(lang, "外观设置")),
                    )
                    .child(
                        icon_button("app-close", IconName::X, p.muted, false, p).on_click(
                            cx.listener(|_, _, _, cx| {
                                cx.emit(AppearanceEvent::Close);
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(18.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(field_label(t(lang, "界面语言"), p))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(
                                        Self::option_pill(
                                            "lang-zh",
                                            "简体中文",
                                            None,
                                            current.language == Language::ZhCn,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.language = Language::ZhCn;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    )
                                    .child(
                                        Self::option_pill(
                                            "lang-en",
                                            "English",
                                            None,
                                            current.language == Language::En,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.language = Language::En;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(field_label(t(lang, "主题"), p))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(
                                        Self::option_pill(
                                            "theme-light",
                                            t(lang, "浅色"),
                                            Some(IconName::Sun),
                                            current.theme == ThemePreference::Light,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.theme = ThemePreference::Light;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    )
                                    .child(
                                        Self::option_pill(
                                            "theme-dark",
                                            t(lang, "深色"),
                                            Some(IconName::Moon),
                                            current.theme == ThemePreference::Dark,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.theme = ThemePreference::Dark;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    )
                                    .child(
                                        Self::option_pill(
                                            "theme-system",
                                            t(lang, "跟随系统"),
                                            Some(IconName::Monitor),
                                            current.theme == ThemePreference::System,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.theme = ThemePreference::System;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(field_label(t(lang, "列表密度"), p))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(
                                        Self::option_pill(
                                            "density-comfortable",
                                            t(lang, "舒适"),
                                            None,
                                            current.density == Density::Comfortable,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.density = Density::Comfortable;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    )
                                    .child(
                                        Self::option_pill(
                                            "density-compact",
                                            t(lang, "紧凑"),
                                            None,
                                            current.density == Density::Compact,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.value.density = Density::Compact;
                                                cx.emit(AppearanceEvent::Changed(this.value));
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .px(px(20.0))
                    .py(px(14.0))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .child(
                        primary_button("app-done", t(lang, "完成"), None, false, p).on_click(
                            cx.listener(|_, _, _, cx| {
                                cx.emit(AppearanceEvent::Close);
                            }),
                        ),
                    ),
            )
    }
}
