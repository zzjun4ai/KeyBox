use crate::appearance::Palette;
use crate::i18n::{t, Language};
use crate::icons::{self, APP_ICON_PRESETS, PRESET_PREFIX};
use crate::model::{blank_entry, Kind, KIND_LIST};
use crate::store::{Store, Summary};
use crate::ui::common::*;
use crate::vault::{Entry, Field};
use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

pub enum EditorEvent {
    Saved {
        entries: Vec<Summary>,
        id: Uuid,
        is_new: bool,
    },
    Close,
}

impl EventEmitter<EditorEvent> for EditorModal {}

enum ValueEditor {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

struct FieldRow {
    id: usize,
    is_default: bool,
    label_text: String,
    label_input: Option<Entity<InputState>>,
    value: ValueEditor,
    secret: bool,
}

pub struct EditorModal {
    store: Arc<Store>,
    entry_id: Uuid,
    favorite: bool,
    kind: Kind,
    is_new: bool,
    title_input: Entity<InputState>,
    fields: Vec<FieldRow>,
    next_field_id: usize,
    tags_input: Entity<InputState>,
    notes_input: Entity<TextareaState>,
    icon_value: Option<String>,
    icon_url_input: Entity<InputState>,
    show_preset_picker: bool,
    show_url_picker: bool,
    icon_busy: bool,
    busy: bool,
    error: String,
    language: Language,
    palette: Palette,
}

impl EditorModal {
    pub fn new(
        store: Arc<Store>,
        initial: Entry,
        is_new: bool,
        language: Language,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let kind = Kind::from_str(&initial.kind);
        let title_input =
            cx.new(|cx| InputState::new(window, cx).default_value(initial.title.clone()));
        title_input.update(cx, |s, cx| s.focus(window, cx));

        let tags_joined = initial.tags.join("，");
        let tags_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t(language, "使用逗号分隔"))
                .default_value(tags_joined)
        });
        let notes_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .default_value(initial.notes.clone())
        });
        let icon_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://example.com/favicon.png")
        });

        let mut modal = Self {
            store,
            entry_id: initial.id,
            favorite: initial.favorite,
            kind,
            is_new,
            title_input,
            fields: Vec::new(),
            next_field_id: 1,
            tags_input,
            notes_input,
            icon_value: initial.icon.clone(),
            icon_url_input,
            show_preset_picker: false,
            show_url_picker: false,
            icon_busy: false,
            busy: false,
            error: String::new(),
            language,
            palette,
        };
        modal.populate_fields(kind, &initial.fields, window, cx);
        modal
    }

    pub fn sync_style(&mut self, language: Language, palette: Palette) {
        self.language = language;
        self.palette = palette;
    }

    pub fn is_busy(&self) -> bool {
        self.busy || self.icon_busy
    }

    fn upload_icon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.icon_busy {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t(self.language, "选择图标图片").into()),
        });
        self.icon_busy = true;
        self.error.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let picked = receiver.await;
            let result = match picked {
                Ok(Ok(Some(paths))) if !paths.is_empty() => {
                    let path = paths[0].clone();
                    cx.background_executor()
                        .spawn(async move {
                            let bytes =
                                std::fs::read(&path).map_err(|_| "无法读取所选图片文件".to_owned())?;
                            icons::encode_image_bytes(&bytes)
                        })
                        .await
                        .map(Some)
                }
                Ok(Ok(_)) => Ok(None),
                _ => Err("无法打开文件选择器".to_owned()),
            };

            let _ = this.update_in(cx, |view, _, cx| {
                view.icon_busy = false;
                match result {
                    Ok(Some(uri)) => {
                        view.icon_value = Some(uri);
                        view.show_preset_picker = false;
                        view.show_url_picker = false;
                        view.error.clear();
                    }
                    Ok(None) => {}
                    Err(err) => {
                        view.error = err;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_url_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_url_picker = !self.show_url_picker;
        if self.show_url_picker {
            self.show_preset_picker = false;
            if self.icon_url_input.read(cx).value().trim().is_empty() {
                let website = self
                    .collect_fields(cx)
                    .into_iter()
                    .find(|f| !f.secret && !f.value.is_empty() && f.label == "网址")
                    .map(|f| f.value.clone())
                    .unwrap_or_default();
                if let Some(fav_url) = icons::favicon_url_for(&website) {
                    self.icon_url_input
                        .update(cx, |s, cx| s.set_value(fav_url, window, cx));
                }
            }
        }
        cx.notify();
    }

    fn fetch_icon_from_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.icon_busy {
            return;
        }
        let url = self.icon_url_input.read(cx).value().to_string();
        if url.trim().is_empty() {
            self.error = "请输入有效的图片 URL".into();
            cx.notify();
            return;
        }
        self.icon_busy = true;
        self.error.clear();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { icons::fetch_and_encode_url(&url) })
                .await;
            let _ = this.update_in(cx, |view, _, cx| {
                view.icon_busy = false;
                match result {
                    Ok(uri) => {
                        view.icon_value = Some(uri);
                        view.show_url_picker = false;
                        view.error.clear();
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

    fn populate_fields(
        &mut self,
        kind: Kind,
        fields: &[Field],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_count = kind.default_fields().len();
        self.fields.clear();
        for (index, field) in fields.iter().enumerate() {
            let is_default = index < default_count;
            let row = self.make_row(
                is_default,
                field.label.clone(),
                field.value.clone(),
                field.secret,
                window,
                cx,
            );
            self.fields.push(row);
        }
    }

    fn make_row(
        &mut self,
        is_default: bool,
        label: String,
        value: String,
        secret: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FieldRow {
        let id = self.next_field_id;
        self.next_field_id += 1;
        let is_multiline = label == "私钥" || label == "公钥";
        let label_input = if is_default {
            None
        } else {
            let placeholder = t(self.language, "字段名称");
            let initial_label = label.clone();
            Some(cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(initial_label)
            }))
        };

        let value_editor = if is_multiline {
            ValueEditor::Multi(
                cx.new(|cx| TextareaState::new(window, cx).rows(4).default_value(value)),
            )
        } else {
            ValueEditor::Single(cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(secret)
                    .default_value(value)
            }))
        };

        FieldRow {
            id,
            is_default,
            label_text: label,
            label_input,
            value: value_editor,
            secret,
        }
    }

    fn collect_fields(&self, cx: &App) -> Vec<Field> {
        self.fields
            .iter()
            .map(|row| {
                let label = if let Some(input) = &row.label_input {
                    input.read(cx).value().to_string()
                } else {
                    row.label_text.clone()
                };
                let value = match &row.value {
                    ValueEditor::Single(input) => input.read(cx).value().to_string(),
                    ValueEditor::Multi(area) => area.read(cx).value().to_string(),
                };
                Field {
                    label,
                    value,
                    secret: row.secret,
                }
            })
            .collect()
    }

    fn change_kind(&mut self, next_kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_new || self.kind == next_kind || self.busy {
            return;
        }
        let current = self.collect_fields(cx);
        let mut merged: Vec<Field> = blank_entry(next_kind)
            .fields
            .clone()
            .into_iter()
            .map(|def| {
                current
                    .iter()
                    .find(|old| old.label == def.label)
                    .cloned()
                    .unwrap_or(def)
            })
            .collect();
        for old in current {
            if !old.value.is_empty() && !merged.iter().any(|f| f.label == old.label) {
                merged.push(old);
            }
        }
        self.kind = next_kind;
        self.populate_fields(next_kind, &merged, window, cx);
        cx.notify();
    }

    fn add_custom_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.make_row(false, String::new(), String::new(), true, window, cx);
        self.fields.push(row);
        cx.notify();
    }

    fn remove_field(&mut self, row_id: usize, cx: &mut Context<Self>) {
        self.fields.retain(|r| r.id != row_id);
        cx.notify();
    }

    fn toggle_secret(
        &mut self,
        row_id: usize,
        secret: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self.fields.iter_mut().find(|r| r.id == row_id) {
            row.secret = secret;
            if let ValueEditor::Single(input) = &row.value {
                input.update(cx, |s, cx| s.set_masked(secret, window, cx));
            }
        }
        cx.notify();
    }

    fn generate_for_row(&mut self, row_id: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.store.generate_password(24, true) {
            Ok(pwd) => {
                if let Some(row) = self.fields.iter().find(|r| r.id == row_id) {
                    if let ValueEditor::Single(input) = &row.value {
                        input.update(cx, |s, cx| s.set_value(pwd, window, cx));
                    }
                }
                self.error.clear();
            }
            Err(err) => {
                self.error = err;
            }
        }
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let title = self.title_input.read(cx).value().to_string();
        let fields = self.collect_fields(cx);
        let raw_tags = self.tags_input.read(cx).value().to_string();
        let mut seen = HashSet::new();
        let mut tags = Vec::new();
        for part in raw_tags.split([',', '，']) {
            let trimmed = part.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
                tags.push(trimmed.to_owned());
            }
        }
        let notes = self.notes_input.read(cx).value().to_string();

        let entry = Entry {
            id: self.entry_id,
            kind: self.kind.as_str().to_owned(),
            title,
            fields,
            tags,
            notes,
            favorite: self.favorite,
            updated_at: 0,
            icon: self.icon_value.clone(),
        };

        self.busy = true;
        self.error.clear();
        cx.notify();

        let store = self.store.clone();
        let id = self.entry_id;
        let is_new = self.is_new;

        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { store.save_entry(entry) })
                .await;

            let _ = this.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(entries) => {
                        cx.emit(EditorEvent::Saved {
                            entries,
                            id,
                            is_new,
                        });
                    }
                    Err(err) => {
                        view.error = err;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
}

impl Render for EditorModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let lang = self.language;
        let busy = self.busy;

        let mut body = div()
            .id("editor-body")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0));

        // Kind selector
        let mut kind_grid = div().flex().flex_wrap().gap(px(6.0));
        for kind in KIND_LIST {
            let selected = self.kind == kind;
            let disabled = !self.is_new || busy;
            let mut pill = div()
                .id(SharedString::from(format!("kind-opt-{}", kind.as_str())))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(12.5));

            if selected {
                pill = pill
                    .bg(rgb(p.selection))
                    .border_color(rgb(p.accent))
                    .text_color(rgb(p.selection_ink))
                    .font_weight(FontWeight::BOLD);
            } else {
                pill = pill
                    .bg(rgb(p.surface))
                    .border_color(rgb(p.line))
                    .text_color(rgb(p.ink));
                if !disabled {
                    pill = pill.cursor_pointer().hover(move |s| s.bg(rgb(p.hover)));
                }
            }
            if disabled && !selected {
                pill = pill.opacity(0.45);
            }

            let ic_color = if selected { p.selection_ink } else { p.muted };
            pill = pill
                .child(icon(kind_icon(kind), 14.0, ic_color))
                .child(t(lang, kind.label()));

            if !disabled {
                pill = pill.on_click(cx.listener(move |this, _, window, cx| {
                    this.change_kind(kind, window, cx);
                }));
            }
            kind_grid = kind_grid.child(pill);
        }

        let title_preview = self.title_input.read(cx).value().to_string();
        let website_hint = self
            .collect_fields(cx)
            .into_iter()
            .find(|f| {
                !f.secret
                    && !f.value.is_empty()
                    && matches!(f.label.as_str(), "网址" | "服务" | "端点")
            })
            .map(|f| f.value.clone())
            .unwrap_or_default();
        let effective_icon = self.icon_value.clone().or_else(|| {
            icons::match_preset(&title_preview, &website_hint)
                .map(|preset| format!("{PRESET_PREFIX}{}", preset.id))
        });
        let has_custom_icon = self.icon_value.is_some();
        let icon_disabled = busy || self.icon_busy;

        let mut icon_section = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field_label(t(lang, "图标"), p))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(tile(
                        self.kind.as_str(),
                        &title_preview,
                        effective_icon.as_deref(),
                        42.0,
                        false,
                    ))
                    .child(
                        secondary_button(
                            "icon-upload",
                            if self.icon_busy {
                                t(lang, "处理中…")
                            } else {
                                t(lang, "上传图片")
                            },
                            Some(IconName::ImagePlus),
                            icon_disabled,
                            p,
                        )
                        .h(px(32.0))
                        .px(px(10.0))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy && !this.icon_busy {
                                this.upload_icon(window, cx);
                            }
                        })),
                    )
                    .child(
                        secondary_button(
                            "icon-presets",
                            t(lang, "常用图标"),
                            Some(IconName::LayoutGrid),
                            icon_disabled,
                            p,
                        )
                        .h(px(32.0))
                        .px(px(10.0))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.busy && !this.icon_busy {
                                this.show_preset_picker = !this.show_preset_picker;
                                if this.show_preset_picker {
                                    this.show_url_picker = false;
                                }
                                cx.notify();
                            }
                        })),
                    )
                    .child(
                        secondary_button(
                            "icon-url-toggle",
                            t(lang, "从网址获取"),
                            Some(IconName::Globe),
                            icon_disabled,
                            p,
                        )
                        .h(px(32.0))
                        .px(px(10.0))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy && !this.icon_busy {
                                this.toggle_url_picker(window, cx);
                            }
                        })),
                    )
                    .when(has_custom_icon, |el| {
                        el.child(
                            text_button(
                                "icon-reset",
                                t(lang, "恢复默认"),
                                None,
                                p.muted,
                                icon_disabled,
                                p,
                            )
                            .h(px(32.0))
                            .text_size(px(12.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.busy && !this.icon_busy {
                                    this.icon_value = None;
                                    cx.notify();
                                }
                            })),
                        )
                    }),
            );

        if self.show_preset_picker {
            let mut preset_grid = div()
                .p(px(10.0))
                .rounded(px(10.0))
                .bg(rgb(p.canvas))
                .border_1()
                .border_color(rgb(p.line))
                .flex()
                .flex_wrap()
                .gap(px(6.0));
            for preset in APP_ICON_PRESETS {
                let preset_val = format!("{PRESET_PREFIX}{}", preset.id);
                let is_selected = self.icon_value.as_deref() == Some(preset_val.as_str());
                let mut cell = div()
                    .id(SharedString::from(format!("preset-{}", preset.id)))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .border_1()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_size(px(12.0));
                if is_selected {
                    cell = cell
                        .bg(rgb(p.selection))
                        .border_color(rgb(p.accent))
                        .text_color(rgb(p.selection_ink));
                } else {
                    cell = cell
                        .bg(rgb(p.surface))
                        .border_color(rgb(p.line))
                        .text_color(rgb(p.ink))
                        .hover(move |s| s.bg(rgb(p.hover)));
                }
                cell = cell
                    .child(tile("custom", "", Some(&preset_val), 22.0, false))
                    .child(preset.label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.icon_value = Some(preset_val.clone());
                        this.show_preset_picker = false;
                        cx.notify();
                    }));
                preset_grid = preset_grid.child(cell);
            }
            icon_section = icon_section.child(preset_grid);
        }

        if self.show_url_picker {
            icon_section = icon_section.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.icon_url_input).disabled(icon_disabled)),
                    )
                    .child(
                        primary_button(
                            "icon-url-fetch",
                            t(lang, "获取并保存"),
                            None,
                            icon_disabled,
                            p,
                        )
                        .h(px(34.0))
                        .text_size(px(12.5))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.busy && !this.icon_busy {
                                this.fetch_icon_from_url(window, cx);
                            }
                        })),
                    ),
            );
        }

        body = body
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(t(lang, "类型"), p))
                    .child(kind_grid),
            )
            .child(icon_section)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(t(lang, "名称"), p))
                    .child(Input::new(&self.title_input).disabled(busy)),
            );

        // Fields
        for row in &self.fields {
            let row_id = row.id;
            let mut block = div().flex().flex_col().gap(px(6.0));

            if let Some(label_input) = &row.label_input {
                block = block.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(Input::new(label_input).disabled(busy)))
                        .child(
                            Checkbox::new(SharedString::from(format!("field-secret-{row_id}")))
                                .label(t(lang, "隐藏"))
                                .checked(row.secret)
                                .disabled(busy)
                                .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                                    this.toggle_secret(row_id, *checked, window, cx);
                                })),
                        )
                        .child(
                            icon_button(
                                SharedString::from(format!("field-rm-{row_id}")),
                                IconName::Trash,
                                p.danger,
                                busy,
                                p,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if !this.busy {
                                        this.remove_field(row_id, cx);
                                    }
                                },
                            )),
                        ),
                );
            }

            let field_title = if row.is_default {
                t(lang, &row.label_text)
            } else {
                t(lang, "字段值")
            };
            let can_generate = row.label_text == "密码" || row.label_text == "口令";

            let value_widget = match &row.value {
                ValueEditor::Single(input) => {
                    let widget = if row.secret {
                        Input::new(input).mask_toggle().disabled(busy)
                    } else {
                        Input::new(input).disabled(busy)
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(widget))
                        .when(can_generate, |el| {
                            el.child(
                                icon_button(
                                    SharedString::from(format!("field-gen-{row_id}")),
                                    IconName::RefreshCw,
                                    p.muted,
                                    busy,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        if !this.busy {
                                            this.generate_for_row(row_id, window, cx);
                                        }
                                    },
                                )),
                            )
                        })
                        .into_any_element()
                }
                ValueEditor::Multi(area) => Textarea::new(area)
                    .h(px(96.0))
                    .disabled(busy)
                    .into_any_element(),
            };

            block = block.child(field_label(field_title, p)).child(value_widget);

            body = body.child(block);
        }

        body = body
            .child(
                div().flex().child(
                    text_button(
                        "editor-add-field",
                        t(lang, "添加自定义字段"),
                        Some(IconName::Plus),
                        p.accent_text,
                        busy,
                        p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        if !this.busy {
                            this.add_custom_field(window, cx);
                        }
                    })),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(t(lang, "标签"), p))
                    .child(Input::new(&self.tags_input).disabled(busy)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field_label(t(lang, "备注"), p))
                    .child(Textarea::new(&self.notes_input).h(px(80.0)).disabled(busy)),
            );

        if !self.error.is_empty() {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .text_color(rgb(p.danger))
                    .child(t(lang, &self.error)),
            );
        }

        let header_title = if self.is_new {
            t(lang, "新建条目")
        } else {
            t(lang, "编辑条目")
        };
        let save_label = if busy {
            t(lang, "保存中…")
        } else {
            t(lang, "保存条目")
        };

        div()
            .w(px(560.0))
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
                            .child(header_title),
                    )
                    .child(
                        icon_button("editor-close", IconName::X, p.muted, busy, p).on_click(
                            cx.listener(|this, _, _, cx| {
                                if !this.busy {
                                    cx.emit(EditorEvent::Close);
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
                        secondary_button("editor-cancel", t(lang, "取消"), None, busy, p).on_click(
                            cx.listener(|this, _, _, cx| {
                                if !this.busy {
                                    cx.emit(EditorEvent::Close);
                                }
                            }),
                        ),
                    )
                    .child(
                        primary_button("editor-save", save_label, None, busy, p).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.save(window, cx);
                            }),
                        ),
                    ),
            )
    }
}
