use crate::appearance::Palette;
use crate::i18n::{t, Language};
use crate::store::{DavView, Resolution, Store, Summary, SyncResult};
use crate::ui::common::*;
use crate::vault::Dav;
use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

pub enum SyncEvent {
    Close,
    ReplaceEntries(Vec<Summary>),
    Synced(String),
    Configured,
}

impl EventEmitter<SyncEvent> for SyncModal {}

pub struct SyncModal {
    store: Arc<Store>,
    config: Option<DavView>,
    folder: bool,
    legacy_open: bool,
    auto_sync: bool,
    url_input: Entity<InputState>,
    user_input: Entity<InputState>,
    pass_input: Entity<InputState>,
    remote_pass_input: Entity<InputState>,
    connecting: bool,
    confirmed: bool,
    busy: bool,
    message: String,
    error: String,
    conflict: Option<SyncResult>,
    language: Language,
    palette: Palette,
    _subscriptions: Vec<Subscription>,
}

impl SyncModal {
    pub fn new(
        store: Arc<Store>,
        language: Language,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://example.com/dav/KeyBox/"));
        let user_input = cx.new(|cx| InputState::new(window, cx));
        let pass_input = cx.new(|cx| InputState::new(window, cx).masked(true));
        let remote_pass_input = cx.new(|cx| InputState::new(window, cx).masked(true));

        let sub_url = cx.subscribe_in(&url_input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.error.clear();
                this.message.clear();
                cx.notify();
            }
        });
        let sub_user = cx.subscribe_in(&user_input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.error.clear();
                this.message.clear();
                cx.notify();
            }
        });

        let sub_remote_password = cx.subscribe_in(
            &remote_pass_input,
            window,
            |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        );

        let mut modal = Self {
            store: store.clone(),
            config: None,
            folder: true,
            legacy_open: false,
            auto_sync: true,
            url_input,
            user_input,
            pass_input,
            remote_pass_input,
            connecting: false,
            confirmed: false,
            busy: true,
            message: String::new(),
            error: String::new(),
            conflict: None,
            language,
            palette,
            _subscriptions: vec![sub_url, sub_user, sub_remote_password],
        };

        modal.load_initial(window, cx);
        modal
    }

    pub fn sync_style(&mut self, language: Language, palette: Palette) {
        self.language = language;
        self.palette = palette;
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    fn load_initial(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.dav_config() })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(saved) => {
                        if let Some(cfg) = &saved {
                            view.folder = cfg.folder;
                            view.auto_sync = cfg.auto_sync;
                            view.url_input
                                .update(cx, |s, cx| s.set_value(cfg.url.clone(), window, cx));
                            view.user_input
                                .update(cx, |s, cx| s.set_value(cfg.username.clone(), window, cx));
                            view.pass_input
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        view.config = saved;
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

    fn current_dav(&self, cx: &App) -> Dav {
        Dav {
            folder: self.folder,
            url: self.url_input.read(cx).value().to_string(),
            username: self.user_input.read(cx).value().to_string(),
            password: self.pass_input.read(cx).value().to_string(),
        }
    }

    fn keep_password(&self, cx: &App) -> bool {
        let Some(cfg) = &self.config else {
            return false;
        };
        let url = self.url_input.read(cx).value();
        let user = self.user_input.read(cx).value();
        cfg.has_password
            && cfg.url.trim_end_matches('/') == url.trim().trim_end_matches('/')
            && cfg.username == user.as_ref()
            && cfg.folder == self.folder
    }

    fn save_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let dav = self.current_dav(cx);
        let keep = self.keep_password(cx);
        let auto_sync = self.auto_sync;
        let store = self.store.clone();
        self.busy = true;
        self.error.clear();
        self.message.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    store.save_dav_config(dav, keep, auto_sync)?;
                    store.dav_config()
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok(saved) => {
                        if let Some(cfg) = &saved {
                            view.url_input
                                .update(cx, |s, cx| s.set_value(cfg.url.clone(), window, cx));
                            view.user_input
                                .update(cx, |s, cx| s.set_value(cfg.username.clone(), window, cx));
                            view.pass_input
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        view.config = saved;
                        view.message = "同步设置已加密保存".into();
                        cx.emit(SyncEvent::Configured);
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

    fn test_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let dav = self.current_dav(cx);
        let keep = self.keep_password(cx);
        let store = self.store.clone();
        self.busy = true;
        self.error.clear();
        self.message.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.test_dav(dav, keep) })
                .await;
            let _ = this.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(msg) => view.message = msg,
                    Err(err) => view.error = err,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_now(
        &mut self,
        resolution: Option<Resolution>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let dav = self.current_dav(cx);
        let keep = self.keep_password(cx);
        let auto_sync = self.auto_sync;
        let store = self.store.clone();
        self.busy = true;
        self.error.clear();
        self.message.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    store.save_dav_config(dav.clone(), keep, auto_sync)?;
                    let sync_res = store.sync_dav(dav, keep, resolution)?;
                    let saved = store.dav_config().ok().flatten();
                    Ok::<(SyncResult, Option<DavView>), String>((sync_res, saved))
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                match result {
                    Ok((res, saved)) => {
                        cx.emit(SyncEvent::Configured);
                        if let Some(entries) = res.entries.clone() {
                            cx.emit(SyncEvent::ReplaceEntries(entries));
                        }
                        if res.conflict.is_some() {
                            view.conflict = Some(res);
                        } else {
                            view.conflict = None;
                            if let Some(cfg) = &saved {
                                view.url_input
                                    .update(cx, |s, cx| s.set_value(cfg.url.clone(), window, cx));
                                view.user_input.update(cx, |s, cx| {
                                    s.set_value(cfg.username.clone(), window, cx)
                                });
                                view.pass_input
                                    .update(cx, |s, cx| s.set_value("", window, cx));
                            }
                            view.config = saved;
                            view.message = res.message.clone();
                            cx.emit(SyncEvent::Synced(res.message));
                        }
                    }
                    Err(err) => {
                        view.error = err;
                        view.conflict = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connect_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let dav = self.current_dav(cx);
        let keep = self.keep_password(cx);
        let remote_password = self.remote_pass_input.read(cx).value().to_string();
        let auto_sync = self.auto_sync;
        let confirmed = self.confirmed;
        let store = self.store.clone();
        self.busy = true;
        self.error.clear();
        self.message.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let res =
                        store.connect_remote(dav, keep, remote_password, auto_sync, confirmed)?;
                    let saved = store.dav_config().ok().flatten();
                    Ok::<(SyncResult, Option<DavView>), String>((res, saved))
                })
                .await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.busy = false;
                view.remote_pass_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                match result {
                    Ok((res, saved)) => {
                        if let Some(entries) = res.entries.clone() {
                            cx.emit(SyncEvent::ReplaceEntries(entries));
                        }
                        if let Some(cfg) = &saved {
                            view.url_input
                                .update(cx, |s, cx| s.set_value(cfg.url.clone(), window, cx));
                            view.user_input
                                .update(cx, |s, cx| s.set_value(cfg.username.clone(), window, cx));
                            view.pass_input
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        } else {
                            view.pass_input
                                .update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        view.config = saved;
                        view.connecting = false;
                        view.confirmed = false;
                        view.conflict = None;
                        view.message = res.message.clone();
                        cx.emit(SyncEvent::Configured);
                        cx.emit(SyncEvent::Synced(res.message));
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

impl Render for SyncModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let lang = self.language;
        let busy = self.busy;
        let has_conflict = self.conflict.is_some();
        let locked_fields = busy || has_conflict;
        let url_empty = self.url_input.read(cx).value().trim().is_empty();
        let remote_pass_empty = self.remote_pass_input.read(cx).value().is_empty();
        let keep_pass = self.keep_password(cx);

        let url_label = if self.folder {
            t(lang, "WebDAV 文件夹地址")
        } else {
            t(lang, "旧版保险库文件地址")
        };

        let mut body = div()
            .id("sync-body")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(13.0))
                    .text_color(rgb(p.muted))
                    .child(icon(IconName::Cloud, 15.0, p.muted))
                    .child(t(
                        lang,
                        "填写 WebDAV 文件夹地址，所有条目与自定义图标将一并加密保存在其中的 vault.keybox。",
                    )),
            )
            .child(div().text_size(px(12.5)).text_color(rgb(p.muted)).child(t(
                lang,
                "首次上传会自动创建缺失的父文件夹，需有目录创建权限。",
            )))
            .child(
                Checkbox::new("sync-auto")
                    .label(t(lang, "自动同步（本地保存后上传，离线后自动重试）"))
                    .checked(self.auto_sync)
                    .disabled(locked_fields)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.auto_sync = *checked;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(url_label, p))
                    .child(Input::new(&self.url_input).disabled(locked_fields)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("sync-legacy-toggle")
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
                        el.child(
                            Checkbox::new("sync-legacy-check")
                                .label(t(lang, "使用旧版单文件地址"))
                                .checked(!self.folder)
                                .disabled(locked_fields)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.folder = !*checked;
                                    this.error.clear();
                                    this.message.clear();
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
                    .child(Input::new(&self.user_input).disabled(locked_fields)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(field_label(t(lang, "WebDAV 密码"), p))
                            .when(keep_pass, |el| {
                                el.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(rgb(p.muted))
                                        .child(t(lang, "留空沿用已保存的密码")),
                                )
                            }),
                    )
                    .child(
                        Input::new(&self.pass_input)
                            .mask_toggle()
                            .disabled(locked_fields),
                    ),
            );

        if !has_conflict {
            let toggle_text = if self.connecting {
                t(lang, "取消连接")
            } else {
                t(lang, "连接已有保险库")
            };
            body = body.child(
                div()
                    .pt(px(4.0))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div().flex().child(
                            text_button("sync-connect-toggle", toggle_text, None, p.accent_text, busy, p)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if !this.busy {
                                        this.connecting = !this.connecting;
                                        cx.notify();
                                    }
                                })),
                        ),
                    )
                    .when(self.connecting, |el| {
                        let can_connect =
                            !busy && self.confirmed && !remote_pass_empty && !url_empty;
                        el.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(rgb(p.muted))
                                .child(t(
                                    lang,
                                    "连接远端会替换本地条目，原本地保险库与同步设置将先保存为加密备份。请输入远端保险库的主密码。",
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(field_label(t(lang, "远端主密码"), p))
                                .child(
                                    Input::new(&self.remote_pass_input)
                                        .mask_toggle()
                                        .disabled(busy),
                                ),
                        )
                        .child(
                            Checkbox::new("sync-connect-confirm")
                                .label(t(lang, "我确认先备份本地，再连接远端保险库"))
                                .checked(self.confirmed)
                                .disabled(busy)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.confirmed = *checked;
                                    cx.notify();
                                })),
                        )
                        .child(
                            secondary_button(
                                "sync-connect-submit",
                                t(lang, "备份并连接"),
                                None,
                                !can_connect,
                                p,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if can_connect {
                                        this.connect_remote(window, cx);
                                    }
                                },
                            )),
                        )
                    }),
            );
        }

        if let Some(conflict) = &self.conflict {
            let token = conflict.conflict.clone().unwrap_or_default();
            let can_pull = conflict.can_pull;
            let token_remote = token.clone();
            let token_local = token;
            body = body.child(
                div()
                    .p(px(14.0))
                    .rounded(px(10.0))
                    .bg(rgb(p.warning))
                    .border_1()
                    .border_color(rgb(p.line_strong))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(t(lang, &conflict.message)),
                    )
                    .when(can_pull, |el| {
                        el.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(rgb(p.muted))
                                .child(t(lang, "被替换的版本会保存为本地加密副本。")),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .pt(px(4.0))
                            .child(
                                secondary_button("conflict-cancel", t(lang, "取消"), None, busy, p)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.busy {
                                            this.conflict = None;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .when(can_pull, |el| {
                                el.child(
                                    secondary_button(
                                        "conflict-remote",
                                        t(lang, "保留远端"),
                                        None,
                                        busy,
                                        p,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.sync_now(
                                                Some(Resolution {
                                                    token: token_remote.clone(),
                                                    choice: "remote".into(),
                                                }),
                                                window,
                                                cx,
                                            );
                                        },
                                    )),
                                )
                            })
                            .child(
                                primary_button(
                                    "conflict-local",
                                    t(lang, "保留本地"),
                                    None,
                                    busy,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.sync_now(
                                            Some(Resolution {
                                                token: token_local.clone(),
                                                choice: "local".into(),
                                            }),
                                            window,
                                            cx,
                                        );
                                    },
                                )),
                            ),
                    ),
            );
        }

        if !self.error.is_empty() {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.danger))
                    .child(t(lang, &self.error)),
            );
        }
        if !self.message.is_empty() {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.accent_text))
                    .child(t(lang, &self.message)),
            );
        }

        let disable_actions = busy || has_conflict || url_empty;
        let disable_sync = disable_actions || self.connecting;
        let sync_label = if busy {
            t(lang, "处理中…")
        } else {
            t(lang, "立即同步")
        };

        div()
            .w(px(540.0))
            .max_w_full()
            .max_h(px(660.0))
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
                            .child(t(lang, "WebDAV 同步")),
                    )
                    .child(
                        icon_button("sync-close", IconName::X, p.muted, busy, p).on_click(
                            cx.listener(|this, _, _, cx| {
                                if !this.busy {
                                    cx.emit(SyncEvent::Close);
                                }
                            }),
                        ),
                    ),
            )
            .child(body)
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
                            "sync-save",
                            t(lang, "保存设置"),
                            None,
                            disable_actions,
                            p,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if !disable_actions {
                                    this.save_settings(window, cx);
                                }
                            },
                        )),
                    )
                    .child(
                        secondary_button(
                            "sync-test",
                            t(lang, "测试连接"),
                            None,
                            disable_actions,
                            p,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if !disable_actions {
                                    this.test_connection(window, cx);
                                }
                            },
                        )),
                    )
                    .child(
                        primary_button(
                            "sync-now",
                            sync_label,
                            Some(IconName::RefreshCw),
                            disable_sync,
                            p,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if !disable_sync {
                                    this.sync_now(None, window, cx);
                                }
                            },
                        )),
                    ),
            )
    }
}
