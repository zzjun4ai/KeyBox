use crate::appearance::Palette;
use crate::i18n::{t, Language};
use crate::store::Store;
use crate::ui::common::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

pub enum GeneratorEvent {
    Close,
    Notify(String),
}

impl EventEmitter<GeneratorEvent> for GeneratorModal {}

pub struct GeneratorModal {
    store: Arc<Store>,
    length_input: Entity<InputState>,
    symbols: bool,
    value: String,
    error: String,
    language: Language,
    palette: Palette,
    _sub: Subscription,
}

impl GeneratorModal {
    pub fn new(
        store: Arc<Store>,
        language: Language,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let length_input = cx.new(|cx| InputState::new(window, cx).default_value("24"));
        let sub = cx.subscribe_in(&length_input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.generate(cx);
            }
        });
        let initial_value = store.generate_password(24, true).unwrap_or_default();
        Self {
            store,
            length_input,
            symbols: true,
            value: initial_value,
            error: String::new(),
            language,
            palette,
            _sub: sub,
        }
    }

    pub fn sync_style(&mut self, language: Language, palette: Palette) {
        self.language = language;
        self.palette = palette;
    }

    fn parsed_length(&self, cx: &App) -> Result<usize, String> {
        let raw = self.length_input.read(cx).value();
        raw.trim()
            .parse::<usize>()
            .map_err(|_| "长度需要在 12 至 128 之间".to_owned())
    }

    fn adjust_length(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.parsed_length(cx).unwrap_or(24) as isize;
        let next = (current + delta).clamp(12, 128);
        self.length_input
            .update(cx, |s, cx| s.set_value(next.to_string(), window, cx));
        self.generate(cx);
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        match self
            .parsed_length(cx)
            .and_then(|len| self.store.generate_password(len, self.symbols))
        {
            Ok(pwd) => {
                self.value = pwd;
                self.error.clear();
            }
            Err(err) => {
                self.error = err;
            }
        }
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if self.value.is_empty() {
            return;
        }
        match self.store.copy_value(self.value.clone(), true) {
            Ok(()) => {
                self.error.clear();
                cx.emit(GeneratorEvent::Notify(
                    "已复制，30 秒后尝试清除剪贴板".into(),
                ));
            }
            Err(err) => {
                self.error = err;
                cx.notify();
            }
        }
    }
}

impl Render for GeneratorModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let lang = self.language;

        div()
            .w(px(440.0))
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
                            .child(t(lang, "密码生成器")),
                    )
                    .child(
                        icon_button("gen-close", IconName::X, p.muted, false, p).on_click(
                            cx.listener(|_, _, _, cx| {
                                cx.emit(GeneratorEvent::Close);
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(field_label(t(lang, "长度"), p))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        secondary_button("gen-dec", "-", None, false, p)
                                            .w(px(38.0))
                                            .px(px(0.0))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_length(-2, window, cx);
                                            })),
                                    )
                                    .child(div().flex_1().child(Input::new(&self.length_input)))
                                    .child(
                                        secondary_button("gen-inc", "+", None, false, p)
                                            .w(px(38.0))
                                            .px(px(0.0))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.adjust_length(2, window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        Checkbox::new("gen-symbols")
                            .label(t(lang, "包含特殊字符"))
                            .checked(self.symbols)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.symbols = *checked;
                                this.generate(cx);
                            })),
                    )
                    .when(!self.value.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(12.0))
                                .rounded(px(9.0))
                                .bg(rgb(p.canvas))
                                .border_1()
                                .border_color(rgb(p.line))
                                .font_family("Consolas")
                                .text_size(px(15.0))
                                .text_color(rgb(p.ink))
                                .child(self.value.clone()),
                        )
                    })
                    .when(!self.error.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(p.danger))
                                .child(t(lang, &self.error)),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .px(px(20.0))
                    .py(px(14.0))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .child(
                        secondary_button(
                            "gen-copy",
                            t(lang, "复制"),
                            Some(IconName::Clipboard),
                            self.value.is_empty(),
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.copy(cx);
                        })),
                    )
                    .child(
                        primary_button(
                            "gen-run",
                            t(lang, "生成密码"),
                            Some(IconName::KeyRound),
                            false,
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.generate(cx);
                        })),
                    ),
            )
    }
}
