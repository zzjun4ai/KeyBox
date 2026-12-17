use crate::appearance::Palette;
use crate::i18n::{t, Language};
use crate::store::{Store, Summary};
use crate::ui::common::*;
use crate::vault::Dav;
use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

pub enum UnlockEvent {
    Opened(Vec<Summary>),
    OpenAppearance,
}

impl EventEmitter<UnlockEvent> for UnlockView {}

pub struct UnlockView {
    store: Arc<Store>,
    exists: bool,
    restore: bool,
    folder: bool,
    legacy_open: bool,
    busy: bool,
    error: String,
    language: Language,
    palette: Palette,
    password_input: Entity<InputState>,
    confirm_input: Entity<InputState>,
    dav_url_input: Entity<InputState>,
    dav_user_input: Entity<InputState>,
    dav_pass_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl UnlockView {
    pub fn new(
        store: Arc<Store>,
        exists: bool,
        language: Language,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let password_input = cx.new(|cx| InputState::new(window, cx).masked(true));
        let confirm_input = cx.new(|cx| InputState::new(window, cx).masked(true));
        let dav_url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://example.com/dav/KeyBox/"));
        let dav_user_input = cx.new(|cx| InputState::new(window, cx));
        let dav_pass_input = cx.new(|cx| InputState::new(window, cx).masked(true));

        let sub1 = cx.subscribe_in(
            &password_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
            },
        );
        let sub2 = cx.subscribe_in(
            &confirm_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
            },
        );

        password_input.update(cx, |s, cx| s.focus(window, cx));

        Self {
            store,
            exists,
            restore: false,
            folder: true,
            legacy_open: false,
            busy: false,
            error: String::new(),
            language,
            palette,
            password_input,
            confirm_input,
            dav_url_input,
            dav_user_input,
            dav_pass_input,
            _subscriptions: vec![sub1, sub2],
        }
    }

    pub fn sync_style(&mut self, language: Language, palette: Palette) {
        self.language = language;
        self.palette = palette;
    }

    pub fn set_exists(&mut self, exists: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.exists = exists;
        if exists {
            self.restore = false;
        }
        self.error.clear();
        self.password_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.confirm_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.password_input.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn change_mode(&mut self, restore: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.restore = restore;
        self.folder = true;
        self.legacy_open = false;
        self.error.clear();
        self.password_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.confirm_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.dav_url_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.dav_user_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.dav_pass_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        if restore {
            self.dav_url_input.update(cx, |s, cx| s.focus(window, cx));
        } else {
            self.password_input.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let password = self.password_input.read(cx).value().to_string();
        let confirm = self.confirm_input.read(cx).value().to_string();
        let create = !self.exists && !self.restore;
        let restore = self.restore;

        self.error.clear();
        if password.is_empty() {
            self.error = "主密码至少需要 6 个字符".into();
            cx.notify();
            return;
        }
        if create && password.chars().count() < 6 {
            self.error = "主密码至少需要 6 个字符".into();
            cx.notify();
            return;
        }
        if create && password != confirm {
            self.error = "两次输入的主密码不一致".into();
            cx.notify();
            return;
        }

        let dav = Dav {
            folder: self.folder,
            url: self.dav_url_input.read(cx).value().to_string(),
            username: self.dav_user_input.read(cx).value().to_string(),
            password: self.dav_pass_input.read(cx).value().to_string(),
        };

        self.busy = true;
        cx.notify();

        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if restore {
                        store.restore_dav(dav, password)
                    } else {
                        store.open_vault(password, create)
                    }
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.password_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                view.confirm_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                view.dav_pass_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                match result {
                    Ok(entries) => {
                        view.error.clear();
                        cx.emit(UnlockEvent::Opened(entries));
                    }
                    Err(err) => {
                        view.error = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for UnlockView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let lang = self.language;
        let create = !self.exists && !self.restore;
        let title_key = if self.restore {
            "从 WebDAV 恢复"
        } else if create {
            "创建保险库"
        } else {
            "解锁保险库"
        };
        let title = t(lang, title_key);
        let busy = self.busy;

        let mut form = div().flex().flex_col().gap(px(14.0)).w_full();

        if self.restore {
            let url_label = if self.folder {
                t(lang, "WebDAV 文件夹地址")
            } else {
                t(lang, "旧版保险库文件地址")
            };
            form = form
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(field_label(url_label, p))
                        .child(Input::new(&self.dav_url_input).disabled(busy)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("unlock-legacy-toggle")
                                .cursor_pointer()
                                .text_size(px(13.0))
                                .text_color(rgb(p.muted))
                                .child(format!(
                                    "{} {}",
                                    if self.legacy_open || !self.folder {
                                        "▾"
                                    } else {
                                        "▸"
                                    },
                                    t(lang, "旧版地址兼容")
                                ))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.legacy_open = !this.legacy_open;
                                    cx.notify();
                                })),
                        )
                        .when(self.legacy_open || !self.folder, |el| {
                            let use_legacy = !self.folder;
                            el.child(
                                Checkbox::new("unlock-legacy-checkbox")
                                    .label(t(lang, "使用旧版单文件地址"))
                                    .checked(use_legacy)
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                        this.folder = !*checked;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(field_label(t(lang, "用户名"), p))
                        .child(Input::new(&self.dav_user_input).disabled(busy)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(field_label(t(lang, "WebDAV 密码"), p))
                        .child(
                            Input::new(&self.dav_pass_input)
                                .mask_toggle()
                                .disabled(busy),
                        ),
                );
        }

        form = form.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(field_label(t(lang, "主密码"), p))
                .child(
                    Input::new(&self.password_input)
                        .id("master-password")
                        .mask_toggle()
                        .disabled(busy),
                ),
        );

        if create {
            form = form.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(t(lang, "确认主密码"), p))
                    .child(
                        Input::new(&self.confirm_input)
                            .id("confirm-password")
                            .mask_toggle()
                            .disabled(busy),
                    ),
            );
        }

        if !self.error.is_empty() {
            form = form.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.danger))
                    .child(t(lang, &self.error)),
            );
        }

        let submit_label = if busy {
            t(lang, "处理中…")
        } else {
            title.clone()
        };
        let submit_icon = if self.restore {
            IconName::ArrowDownToLine
        } else {
            IconName::LockKeyhole
        };

        form = form.child(
            primary_button("unlock-submit", submit_label, Some(submit_icon), busy, p)
                .w_full()
                .mt(px(4.0))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit(window, cx);
                })),
        );

        let mut panel = div()
            .w(px(416.0))
            .max_w_full()
            .p(px(34.0))
            .rounded(px(18.0))
            .bg(rgb(p.surface))
            .border_1()
            .border_color(rgb(p.line))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.0))
            .child(brand(false, p))
            .child(
                div()
                    .text_size(px(23.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(title),
            );

        if create {
            panel = panel.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.muted))
                    .text_center()
                    .child(t(lang, "主密码至少 6 个字符。请妥善保管，忘记后无法找回。")),
            );
        }

        panel = panel.child(form);

        if !self.exists {
            let toggle_label = if self.restore {
                t(lang, "返回创建")
            } else {
                t(lang, "从 WebDAV 恢复已有保险库")
            };
            let toggle_icon = if self.restore {
                IconName::ArrowLeft
            } else {
                IconName::ArrowDownToLine
            };
            panel = panel.child(
                text_button(
                    "unlock-mode-toggle",
                    toggle_label,
                    Some(toggle_icon),
                    p.accent_text,
                    busy,
                    p,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    if !this.busy {
                        let next = !this.restore;
                        this.change_mode(next, window, cx);
                    }
                })),
            );
        }

        panel = panel.child(
            text_button(
                "unlock-appearance",
                t(lang, "外观设置"),
                Some(IconName::Settings2),
                p.muted,
                busy,
                p,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.busy {
                    cx.emit(UnlockEvent::OpenAppearance);
                }
            })),
        );

        div()
            .id("unlock-scroll")
            .size_full()
            .bg(rgb(p.canvas))
            .overflow_y_scroll()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .child(panel)
    }
}

#[cfg(any(test, debug_assertions, feature = "native-acceptance"))]
impl UnlockView {
    pub(super) fn password_value(&self, cx: &App) -> String {
        self.password_input.read(cx).value().to_string()
    }
}
