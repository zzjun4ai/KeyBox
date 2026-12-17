pub mod appearance_dialog;
pub mod assets;
pub mod common;
pub mod editor;
pub mod generator;
pub mod sync_dialog;
pub mod theme;
pub mod unlock;

use crate::appearance::{Appearance, Palette};
use crate::i18n::{t, t_args};
use crate::model::{blank_entry, Filter, Kind, KIND_LIST};
use crate::store::{Store, Summary};
use crate::ui::appearance_dialog::{AppearanceEvent, AppearanceModal};
use crate::ui::common::*;
use crate::ui::editor::{EditorEvent, EditorModal};
use crate::ui::generator::{GeneratorEvent, GeneratorModal};
use crate::ui::sync_dialog::{SyncEvent, SyncModal};
use crate::ui::theme::{apply_theme, palette_for};
use crate::ui::unlock::{UnlockEvent, UnlockView};
use crate::vault::Entry;
use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

actions!(keybox, [FocusSearch, LockVault, CloseOverlay]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-k", FocusSearch, None),
        KeyBinding::new("cmd-k", FocusSearch, None),
        KeyBinding::new("ctrl-l", LockVault, None),
        KeyBinding::new("cmd-l", LockVault, None),
        KeyBinding::new("escape", CloseOverlay, None),
    ]);
}

enum Overlay {
    Editor(Entity<EditorModal>),
    Generator(Entity<GeneratorModal>),
    Sync(Entity<SyncModal>),
    Remove {
        entry: Entry,
        deleting: bool,
        error: String,
    },
}

struct AutoSyncStatus {
    message: String,
    reason: String,
    failed: bool,
}

pub struct KeyBoxApp {
    store: Arc<Store>,
    focus_handle: FocusHandle,
    appearance: Appearance,
    vault_exists: Option<bool>,
    boot_error: String,
    locking: bool,
    session_generation: u64,
    lock_error: String,

    unlock_view: Option<Entity<UnlockView>>,
    appearance_modal: Option<Entity<AppearanceModal>>,

    // Workspace state (Some when unlocked)
    entries: Option<Vec<Summary>>,
    filter: Filter,
    search_input: Entity<InputState>,
    selected_id: Option<Uuid>,
    detail: Option<Entry>,
    detail_error: String,
    revealed_fields: HashSet<usize>,
    otp_period: u64,
    otp_code: Option<(u64, String)>,
    otp_error: String,
    clock_secs: u64,

    overlay: Option<Overlay>,
    notice: Option<(u64, String)>,
    notice_seq: u64,

    // Auto-sync state
    sync_label: String,
    auto_sync_status: AutoSyncStatus,
    auto_sync_busy: bool,
    auto_sync_running: bool,
    auto_sync_queued: bool,
    auto_sync_blocked: bool,
    auto_sync_last_tick: Instant,
    auto_sync_dirty: bool,
    auto_sync_dirty_at: Instant,

    // Idle auto-lock
    last_activity: Instant,

    _subscriptions: Vec<Subscription>,
}

impl KeyBoxApp {
    pub fn new(store: Arc<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = Appearance::load(store.data_dir());
        apply_theme(appearance.theme, window, cx);

        let focus_handle = cx.focus_handle();
        let search_placeholder = t(appearance.language, "搜索保险库");
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder));

        let search_sub =
            cx.subscribe_in(&search_input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.record_activity();
                    this.refresh_detail_if_needed(cx);
                    cx.notify();
                }
            });

        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            apply_theme(this.appearance.theme, window, cx);
            this.sync_child_styles(window, cx);
            cx.notify();
        });

        let keystroke_sub = cx.observe_keystrokes(|this, _, _, _| {
            this.record_activity();
        });

        let vault_exists = store.vault_exists().ok();
        let boot_error = match store.vault_exists() {
            Ok(_) => String::new(),
            Err(e) => e,
        };

        let palette = palette_for(appearance.theme, window);
        let mut subscriptions = vec![search_sub, appearance_sub, keystroke_sub];
        let unlock_view = vault_exists.map(|exists| {
            let view = cx.new(|cx| {
                UnlockView::new(
                    store.clone(),
                    exists,
                    appearance.language,
                    palette,
                    window,
                    cx,
                )
            });
            let sub =
                cx.subscribe_in(
                    &view,
                    window,
                    |this, _, ev: &UnlockEvent, window, cx| match ev {
                        UnlockEvent::Opened(list) => {
                            this.on_unlocked(list.clone(), window, cx);
                        }
                        UnlockEvent::OpenAppearance => {
                            this.open_appearance(window, cx);
                        }
                    },
                );
            subscriptions.push(sub);
            view
        });

        let now = now_secs();
        let app = Self {
            store,
            focus_handle,
            appearance,
            vault_exists,
            boot_error,
            locking: false,
            session_generation: 0,
            lock_error: String::new(),
            unlock_view,
            appearance_modal: None,
            entries: None,
            filter: Filter::All,
            search_input,
            selected_id: None,
            detail: None,
            detail_error: String::new(),
            revealed_fields: HashSet::new(),
            otp_period: now / 30,
            otp_code: None,
            otp_error: String::new(),
            clock_secs: now,
            overlay: None,
            notice: None,
            notice_seq: 0,
            sync_label: String::new(),
            auto_sync_status: AutoSyncStatus {
                message: String::new(),
                reason: String::new(),
                failed: false,
            },
            auto_sync_busy: false,
            auto_sync_running: false,
            auto_sync_queued: false,
            auto_sync_blocked: false,
            auto_sync_last_tick: Instant::now(),
            auto_sync_dirty: false,
            auto_sync_dirty_at: Instant::now(),
            last_activity: Instant::now(),
            _subscriptions: subscriptions,
        };

        // 1-second timer for idle auto-lock, TOTP countdown/refresh, and auto-sync scheduling.
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let keep_going = this.update_in(cx, |app, window, cx| {
                app.on_second_tick(window, cx);
            });
            if keep_going.is_err() {
                break;
            }
        })
        .detach();

        app
    }

    fn record_activity(&mut self) {
        self.last_activity = Instant::now();
    }

    fn on_second_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_none() {
            return;
        }

        // 5-minute idle auto-lock
        if !self.locking && self.last_activity.elapsed() >= Duration::from_secs(5 * 60) {
            self.lock_vault(window, cx);
            return;
        }

        // TOTP clock & refresh
        let now = now_secs();
        let period = now / 30;
        let has_otp = self.detail.as_ref().is_some_and(|e| {
            e.fields
                .iter()
                .any(|f| f.label == "TOTP 密钥" && !f.value.is_empty())
        });
        if has_otp {
            self.clock_secs = now;
            if period != self.otp_period || self.otp_code.as_ref().is_none_or(|(p, _)| *p != period)
            {
                self.otp_period = period;
                self.refresh_totp(cx);
            }
            cx.notify();
        }

        // Auto-sync scheduler: 1s debounce after change, 30s retry interval
        if self.overlay.is_none() && self.appearance_modal.is_none() && !self.auto_sync_blocked {
            let should_debounce =
                self.auto_sync_dirty && self.auto_sync_dirty_at.elapsed() >= Duration::from_secs(1);
            let should_retry = self.auto_sync_last_tick.elapsed() >= Duration::from_secs(30);
            if should_debounce || should_retry {
                self.auto_sync_dirty = false;
                self.auto_sync_last_tick = Instant::now();
                self.trigger_auto_sync(false, window, cx);
            }
        }
    }

    fn sync_child_styles(&mut self, window: &Window, cx: &mut Context<Self>) {
        let palette = palette_for(self.appearance.theme, window);
        let lang = self.appearance.language;
        if let Some(view) = &self.unlock_view {
            view.update(cx, |v, cx| {
                v.sync_style(lang, palette);
                cx.notify();
            });
        }
        if let Some(modal) = &self.appearance_modal {
            modal.update(cx, |m, cx| {
                m.sync_style(self.appearance, palette);
                cx.notify();
            });
        }
        match &self.overlay {
            Some(Overlay::Editor(m)) => m.update(cx, |v, cx| {
                v.sync_style(lang, palette);
                cx.notify();
            }),
            Some(Overlay::Generator(m)) => m.update(cx, |v, cx| {
                v.sync_style(lang, palette);
                cx.notify();
            }),
            Some(Overlay::Sync(m)) => m.update(cx, |v, cx| {
                v.sync_style(lang, palette);
                cx.notify();
            }),
            _ => {}
        }
    }

    fn on_unlocked(&mut self, list: Vec<Summary>, window: &mut Window, cx: &mut Context<Self>) {
        self.session_generation += 1;
        self.vault_exists = Some(true);
        self.entries = Some(list);
        self.filter = Filter::All;
        self.selected_id = None;
        self.detail = None;
        self.detail_error.clear();
        self.revealed_fields.clear();
        self.overlay = None;
        self.sync_label.clear();
        self.auto_sync_status = AutoSyncStatus {
            message: String::new(),
            reason: String::new(),
            failed: false,
        };
        self.auto_sync_blocked = false;
        self.auto_sync_dirty = true;
        self.auto_sync_dirty_at = Instant::now();
        self.auto_sync_last_tick = Instant::now();
        self.last_activity = Instant::now();
        self.search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.refresh_detail_if_needed(cx);
        cx.notify();
    }

    fn lock_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session_generation += 1;
        self.entries = None;
        self.detail = None;
        self.detail_error.clear();
        self.revealed_fields.clear();
        self.otp_code = None;
        self.otp_error.clear();
        self.overlay = None;
        self.appearance_modal = None;
        self.lock_error.clear();
        self.locking = true;
        cx.notify();

        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.lock_vault() })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                app.locking = false;
                if let Err(err) = result {
                    app.lock_error = err;
                } else if let Some(view) = &app.unlock_view {
                    view.update(cx, |v, cx| v.set_exists(true, window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn visible_entries(&self, cx: &App) -> Vec<Summary> {
        let Some(entries) = &self.entries else {
            return Vec::new();
        };
        let query = self.search_input.read(cx).value().trim().to_lowercase();
        let lang = self.appearance.language;
        entries
            .iter()
            .filter(|item| {
                if !self.filter.matches(&item.kind, item.favorite) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let kind_label = t(lang, Kind::from_str(&item.kind).label()).to_lowercase();
                item.title.to_lowercase().contains(&query)
                    || item.subtitle.to_lowercase().contains(&query)
                    || kind_label.contains(&query)
                    || item
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
            })
            .cloned()
            .collect()
    }

    fn active_id(&self, cx: &App) -> Option<Uuid> {
        let visible = self.visible_entries(cx);
        if let Some(sel) = self.selected_id {
            if visible.iter().any(|item| item.id == sel) {
                return Some(sel);
            }
        }
        visible.first().map(|item| item.id)
    }

    fn refresh_detail_if_needed(&mut self, cx: &mut Context<Self>) {
        let active = self.active_id(cx);
        let Some(id) = active else {
            self.detail = None;
            self.detail_error.clear();
            self.revealed_fields.clear();
            self.otp_code = None;
            self.otp_error.clear();
            return;
        };

        let same_entry = self.detail.as_ref().is_some_and(|e| e.id == id);
        match self.store.entry(id) {
            Ok(entry) => {
                if !same_entry {
                    self.revealed_fields.clear();
                    self.otp_code = None;
                    self.otp_error.clear();
                }
                self.detail = Some(entry);
                self.detail_error.clear();
                self.refresh_totp(cx);
            }
            Err(err) => {
                self.detail = None;
                self.detail_error = err;
            }
        }
    }

    fn refresh_totp(&mut self, _cx: &mut Context<Self>) {
        let Some(entry) = &self.detail else {
            return;
        };
        let has_otp = entry
            .fields
            .iter()
            .any(|f| f.label == "TOTP 密钥" && !f.value.is_empty());
        if !has_otp {
            self.otp_code = None;
            self.otp_error.clear();
            return;
        }
        let period = now_secs() / 30;
        self.otp_period = period;
        match self.store.totp(entry.id) {
            Ok(code) => {
                self.otp_code = Some((period, code));
                self.otp_error.clear();
            }
            Err(err) => {
                self.otp_error = err;
            }
        }
    }

    fn notify_toast(
        &mut self,
        message: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notice_seq += 1;
        let seq = self.notice_seq;
        self.notice = Some((seq, message.into()));
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3600))
                .await;
            let _ = this.update_in(cx, |app, _, cx| {
                if app.notice.as_ref().is_some_and(|(s, _)| *s == seq) {
                    app.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn mark_auto_sync_dirty(&mut self) {
        self.auto_sync_dirty = true;
        self.auto_sync_dirty_at = Instant::now();
    }

    fn trigger_auto_sync(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_none()
            || (self.auto_sync_blocked && !force)
            || self.overlay.is_some()
            || self.appearance_modal.is_some()
        {
            return;
        }
        if self.auto_sync_running {
            self.auto_sync_queued = true;
            return;
        }
        if force {
            self.auto_sync_blocked = false;
        }
        self.auto_sync_running = true;
        self.auto_sync_busy = true;
        cx.notify();

        let generation = self.session_generation;
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.auto_sync_dav() })
                .await;

            let _ = this.update_in(cx, |app, window, cx| {
                app.auto_sync_running = false;
                app.auto_sync_busy = false;
                if app.entries.is_none() || app.session_generation != generation {
                    return;
                }
                match result {
                    Ok(None) => {
                        app.auto_sync_status = AutoSyncStatus {
                            message: String::new(),
                            reason: String::new(),
                            failed: false,
                        };
                    }
                    Ok(Some(res)) => {
                        if res.conflict.is_some() {
                            app.auto_sync_blocked = true;
                            app.auto_sync_status = AutoSyncStatus {
                                message: "自动同步已暂停：请打开 WebDAV 同步处理版本冲突".into(),
                                reason: String::new(),
                                failed: true,
                            };
                        } else {
                            if let Some(entries) = res.entries {
                                app.entries = Some(entries);
                                app.refresh_detail_if_needed(cx);
                            }
                            app.auto_sync_status = AutoSyncStatus {
                                message: res.message,
                                reason: String::new(),
                                failed: false,
                            };
                        }
                    }
                    Err(reason) => {
                        if reason != "同步正在进行，请稍后重试" {
                            app.auto_sync_blocked = reason.contains("另一座保险库")
                                || reason.contains("远端有更新")
                                || reason.contains("文件可能损坏");
                            app.auto_sync_status = AutoSyncStatus {
                                message: "本地已保存，自动同步未完成：{reason}".into(),
                                reason,
                                failed: true,
                            };
                        }
                    }
                }
                if app.auto_sync_queued {
                    app.auto_sync_queued = false;
                    app.mark_auto_sync_dirty();
                }
                cx.notify();
                let _ = window;
            });
        })
        .detach();
    }

    fn open_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = palette_for(self.appearance.theme, window);
        let modal = cx.new(|_| AppearanceModal::new(self.appearance, palette));
        let sub = cx.subscribe_in(
            &modal,
            window,
            |this, _, ev: &AppearanceEvent, window, cx| match ev {
                AppearanceEvent::Changed(next) => {
                    this.appearance = *next;
                    this.appearance.save(this.store.data_dir());
                    apply_theme(next.theme, window, cx);
                    this.sync_child_styles(window, cx);
                    cx.notify();
                }
                AppearanceEvent::Close => {
                    this.appearance_modal = None;
                    cx.notify();
                }
            },
        );
        self._subscriptions.push(sub);
        self.appearance_modal = Some(modal);
        cx.notify();
    }

    fn open_new_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = match self.filter {
            Filter::Kind(k) => k,
            _ => Kind::Login,
        };
        self.open_editor(blank_entry(kind), true, window, cx);
    }

    fn open_editor(
        &mut self,
        entry: Entry,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let palette = palette_for(self.appearance.theme, window);
        let modal = cx.new(|cx| {
            EditorModal::new(
                self.store.clone(),
                entry,
                is_new,
                self.appearance.language,
                palette,
                window,
                cx,
            )
        });
        let sub = cx.subscribe_in(
            &modal,
            window,
            |this, _, ev: &EditorEvent, window, cx| match ev {
                EditorEvent::Saved {
                    entries,
                    id,
                    is_new,
                } => {
                    if *is_new {
                        this.search_input
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        this.filter = Filter::All;
                    }
                    this.entries = Some(entries.clone());
                    this.selected_id = Some(*id);
                    this.overlay = None;
                    this.refresh_detail_if_needed(cx);
                    this.mark_auto_sync_dirty();
                    this.notify_toast("条目已保存", window, cx);
                }
                EditorEvent::Close => {
                    this.overlay = None;
                    cx.notify();
                }
            },
        );
        self._subscriptions.push(sub);
        self.overlay = Some(Overlay::Editor(modal));
        cx.notify();
    }

    fn open_generator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = palette_for(self.appearance.theme, window);
        let modal = cx.new(|cx| {
            GeneratorModal::new(
                self.store.clone(),
                self.appearance.language,
                palette,
                window,
                cx,
            )
        });
        let sub = cx.subscribe_in(
            &modal,
            window,
            |this, _, ev: &GeneratorEvent, window, cx| match ev {
                GeneratorEvent::Close => {
                    this.overlay = None;
                    cx.notify();
                }
                GeneratorEvent::Notify(msg) => {
                    this.notify_toast(msg.clone(), window, cx);
                }
            },
        );
        self._subscriptions.push(sub);
        self.overlay = Some(Overlay::Generator(modal));
        cx.notify();
    }

    fn open_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = palette_for(self.appearance.theme, window);
        let modal = cx.new(|cx| {
            SyncModal::new(
                self.store.clone(),
                self.appearance.language,
                palette,
                window,
                cx,
            )
        });
        let sub = cx.subscribe_in(&modal, window, |this, _, ev: &SyncEvent, _, cx| match ev {
            SyncEvent::Close => {
                this.overlay = None;
                cx.notify();
            }
            SyncEvent::ReplaceEntries(list) => {
                this.session_generation += 1;
                this.entries = Some(list.clone());
                this.refresh_detail_if_needed(cx);
                cx.notify();
            }
            SyncEvent::Synced(msg) => {
                this.sync_label = msg.clone();
                this.auto_sync_blocked = false;
                this.mark_auto_sync_dirty();
                cx.notify();
            }
            SyncEvent::Configured => {
                this.auto_sync_blocked = false;
                this.mark_auto_sync_dirty();
                cx.notify();
            }
        });
        self._subscriptions.push(sub);
        self.overlay = Some(Overlay::Sync(modal));
        cx.notify();
    }

    fn toggle_favorite(&mut self, mut entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        let was_fav = entry.favorite;
        entry.favorite = !was_fav;
        match self.store.save_entry(entry) {
            Ok(list) => {
                self.entries = Some(list);
                self.refresh_detail_if_needed(cx);
                self.mark_auto_sync_dirty();
                let msg = if was_fav {
                    "已取消收藏"
                } else {
                    "已添加收藏"
                };
                self.notify_toast(msg, window, cx);
            }
            Err(err) => {
                self.notify_toast(err, window, cx);
            }
        }
    }

    fn copy_field(
        &mut self,
        value: String,
        secret: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.store.copy_value(value, secret) {
            Ok(()) => {
                let msg = if secret {
                    "已复制，30 秒后尝试清除剪贴板"
                } else {
                    "已复制到剪贴板"
                };
                self.notify_toast(msg, window, cx);
            }
            Err(err) => {
                self.notify_toast(err, window, cx);
            }
        }
    }

    fn confirm_delete(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Overlay::Remove {
            deleting, error, ..
        }) = &mut self.overlay
        {
            if *deleting {
                return;
            }
            *deleting = true;
            error.clear();
            cx.notify();
        }
        let generation = self.session_generation;
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.remove_entry(id) })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                if app.entries.is_none() || app.session_generation != generation {
                    return;
                }
                match result {
                    Ok(list) => {
                        app.entries = Some(list);
                        app.overlay = None;
                        app.refresh_detail_if_needed(cx);
                        app.mark_auto_sync_dirty();
                        app.notify_toast("条目已删除", window, cx);
                    }
                    Err(err) => {
                        if let Some(Overlay::Remove {
                            deleting, error, ..
                        }) = &mut app.overlay
                        {
                            *deleting = false;
                            *error = err;
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn handle_focus_search(
        &mut self,
        _: &FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.entries.is_some() && self.overlay.is_none() && self.appearance_modal.is_none() {
            self.search_input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn handle_lock_vault(&mut self, _: &LockVault, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_some() {
            self.lock_vault(window, cx);
        }
    }

    fn handle_close_overlay(&mut self, _: &CloseOverlay, _: &mut Window, cx: &mut Context<Self>) {
        if self.appearance_modal.is_some() {
            self.appearance_modal = None;
            cx.notify();
            return;
        }
        let can_close = match &self.overlay {
            Some(Overlay::Editor(m)) => !m.read(cx).is_busy(),
            Some(Overlay::Sync(m)) => !m.read(cx).is_busy(),
            Some(Overlay::Generator(_)) => true,
            Some(Overlay::Remove { deleting, .. }) => !*deleting,
            None => false,
        };
        if can_close {
            self.overlay = None;
            cx.notify();
        }
    }

    fn render_sidebar(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette;
        let lang = self.appearance.language;
        let entries = self.entries.as_deref().unwrap_or(&[]);
        let nav_h = self.appearance.nav_height();

        let count_for = |f: Filter| -> usize {
            entries
                .iter()
                .filter(|item| f.matches(&item.kind, item.favorite))
                .count()
        };

        let make_nav = |id: &str, filter: Filter, ic: IconName, label: String, count: usize| {
            let active = self.filter == filter;
            let mut row = div()
                .id(SharedString::from(id.to_owned()))
                .w_full()
                .h(px(nav_h))
                .px(px(10.0))
                .rounded(px(9.0))
                .flex()
                .items_center()
                .gap(px(9.0))
                .cursor_pointer()
                .text_size(px(13.5));

            if active {
                row = row
                    .bg(rgb(p.selection))
                    .text_color(rgb(p.selection_ink))
                    .font_weight(FontWeight::BOLD);
            } else {
                row = row
                    .text_color(rgb(p.ink))
                    .font_weight(FontWeight::MEDIUM)
                    .hover(move |s| s.bg(rgb(p.hover)));
            }

            let ic_color = if active { p.selection_ink } else { p.muted };
            row.child(icon(ic, 16.0, ic_color))
                .child(div().flex_1().truncate().child(label))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(rgb(if active { p.selection_ink } else { p.muted }))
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
                    .px(px(10.0))
                    .py(px(6.0))
                    .mb(px(4.0))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(p.ink))
                    .child(icon(IconName::Database, 15.0, p.ink))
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
                    .mt(px(10.0))
                    .mb(px(4.0))
                    .mx(px(10.0))
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .text_size(px(12.0))
                    .text_color(rgb(p.muted))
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

        let make_bottom_btn =
            |id: &str, ic: IconName, label: String, trailing: Option<AnyElement>| {
                let mut el = div()
                    .id(SharedString::from(id.to_owned()))
                    .w_full()
                    .h(px(nav_h))
                    .px(px(10.0))
                    .rounded(px(9.0))
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .cursor_pointer()
                    .text_size(px(13.5))
                    .text_color(rgb(p.ink))
                    .hover(move |s| s.bg(rgb(p.hover)))
                    .child(icon(ic, 16.0, p.muted))
                    .child(div().flex_1().truncate().child(label));
                if let Some(tr) = trailing {
                    el = el.child(tr);
                }
                el
            };

        let sync_dot = if !self.sync_label.is_empty() {
            Some(
                div()
                    .size(px(7.0))
                    .rounded_full()
                    .bg(rgb(p.accent))
                    .into_any_element(),
            )
        } else {
            None
        };

        let mut bottom = div()
            .pt(px(8.0))
            .border_t_1()
            .border_color(rgb(p.line))
            .flex()
            .flex_col()
            .gap(px(2.0));

        if !self.auto_sync_status.message.is_empty() {
            let text = t_args(
                lang,
                &self.auto_sync_status.message,
                &[("reason", t(lang, &self.auto_sync_status.reason))],
            );
            let color = if self.auto_sync_status.failed {
                p.danger
            } else {
                p.muted
            };
            bottom = bottom.child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(div().text_size(px(12.0)).text_color(rgb(color)).child(text))
                    .when(self.auto_sync_status.failed, |el| {
                        el.child(
                            secondary_button(
                                "retry-auto-sync",
                                t(lang, "重试自动同步"),
                                None,
                                self.auto_sync_busy,
                                p,
                            )
                            .h(px(30.0))
                            .text_size(px(12.0))
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    if !this.auto_sync_busy {
                                        this.trigger_auto_sync(true, window, cx);
                                    }
                                },
                            )),
                        )
                    }),
            );
        }

        bottom = bottom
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
                    Some(kbd_badge("Ctrl L", p).into_any_element()),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.lock_vault(window, cx);
                })),
            );

        div()
            .w(px(198.0))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(p.sidebar))
            .border_r_1()
            .border_color(rgb(p.line))
            .p(px(10.0))
            .flex()
            .flex_col()
            .child(nav)
            .child(bottom)
    }

    fn render_list(
        &self,
        visible: &[Summary],
        active_id: Option<Uuid>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette;
        let lang = self.appearance.language;
        let query_empty = self.search_input.read(cx).value().trim().is_empty();
        let row_h = self.appearance.row_height();
        let row_pad = self.appearance.row_padding();
        let tile_sz = self.appearance.tile_size();

        let mut list = div()
            .id("entry-list-scroll")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(8.0))
            .pb(px(8.0))
            .flex()
            .flex_col();

        if visible.is_empty() {
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(12.0))
                    .text_size(px(13.0))
                    .text_color(rgb(p.muted))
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

                let mut row = div()
                    .id(SharedString::from(format!("item-{}", id)))
                    .w_full()
                    .min_h(px(row_h))
                    .px(px(9.0))
                    .py(px(row_pad))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer();

                if selected {
                    row = row
                        .rounded(px(9.0))
                        .bg(rgb(p.selection))
                        .text_color(rgb(p.selection_ink));
                } else {
                    row = row
                        .border_b_1()
                        .border_color(rgb(p.line))
                        .text_color(rgb(p.ink))
                        .hover(move |s| s.rounded(px(9.0)).bg(rgb(p.hover)));
                }

                row = row
                    .child(tile(&item.kind, &item.title, tile_sz, false))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.5))
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(rgb(if selected {
                                        p.selection_ink
                                    } else {
                                        p.muted
                                    }))
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .when(item.favorite, |el| {
                        el.child(icon(IconName::Star, 14.0, 0xd4940a))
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
            .w(px(290.0))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(p.surface))
            .border_r_1()
            .border_color(rgb(p.line))
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(16.0))
                    .pt(px(14.0))
                    .pb(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(p.ink))
                            .child(t(lang, self.filter.label())),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(rgb(p.muted))
                            .child(t_args(
                                lang,
                                "共 {count} 条",
                                &[("count", visible.len().to_string())],
                            )),
                    ),
            )
            .child(list)
    }

    fn render_inspector(
        &self,
        active_id: Option<Uuid>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette;
        let lang = self.appearance.language;
        let query_empty = self.search_input.read(cx).value().trim().is_empty();
        let total_entries = self.entries.as_ref().map_or(0, Vec::len);

        let container = div()
            .id("inspector-scroll")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .bg(rgb(p.canvas))
            .overflow_y_scroll();

        let Some(entry) = self.detail.as_ref().filter(|e| Some(e.id) == active_id) else {
            if active_id.is_some() {
                let msg = if self.detail_error.is_empty() {
                    t(lang, "正在读取条目…")
                } else {
                    t(lang, &self.detail_error)
                };
                let color = if self.detail_error.is_empty() {
                    p.muted
                } else {
                    p.danger
                };
                return container
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().text_color(rgb(color)).child(msg));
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

            return container
                .flex()
                .items_center()
                .justify_center()
                .p(px(32.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .size(px(56.0))
                                .rounded(px(16.0))
                                .bg(rgb(p.surface))
                                .border_1()
                                .border_color(rgb(p.line))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(empty_icon, 24.0, p.accent_text)),
                        )
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(p.ink))
                                .child(heading),
                        )
                        .child(
                            div()
                                .text_size(px(13.5))
                                .text_color(rgb(p.muted))
                                .child(sub),
                        )
                        .when(query_empty, |el| {
                            el.child(
                                primary_button(
                                    "empty-add",
                                    t(lang, "新建条目"),
                                    Some(IconName::Plus),
                                    false,
                                    p,
                                )
                                .mt(px(8.0))
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.record_activity();
                                        this.open_new_entry(window, cx);
                                    },
                                )),
                            )
                        }),
                );
        };

        let entry_for_fav = entry.clone();
        let entry_for_edit = entry.clone();
        let entry_for_del = entry.clone();
        let kind = Kind::from_str(&entry.kind);
        let default_fields = kind.default_fields();

        let mut fields_card = div()
            .w_full()
            .rounded(px(14.0))
            .bg(rgb(p.surface))
            .border_1()
            .border_color(rgb(p.line))
            .flex()
            .flex_col();

        let mut row_count = 0usize;
        for (index, field) in entry.fields.iter().enumerate() {
            if field.value.is_empty() {
                continue;
            }
            let shown = !field.secret || self.revealed_fields.contains(&index);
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
                .px(px(18.0))
                .py(px(13.0))
                .flex()
                .flex_col()
                .gap(px(4.0));
            if row_count > 0 {
                row = row.border_t_1().border_color(rgb(p.line));
            }
            row_count += 1;

            row = row
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.muted))
                        .child(display_label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(14.0))
                                .text_color(rgb(p.ink))
                                .when(!shown, |el| el.font_family("Consolas"))
                                .child(display_val),
                        )
                        .when(is_secret, |el| {
                            el.child(
                                icon_button(
                                    SharedString::from(format!("reveal-{index}")),
                                    if shown {
                                        IconName::EyeOff
                                    } else {
                                        IconName::Eye
                                    },
                                    p.muted,
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.record_activity();
                                        if this.revealed_fields.contains(&index) {
                                            this.revealed_fields.remove(&index);
                                        } else {
                                            this.revealed_fields.insert(index);
                                        }
                                        cx.notify();
                                    },
                                )),
                            )
                        })
                        .child(
                            icon_button(
                                SharedString::from(format!("copy-{index}")),
                                IconName::Clipboard,
                                p.muted,
                                false,
                                p,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.record_activity();
                                    this.copy_field(val_to_copy.clone(), is_secret, window, cx);
                                },
                            )),
                        ),
                );
            fields_card = fields_card.child(row);
        }

        // TOTP row
        let has_otp = entry
            .fields
            .iter()
            .any(|f| f.label == "TOTP 密钥" && !f.value.is_empty());
        if has_otp {
            let period = self.clock_secs / 30;
            let remaining = 30 - (self.clock_secs % 30);
            let valid_code = self
                .otp_code
                .as_ref()
                .filter(|(p_id, _)| *p_id == period)
                .map(|(_, c)| c.clone());
            let otp_text = if !self.otp_error.is_empty() {
                t(lang, &self.otp_error)
            } else {
                valid_code.clone().unwrap_or_else(|| "······".to_owned())
            };
            let otp_copy = valid_code.clone();

            let mut row = div()
                .px(px(18.0))
                .py(px(13.0))
                .flex()
                .flex_col()
                .gap(px(4.0));
            if row_count > 0 {
                row = row.border_t_1().border_color(rgb(p.line));
            }
            row_count += 1;

            row = row
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.muted))
                        .child(t(lang, "动态验证码")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .font_family("Consolas")
                                .text_size(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if !self.otp_error.is_empty() {
                                    p.danger
                                } else {
                                    p.accent_text
                                }))
                                .child(otp_text),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(rgb(p.muted))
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
                                p.muted,
                                otp_copy.is_none(),
                                p,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if let Some(code) = &otp_copy {
                                        this.record_activity();
                                        this.copy_field(code.clone(), true, window, cx);
                                    }
                                },
                            )),
                        ),
                );
            fields_card = fields_card.child(row);
        }

        // Tags row
        if !entry.tags.is_empty() {
            let mut tags_wrap = div().flex().flex_wrap().gap(px(6.0)).pt(px(2.0));
            for tag in &entry.tags {
                tags_wrap = tags_wrap.child(
                    div()
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded(px(999.0))
                        .bg(rgb(p.tag))
                        .text_size(px(12.0))
                        .text_color(rgb(p.ink))
                        .child(tag.clone()),
                );
            }
            let mut row = div()
                .px(px(18.0))
                .py(px(13.0))
                .flex()
                .flex_col()
                .gap(px(6.0));
            if row_count > 0 {
                row = row.border_t_1().border_color(rgb(p.line));
            }
            row_count += 1;
            fields_card = fields_card.child(
                row.child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.muted))
                        .child(t(lang, "标签")),
                )
                .child(tags_wrap),
            );
        }

        // Notes row
        if !entry.notes.is_empty() {
            let mut row = div()
                .px(px(18.0))
                .py(px(13.0))
                .flex()
                .flex_col()
                .gap(px(4.0));
            if row_count > 0 {
                row = row.border_t_1().border_color(rgb(p.line));
            }
            row_count += 1;
            fields_card = fields_card.child(
                row.child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.muted))
                        .child(t(lang, "备注")),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(rgb(p.ink))
                        .child(entry.notes.clone()),
                ),
            );
        }

        let updated_str = format_timestamp(entry.updated_at);

        let content = div()
            .max_w(px(740.0))
            .w_full()
            .mx_auto()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .child(tile(&entry.kind, &entry.title, 60.0, true))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_size(px(26.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(p.ink))
                                    .truncate()
                                    .child(entry.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .text_color(rgb(p.muted))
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
                                    IconName::Star,
                                    if entry.favorite { 0xd4940a } else { p.muted },
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.record_activity();
                                        this.toggle_favorite(entry_for_fav.clone(), window, cx);
                                    },
                                )),
                            )
                            .child(
                                secondary_button(
                                    "detail-edit",
                                    t(lang, "编辑"),
                                    Some(IconName::Pencil),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.record_activity();
                                        this.open_editor(entry_for_edit.clone(), false, window, cx);
                                    },
                                )),
                            ),
                    ),
            )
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
                            .text_color(rgb(p.muted))
                            .child(t_args(lang, "最近修改 {date}", &[("date", updated_str)])),
                    )
                    .child(
                        text_button(
                            "detail-remove",
                            t(lang, "删除条目"),
                            Some(IconName::Trash),
                            p.danger,
                            false,
                            p,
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

    fn render_overlay(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = palette;
        let lang = self.appearance.language;

        let inner: AnyElement = if let Some(modal) = &self.appearance_modal {
            modal.clone().into_any_element()
        } else if let Some(overlay) = &self.overlay {
            match overlay {
                Overlay::Editor(m) => m.clone().into_any_element(),
                Overlay::Generator(m) => m.clone().into_any_element(),
                Overlay::Sync(m) => m.clone().into_any_element(),
                Overlay::Remove {
                    entry,
                    deleting,
                    error,
                } => {
                    let id = entry.id;
                    let deleting = *deleting;
                    div()
                        .w(px(420.0))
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
                                        .child(t(lang, "删除条目")),
                                )
                                .child(
                                    icon_button("rm-close", IconName::X, p.muted, deleting, p)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !deleting {
                                                this.overlay = None;
                                                cx.notify();
                                            }
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .p(px(20.0))
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .child(div().text_size(px(14.0)).text_color(rgb(p.ink)).child(
                                    t_args(
                                        lang,
                                        "确定删除「{title}」？此操作无法撤销。",
                                        &[("title", entry.title.clone())],
                                    ),
                                ))
                                .when(!error.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(rgb(p.danger))
                                            .child(t(lang, error)),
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
                                        "rm-cancel",
                                        t(lang, "取消"),
                                        None,
                                        deleting,
                                        p,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if !deleting {
                                                this.overlay = None;
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                                .child(
                                    danger_button("rm-confirm", t(lang, "删除"), deleting, p)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.confirm_delete(id, window, cx);
                                        })),
                                ),
                        )
                        .into_any_element()
                }
            }
        } else {
            return None;
        };

        let backdrop = if p.is_dark {
            rgba(0x0b110dcc)
        } else {
            rgba(0x18231c55)
        };

        Some(
            div()
                .id("modal-backdrop")
                .absolute()
                .inset_0()
                .bg(backdrop)
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(inner)
                .into_any_element(),
        )
    }
}

impl Render for KeyBoxApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette_for(self.appearance.theme, window);
        let lang = self.appearance.language;

        let is_unlocked = self.entries.is_some();

        let title_bar = TitleBar::new().child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .w_full()
                .pr(px(12.0))
                .child(brand(true, p)),
        );

        let body: AnyElement = if self.vault_exists.is_none()
            || self.locking
            || !self.lock_error.is_empty()
        {
            let status_msg = if !self.lock_error.is_empty() {
                t(lang, &self.lock_error)
            } else if !self.boot_error.is_empty() {
                t(lang, &self.boot_error)
            } else if self.locking {
                t(lang, "正在锁定保险库…")
            } else {
                t(lang, "正在打开 KeyBox…")
            };
            let is_err = !self.lock_error.is_empty() || !self.boot_error.is_empty();
            div()
                .flex_1()
                .bg(rgb(p.canvas))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(380.0))
                        .p(px(32.0))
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
                                .text_color(rgb(if is_err { p.danger } else { p.muted }))
                                .child(status_msg),
                        )
                        .when(!self.lock_error.is_empty(), |el| {
                            el.child(
                                primary_button("retry-lock", t(lang, "重试锁定"), None, false, p)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.lock_vault(window, cx);
                                    })),
                            )
                        }),
                )
                .into_any_element()
        } else if !is_unlocked {
            div()
                .flex_1()
                .min_h(px(0.0))
                .children(self.unlock_view.clone())
                .into_any_element()
        } else {
            let visible = self.visible_entries(cx);
            let active_id = self.active_id(cx);

            let toolbar = div()
                .h(px(56.0))
                .flex_shrink_0()
                .px(px(16.0))
                .bg(rgb(p.canvas))
                .border_b_1()
                .border_color(rgb(p.line))
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(div().w(px(182.0)).flex_shrink_0().child(brand(false, p)))
                .child(
                    div().flex_1().max_w(px(540.0)).child(
                        Input::new(&self.search_input)
                            .prefix(icon(IconName::Search, 15.0, p.muted))
                            .suffix(kbd_badge("Ctrl K", p)),
                    ),
                )
                .child(div().flex_1())
                .child(
                    primary_button(
                        "toolbar-new",
                        t(lang, "新建条目"),
                        Some(IconName::Plus),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.record_activity();
                        this.open_new_entry(window, cx);
                    })),
                );

            let panes = div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(self.render_sidebar(p, cx))
                .child(self.render_list(&visible, active_id, p, cx))
                .child(self.render_inspector(active_id, p, cx));

            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .child(toolbar)
                .child(panes)
                .into_any_element()
        };

        let mut root = div()
            .id("keybox-root")
            .relative()
            .size_full()
            .bg(rgb(p.canvas))
            .text_color(rgb(p.ink))
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::handle_focus_search))
            .on_action(cx.listener(Self::handle_lock_vault))
            .on_action(cx.listener(Self::handle_close_overlay))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.record_activity();
                    cx.propagate();
                }),
            )
            .flex()
            .flex_col()
            .child(title_bar)
            .child(body);

        if let Some(overlay_el) = self.render_overlay(p, cx) {
            root = root.child(overlay_el);
        }

        if let Some((_, msg)) = &self.notice {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(20.0))
                    .right(px(20.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .bg(rgb(p.ink))
                    .text_color(rgb(p.surface))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(t(lang, msg)),
            );
        }

        root
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn format_timestamp(ts: u64) -> String {
    DateTime::from_timestamp(ts as i64, 0)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| ts.to_string())
}

#[cfg(any(debug_assertions, feature = "native-acceptance"))]
impl KeyBoxApp {
    pub(crate) fn smoke_input_matches(&self, cx: &App, submitted: bool) -> bool {
        if std::env::args().any(|a| a == "--appearance-smoke") {
            return self.appearance_modal.is_some();
        }
        if submitted {
            return self.entries.is_some();
        }
        self.unlock_view
            .as_ref()
            .is_some_and(|v| v.read(cx).password_value(cx) == "fixture123")
    }
}

#[cfg(test)]
mod input_tests {
    use super::KeyBoxApp;
    use crate::store::Store;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext, TestAppContext};
    use std::sync::Arc;

    #[gpui_kit::test]
    fn unlock_accepts_text_after_click(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open_in(dir.path().to_path_buf()).unwrap());
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = captured.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| KeyBoxApp::new(store, window, cx));
            *capture.borrow_mut() = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let view = captured.borrow().clone().unwrap();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        cx.update(|window, cx| {
            window.click("master-password", cx);
            window.input("fixture123", cx);
        });
        let value = view.read_with(cx, |app, cx| {
            app.unlock_view
                .as_ref()
                .unwrap()
                .read(cx)
                .password_value(cx)
        });
        assert_eq!(value, "fixture123");
        cx.update(|window, cx| {
            window.press("ctrl-a", cx);
            window.input("中文12", cx);
            window.press("backspace", cx);
        });
        assert_eq!(
            view.read_with(cx, |app, cx| app
                .unlock_view
                .as_ref()
                .unwrap()
                .read(cx)
                .password_value(cx)),
            "中文1"
        );
    }

    #[gpui_kit::test]
    fn delete_completion_does_not_reopen_a_locked_workspace(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open_in(dir.path().to_path_buf()).unwrap());
        store.open_vault("fixture123".into(), true).unwrap();
        let mut entry = crate::model::blank_entry(crate::model::Kind::Note);
        entry.title = "Fixture note".into();
        let id = entry.id;
        let entries = store.save_entry(entry).unwrap();
        let (view, cx) = cx.add_window_view(|window, cx| KeyBoxApp::new(store, window, cx));
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.on_unlocked(entries, window, cx);
                app.confirm_delete(id, window, cx);
                app.lock_vault(window, cx);
            });
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |app, _| app.entries.is_none()));
    }
}
