pub mod actions;
pub mod appearance_dialog;
pub mod assets;
pub mod common;
pub mod editor;
pub mod generator;
pub mod keymap;
pub mod shell;
pub mod sync_dialog;
pub mod theme;
pub mod unlock;
pub mod views;

use crate::appearance::{Appearance, Palette};
#[cfg(not(test))]
use crate::bridge::tokio_bridge::spawn_tokio;
use crate::i18n::{t, t_args};
use crate::infra::paths::{AppPaths, WindowState, APP_IDENTIFIER};
use crate::infra::updater::GhRelease;
#[cfg(not(test))]
use crate::infra::updater::{
    self, CheckResult, UpdaterConfig, DEFAULT_GITHUB_OWNER, DEFAULT_GITHUB_REPO,
};
use crate::model::{blank_entry, Filter, Kind};
use crate::store::{Store, Summary};
use crate::ui::actions::{
    CheckUpdates, CloseOverlay, FocusSearch, LockVault, NewEntry, OpenSettings, TriggerSync,
};
use crate::ui::appearance_dialog::{AppearanceEvent, AppearanceModal};
use crate::ui::common::*;
use crate::ui::editor::{EditorEvent, EditorModal};
use crate::ui::generator::{GeneratorEvent, GeneratorModal};
use crate::ui::sync_dialog::{SyncEvent, SyncModal};
use crate::ui::theme::{apply_theme, palette_for};
use crate::ui::unlock::{UnlockEvent, UnlockView};
use crate::ui::views::update_dialog::{UpdateEvent, UpdateModal};
use crate::vault::Entry;
use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub(crate) enum Overlay {
    Editor(Entity<EditorModal>),
    Generator(Entity<GeneratorModal>),
    Sync(Entity<SyncModal>),
    Updater(Entity<UpdateModal>),
    Remove {
        entry: Entry,
        deleting: bool,
        error: String,
    },
}

pub(crate) struct AutoSyncStatus {
    pub(crate) message: String,
    pub(crate) reason: String,
    pub(crate) failed: bool,
}

pub struct KeyBoxApp {
    pub(crate) store: Arc<Store>,
    pub(crate) paths: AppPaths,
    pub(crate) is_portable: bool,
    focus_handle: FocusHandle,
    pub(crate) appearance: Appearance,
    vault_exists: Option<bool>,
    boot_error: String,
    locking: bool,
    session_generation: u64,
    lock_error: String,

    unlock_view: Option<Entity<UnlockView>>,
    appearance_modal: Option<Entity<AppearanceModal>>,

    // Workspace state (Some when unlocked)
    pub(crate) entries: Option<Vec<Summary>>,
    pub(crate) filter: Filter,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) selected_id: Option<Uuid>,
    pub(crate) detail: Option<Entry>,
    pub(crate) detail_error: String,
    pub(crate) revealed_fields: HashSet<usize>,
    otp_period: u64,
    pub(crate) otp_code: Option<(u64, String)>,
    pub(crate) otp_error: String,
    pub(crate) clock_secs: u64,

    pub(crate) overlay: Option<Overlay>,
    notice: Option<(u64, String)>,
    notice_seq: u64,

    // Auto-sync state
    pub(crate) sync_label: String,
    pub(crate) auto_sync_status: AutoSyncStatus,
    pub(crate) auto_sync_busy: bool,
    auto_sync_running: bool,
    auto_sync_queued: bool,
    auto_sync_blocked: bool,
    auto_sync_last_tick: Instant,
    auto_sync_dirty: bool,
    auto_sync_dirty_at: Instant,

    // Updater state
    pub(crate) available_update_tag: Option<String>,
    update_candidates: Vec<GhRelease>,

    // Idle auto-lock
    last_activity: Instant,

    _subscriptions: Vec<Subscription>,
}

impl KeyBoxApp {
    #[allow(dead_code)]
    pub fn new(store: Arc<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::from_unified_root(
            APP_IDENTIFIER.to_string(),
            store.data_dir().to_path_buf(),
            false,
        )
        .unwrap_or_else(|_| AppPaths {
            app_id: APP_IDENTIFIER.to_string(),
            root_dir: store.data_dir().to_path_buf(),
            config_dir: store.data_dir().join("config"),
            themes_dir: store.data_dir().join("themes"),
            state_dir: store.data_dir().join("state"),
            cache_dir: store.data_dir().join("cache"),
            logs_dir: store.data_dir().join("logs"),
            updates_dir: store.data_dir().join("updates"),
            is_portable: false,
        });
        Self::new_with_paths(store, paths, window, cx)
    }

    pub fn new_with_paths(
        store: Arc<Store>,
        paths: AppPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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

        let is_portable = paths.is_portable;
        let window_state_path = paths.window_state_file();
        let bounds_sub = cx.observe_window_bounds(window, move |_, window, _| {
            let bounds = window.bounds();
            let state = WindowState {
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
                maximized: window.is_maximized(),
            };
            state.save(&window_state_path);
        });
        subscriptions.push(bounds_sub);

        let now = now_secs();
        let app = Self {
            store,
            paths: paths.clone(),
            is_portable,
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
            available_update_tag: None,
            update_candidates: Vec::new(),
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

        // Background GitHub Release check (non-blocking via 2-thread TokioBridge, skips during unit tests)
        #[cfg(not(test))]
        {
            let cfg_path = paths.updater_file();
            let cfg = UpdaterConfig::load(&cfg_path);
            if cfg.auto_check {
                let this = cx.entity().downgrade();
                cx.spawn(async move |_, cx| {
                    let result = spawn_tokio(async move {
                        updater::fetch_candidate_releases(
                            DEFAULT_GITHUB_OWNER,
                            DEFAULT_GITHUB_REPO,
                            env!("CARGO_PKG_VERSION"),
                            &cfg,
                        )
                        .await
                    })
                    .await;
                    if let Ok(Ok(CheckResult::Available(list, etag))) = result {
                        let _ = this.update(cx, |app, cx| {
                            if let Some(tag) = etag {
                                let mut updated_cfg = UpdaterConfig::load(&cfg_path);
                                updated_cfg.last_etag = Some(tag);
                                let _ = updated_cfg.save(&cfg_path);
                            }
                            app.available_update_tag = list.first().map(|r| r.tag_name.clone());
                            app.update_candidates = list;
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }

        app
    }

    pub(crate) fn record_activity(&mut self) {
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
            Some(Overlay::Updater(m)) => m.update(cx, |v, cx| {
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

    pub(crate) fn lock_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn refresh_detail_if_needed(&mut self, cx: &mut Context<Self>) {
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

    pub(crate) fn trigger_auto_sync(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn open_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn open_new_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = match self.filter {
            Filter::Kind(k) => k,
            _ => Kind::Login,
        };
        self.open_editor(blank_entry(kind), true, window, cx);
    }

    pub(crate) fn open_editor(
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

    pub(crate) fn open_generator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn open_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn open_updater(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = palette_for(self.appearance.theme, window);
        let paths = self.paths.clone();
        let lang = self.appearance.language;
        let candidates = self.update_candidates.clone();
        let modal =
            cx.new(|cx| UpdateModal::new(paths, lang, palette, candidates, window, cx));
        let sub = cx.subscribe_in(&modal, window, |this, _, ev: &UpdateEvent, _, cx| {
            match ev {
                UpdateEvent::Close => {
                    this.overlay = None;
                    cx.notify();
                }
                UpdateEvent::AvailableTag(tag) => {
                    this.available_update_tag = tag.clone();
                    cx.notify();
                }
            }
        });
        self._subscriptions.push(sub);
        self.overlay = Some(Overlay::Updater(modal));
        cx.notify();
    }

    pub(crate) fn toggle_favorite(&mut self, mut entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(crate) fn copy_field(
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
            Some(Overlay::Updater(_)) => true,
            Some(Overlay::Remove { deleting, .. }) => !*deleting,
            None => false,
        };
        if can_close {
            self.overlay = None;
            cx.notify();
        }
    }

    fn handle_new_entry(&mut self, _: &NewEntry, window: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_some() && self.overlay.is_none() && self.appearance_modal.is_none() {
            self.record_activity();
            self.open_new_entry(window, cx);
        }
    }

    fn handle_open_settings(
        &mut self,
        _: &OpenSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.appearance_modal.is_none() {
            self.record_activity();
            self.open_appearance(window, cx);
        }
    }

    fn handle_trigger_sync(
        &mut self,
        _: &TriggerSync,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.entries.is_some() && !self.auto_sync_busy {
            self.record_activity();
            self.trigger_auto_sync(true, window, cx);
        }
    }

    fn handle_check_updates(
        &mut self,
        _: &CheckUpdates,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlay.is_none() && self.appearance_modal.is_none() {
            self.record_activity();
            self.open_updater(window, cx);
        }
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
                Overlay::Updater(m) => m.clone().into_any_element(),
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

        let title_bar = shell::titlebar::render_titlebar(self, p, is_unlocked, window, cx);
        let theme = cx.theme();
        let canvas_bg = theme.background;
        let surface_bg = theme.secondary;
        let border_color = theme.border;
        let ink = theme.foreground;
        let muted = theme.muted_foreground;
        let danger = theme.danger;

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
                .bg(canvas_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(360.0))
                        .p(px(24.0))
                        .rounded(px(8.0))
                        .bg(surface_bg)
                        .border_1()
                        .border_color(border_color)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(brand(false, p))
                        .child(
                            div()
                                .text_color(if is_err { danger } else { muted })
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

            let panes = div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(shell::sidebar::render_sidebar(self, p, cx))
                .child(views::entry_list::render_entry_list(
                    self, &visible, active_id, cx,
                ))
                .child(views::inspector::render_inspector(self, active_id, p, cx));

            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .child(panes)
                .into_any_element()
        };

        let status_bar = shell::status_bar::render_status_bar(self, cx);

        let mut root = div()
            .id("keybox-root")
            .relative()
            .size_full()
            .bg(canvas_bg)
            .text_color(ink)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::handle_focus_search))
            .on_action(cx.listener(Self::handle_lock_vault))
            .on_action(cx.listener(Self::handle_close_overlay))
            .on_action(cx.listener(Self::handle_new_entry))
            .on_action(cx.listener(Self::handle_open_settings))
            .on_action(cx.listener(Self::handle_trigger_sync))
            .on_action(cx.listener(Self::handle_check_updates))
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
            .child(body)
            .child(status_bar);

        if let Some(overlay_el) = self.render_overlay(p, cx) {
            root = root.child(overlay_el);
        }

        if let Some((_, msg)) = &self.notice {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(32.0))
                    .right(px(16.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .bg(ink)
                    .text_color(surface_bg)
                    .text_size(px(13.0))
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

pub(crate) fn format_timestamp(ts: u64) -> String {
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

    #[gpui_kit::test]
    fn clicking_new_item_button_in_merged_header_opens_editor(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open_in(dir.path().to_path_buf()).unwrap());
        let entries = store.open_vault("fixture123".into(), true).unwrap();
        let captured = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = captured.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| KeyBoxApp::new(store, window, cx));
            view.update(cx, |app, cx| {
                app.on_unlocked(entries, window, cx);
            });
            *capture.borrow_mut() = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let view = captured.borrow().clone().unwrap();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.click("toolbar-new", cx);
        });
        assert!(view.read_with(cx, |app, _| app.overlay.is_some()));
    }
}
