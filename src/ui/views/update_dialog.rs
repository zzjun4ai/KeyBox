use crate::appearance::Palette;
use crate::bridge::tokio_bridge::spawn_tokio;
use crate::i18n::{t, Language};
use crate::infra::paths::AppPaths;
use crate::infra::updater::{
    self, CheckResult, GhRelease, UpdateChannel, UpdaterConfig, DEFAULT_GITHUB_OWNER,
    DEFAULT_GITHUB_REPO,
};
use crate::ui::common::{icon_button, primary_button, secondary_button, text_button};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone, Debug)]
pub enum UpdateEvent {
    Close,
    AvailableTag(Option<String>),
}

pub struct UpdateModal {
    paths: AppPaths,
    lang: Language,
    palette: Palette,
    config: UpdaterConfig,
    mirror_input: Entity<InputState>,
    checking: bool,
    downloading: bool,
    download_progress: Option<(u64, u64)>,
    candidates: Vec<GhRelease>,
    selected_idx: usize,
    status_text: SharedString,
    error_text: String,
    active_task: Option<Task<()>>,
}

impl EventEmitter<UpdateEvent> for UpdateModal {}

impl UpdateModal {
    pub fn new(
        paths: AppPaths,
        lang: Language,
        palette: Palette,
        initial_candidates: Vec<GhRelease>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = UpdaterConfig::load(&paths.updater_file());
        let initial_mirror = config.mirror_prefix.clone().unwrap_or_default();
        let mirror_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://gh-proxy.example.com/ (可选)")
                .default_value(initial_mirror)
        });
        let status_text: SharedString = if initial_candidates.is_empty() {
            format!("当前版本 v{}，点击下方按钮检查 GitHub 更新", env!("CARGO_PKG_VERSION")).into()
        } else {
            format!("发现 {} 个可用新版本", initial_candidates.len()).into()
        };

        let mut modal = Self {
            paths,
            lang,
            palette,
            config,
            mirror_input,
            checking: false,
            downloading: false,
            download_progress: None,
            candidates: initial_candidates,
            selected_idx: 0,
            status_text,
            error_text: String::new(),
            active_task: None,
        };
        if modal.candidates.is_empty() {
            modal.check_now(cx);
        }
        modal
    }

    pub fn sync_style(&mut self, lang: Language, palette: Palette) {
        self.lang = lang;
        self.palette = palette;
    }

    fn save_config(&mut self, cx: &App) {
        let mirror = self.mirror_input.read(cx).value().trim().to_string();
        self.config.mirror_prefix = (!mirror.is_empty()).then_some(mirror);
        let _ = self.config.save(&self.paths.updater_file());
    }

    fn check_now(&mut self, cx: &mut Context<Self>) {
        if self.checking || self.downloading {
            return;
        }
        self.save_config(cx);
        self.checking = true;
        self.error_text.clear();
        self.status_text = "正在检查 GitHub Releases…".into();
        cx.notify();

        let mut cfg = self.config.clone();
        cfg.last_etag = None; // 手动检查强制拉取最新列表
        let cfg_path = self.paths.updater_file();
        let this = cx.entity().downgrade();

        let task = cx.spawn(async move |_, cx| {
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

            let _ = this.update(cx, |modal, cx| {
                modal.checking = false;
                match result {
                    Ok(Ok(CheckResult::Available(list, etag))) => {
                        if let Some(tag) = etag {
                            modal.config.last_etag = Some(tag);
                            let _ = modal.config.save(&cfg_path);
                        }
                        let latest_tag = list.first().map(|r| r.tag_name.clone());
                        modal.status_text = format!("发现 {} 个可用更新", list.len()).into();
                        modal.candidates = list;
                        modal.selected_idx = 0;
                        cx.emit(UpdateEvent::AvailableTag(latest_tag));
                    }
                    Ok(Ok(CheckResult::UpToDate | CheckResult::NotModified)) => {
                        modal.candidates.clear();
                        modal.status_text =
                            format!("已是最新版本 (v{})", env!("CARGO_PKG_VERSION")).into();
                        cx.emit(UpdateEvent::AvailableTag(None));
                    }
                    Ok(Err(err)) => {
                        modal.error_text = err.to_string();
                    }
                    Err(join_err) => {
                        modal.error_text = format!("检查任务中断: {join_err}");
                    }
                }
                cx.notify();
            });
        });

        self.active_task = Some(task);
    }

    fn skip_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(release) = self.candidates.get(self.selected_idx) {
            let tag = release.tag_name.clone();
            if !self.config.skipped_versions.contains(&tag) {
                self.config.skipped_versions.push(tag);
            }
            self.save_config(cx);
            self.candidates.remove(self.selected_idx);
            self.selected_idx = 0;
            let next_tag = self.candidates.first().map(|r| r.tag_name.clone());
            cx.emit(UpdateEvent::AvailableTag(next_tag));
            self.status_text = "已跳过该版本".into();
            cx.notify();
        }
    }

    fn download_selected(&mut self, cx: &mut Context<Self>) {
        if self.downloading || self.checking {
            return;
        }
        let Some(release) = self.candidates.get(self.selected_idx).cloned() else {
            return;
        };
        let Some(asset) = updater::match_platform_asset(&release).cloned() else {
            self.error_text = "当前平台未找到对应的安装包资产".to_string();
            cx.notify();
            return;
        };

        self.save_config(cx);
        self.downloading = true;
        self.error_text.clear();
        self.download_progress = Some((0, asset.size));
        self.status_text = format!("正在下载 {}…", asset.name).into();
        cx.notify();

        let mirror = self.config.mirror_prefix.clone();
        let dest_path = self.paths.updates_staging_dir().join(&asset.name);
        let backup_dir = self.paths.updates_backup_dir();
        let is_raw_exe = asset.name.ends_with(".exe");
        let this = cx.entity().downgrade();

        let task = cx.spawn(async move |_, cx| {
            let result = spawn_tokio(async move {
                updater::download_and_verify(
                    &asset.browser_download_url,
                    mirror.as_deref(),
                    &dest_path,
                    None,
                    |_, _| {},
                )
                .await?;
                if is_raw_exe {
                    updater::apply_binary_update(&dest_path, &backup_dir)?;
                    Ok::<String, updater::UpdateError>(
                        "更新已原子替换，请重启 KeyBox 生效".to_string(),
                    )
                } else {
                    Ok::<String, updater::UpdateError>(format!(
                        "更新包已下载并校验完成：{}",
                        dest_path.display()
                    ))
                }
            })
            .await;

            let _ = this.update(cx, |modal, cx| {
                modal.downloading = false;
                modal.download_progress = None;
                match result {
                    Ok(Ok(msg)) => modal.status_text = msg.into(),
                    Ok(Err(err)) => modal.error_text = err.to_string(),
                    Err(e) => modal.error_text = format!("下载任务中断: {e}"),
                }
                cx.notify();
            });
        });

        self.active_task = Some(task);
    }
}

impl Render for UpdateModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let p = self.palette;
        let lang = self.lang;
        let busy = self.checking || self.downloading;
        let selected = self.candidates.get(self.selected_idx);

        let channel_btn = |id: &'static str, ch: UpdateChannel, label: &'static str| {
            let active = self.config.channel == ch;
            div()
                .id(id)
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .text_size(px(12.0))
                .bg(if active {
                    theme.list_active
                } else {
                    theme.muted
                })
                .text_color(if active {
                    theme.accent_foreground
                } else {
                    theme.muted_foreground
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !busy && this.config.channel != ch {
                        this.config.channel = ch;
                        this.save_config(cx);
                        this.check_now(cx);
                    }
                }))
        };

        div()
            .w(px(520.0))
            .max_w_full()
            .rounded(px(8.0))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.foreground)
                                    .child("软件更新"),
                            )
                            .child(channel_btn("ch-stable", UpdateChannel::Stable, "Stable"))
                            .child(channel_btn("ch-beta", UpdateChannel::Beta, "Beta")),
                    )
                    .child(
                        icon_button("upd-close", IconName::X, p.muted, busy, p).on_click(
                            cx.listener(|_, _, _, cx| cx.emit(UpdateEvent::Close)),
                        ),
                    ),
            )
            .child(
                div()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(theme.muted_foreground)
                            .child(self.status_text.clone()),
                    )
                    .when_some(selected, |el, rel| {
                        let notes = rel
                            .body
                            .as_deref()
                            .unwrap_or("无更新日志")
                            .trim()
                            .to_string();
                        let asset_info = updater::match_platform_asset(rel)
                            .map(|a| format!("{} ({:.2} MB)", a.name, a.size as f64 / 1_048_576.0))
                            .unwrap_or_else(|| "未匹配到当前平台资产".to_string());
                        el.child(
                            div()
                                .p(px(12.0))
                                .rounded(px(6.0))
                                .bg(theme.background)
                                .border_1()
                                .border_color(theme.border)
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(14.0))
                                                .text_color(theme.foreground)
                                                .child(
                                                    rel.name
                                                        .clone()
                                                        .filter(|s| !s.trim().is_empty())
                                                        .unwrap_or_else(|| rel.tag_name.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family("Consolas")
                                                .text_size(px(11.0))
                                                .text_color(theme.muted_foreground)
                                                .child(asset_info),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("upd-notes")
                                        .max_h(px(160.0))
                                        .overflow_y_scroll()
                                        .text_size(px(12.0))
                                        .text_color(theme.muted_foreground)
                                        .child(notes),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child("下载镜像前缀（可选）"),
                            )
                            .child(Input::new(&self.mirror_input).cleanable(true)),
                    )
                    .when(!self.error_text.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.danger)
                                .child(self.error_text.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div().when(selected.is_some(), |el| {
                            el.child(
                                text_button("upd-skip", "跳过此版本", None, p.muted, busy, p)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.skip_selected(cx);
                                    })),
                            )
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                secondary_button(
                                    "upd-recheck",
                                    if self.checking {
                                        "检查中…"
                                    } else {
                                        "重新检查"
                                    },
                                    Some(IconName::RefreshCw),
                                    busy,
                                    p,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.check_now(cx);
                                })),
                            )
                            .when(selected.is_some(), |el| {
                                el.child(
                                    primary_button(
                                        "upd-install",
                                        if self.downloading {
                                            "下载中…"
                                        } else {
                                            "下载并更新"
                                        },
                                        Some(IconName::ArrowDownToLine),
                                        busy,
                                        p,
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.download_selected(cx);
                                    })),
                                )
                            })
                            .when(selected.is_none(), |el| {
                                el.child(
                                    primary_button("upd-ok", t(lang, "关闭"), None, busy, p)
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(UpdateEvent::Close);
                                        })),
                                )
                            }),
                    ),
            )
    }
}
