use crate::appearance::Palette;
use crate::icons;
use crate::model::Kind;
use crate::ui::assets::LOGO_ASSET_PATH;
use gpui_kit::assets::IconName;
use gpui_kit::*;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

const IMAGE_CACHE_MAX_ITEMS: usize = 128;

struct BoundedImageCache {
    map: HashMap<[u8; 32], Option<Arc<Image>>>,
    order: VecDeque<[u8; 32]>,
    capacity: usize,
}

impl BoundedImageCache {
    fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::with_capacity(capacity.min(64)),
            order: VecDeque::with_capacity(capacity.min(64)),
            capacity: capacity.max(1),
        }
    }

    fn get_or_insert_with(
        &mut self,
        key: [u8; 32],
        decode: impl FnOnce() -> Option<Arc<Image>>,
    ) -> Option<Arc<Image>> {
        if let Some(entry) = self.map.get(&key) {
            return entry.clone();
        }
        if self.map.len() >= self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.map.remove(&evicted);
            }
        }
        let image = decode();
        self.map.insert(key, image.clone());
        self.order.push_back(key);
        image
    }
}

thread_local! {
    static IMAGE_CACHE: RefCell<BoundedImageCache> = RefCell::new(BoundedImageCache::new(IMAGE_CACHE_MAX_ITEMS));
}

fn cached_data_image(uri: &str) -> Option<Arc<Image>> {
    let digest: [u8; 32] = Sha256::digest(uri.as_bytes()).into();
    IMAGE_CACHE.with(|cache| {
        cache.borrow_mut().get_or_insert_with(digest, || {
            icons::decode_data_uri(uri)
                .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
        })
    })
}

pub fn icon(name: IconName, size: f32, color: u32) -> impl IntoElement {
    svg()
        .path(name.path())
        .flex_shrink_0()
        .size(px(size))
        .text_color(rgb(color))
}

pub fn themed_icon(name: IconName, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(name.path())
        .flex_shrink_0()
        .size(px(size))
        .text_color(color)
}

pub fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Login => IconName::UserRound,
        Kind::Note => IconName::FileText,
        Kind::Card => IconName::CreditCard,
        Kind::Identity => IconName::FingerprintPattern,
        Kind::Api => IconName::CodeXml,
        Kind::Ssh => IconName::Terminal,
        Kind::Wifi => IconName::Wifi,
        Kind::Totp => IconName::ShieldCheck,
        Kind::Custom => IconName::KeyRound,
    }
}

pub fn brand(compact: bool, palette: Palette) -> impl IntoElement {
    let box_size = if compact { 24.0 } else { 28.0 };
    let radius = if compact { 6.0 } else { 8.0 };
    let font_size = if compact { 16.0 } else { 18.0 };
    let logo_size = box_size * 0.85;

    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .size(px(box_size))
                .rounded(px(radius))
                .bg(rgb(palette.accent))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(img(LOGO_ASSET_PATH).size(px(logo_size))),
        )
        .child(
            div()
                .text_size(px(font_size))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(palette.ink))
                .child("KeyBox"),
        )
}

pub fn tile(
    kind_str: &str,
    title: &str,
    icon_value: Option<&str>,
    size: f32,
    large: bool,
) -> impl IntoElement {
    let kind = Kind::from_str(kind_str);
    let radius = if large { 8.0 } else { 6.0 };

    if let Some(raw_icon) = icon_value.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(image) = cached_data_image(raw_icon) {
            return div()
                .size(px(size))
                .rounded(px(radius))
                .bg(rgb(0xffffff))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(img(image).size(px(size)).object_fit(ObjectFit::Cover));
        }

        if icons::is_http_url(raw_icon) {
            return div()
                .size(px(size))
                .rounded(px(radius))
                .bg(rgb(0xffffff))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(
                    img(SharedString::from(raw_icon.to_owned()))
                        .size(px(size))
                        .object_fit(ObjectFit::Cover),
                );
        }

        if let Some(preset) = icons::preset_from_icon_value(raw_icon) {
            let badge_chars = preset.badge.chars().count();
            let font_size = match (large, badge_chars) {
                (true, 1) => 24.0,
                (true, _) => 18.0,
                (false, 1) => 16.0,
                (false, _) => 12.0,
            };
            return div()
                .size(px(size))
                .rounded(px(radius))
                .bg(rgb(preset.bg_hex))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .text_color(rgb(preset.fg_hex))
                .text_size(px(font_size))
                .font_weight(FontWeight::BOLD)
                .child(preset.badge);
        }
    }

    let bg = kind.tile_color_hex();
    let mut el = div()
        .size(px(size))
        .rounded(px(radius))
        .bg(rgb(bg))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .text_color(rgb(0xffffff));

    if kind == Kind::Login {
        if let Some(ch) = title.trim().chars().next() {
            let letter: String = ch.to_uppercase().collect();
            return el
                .text_size(px(if large { 24.0 } else { 16.0 }))
                .font_weight(FontWeight::BOLD)
                .child(letter);
        }
    }

    el = el.child(icon(
        kind_icon(kind),
        if large { 24.0 } else { 16.0 },
        0xffffff,
    ));
    el
}

pub fn field_label(text: impl Into<SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette.ink))
        .child(text.into())
}

pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    leading_icon: Option<IconName>,
    disabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(6.0))
        .bg(rgb(palette.accent))
        .border_1()
        .border_color(rgb(palette.accent))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xffffff));

    if disabled {
        btn = btn.opacity(0.5);
    } else {
        btn = btn.cursor_pointer().hover(move |s| {
            s.bg(rgb(palette.accent_dark))
                .border_color(rgb(palette.accent_dark))
        });
    }

    if let Some(ic) = leading_icon {
        btn = btn.child(icon(ic, 15.0, 0xffffff));
    }
    btn.child(label.into())
}

pub fn secondary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    leading_icon: Option<IconName>,
    disabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(6.0))
        .bg(rgb(palette.surface))
        .border_1()
        .border_color(rgb(palette.line))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette.ink));

    if disabled {
        btn = btn.opacity(0.5);
    } else {
        btn = btn
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(palette.hover)));
    }

    if let Some(ic) = leading_icon {
        btn = btn.child(icon(ic, 15.0, palette.ink));
    }
    btn.child(label.into())
}

pub fn danger_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    disabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(6.0))
        .bg(rgb(palette.danger_fill))
        .border_1()
        .border_color(rgb(palette.danger_fill))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0xffffff));

    if disabled {
        btn = btn.opacity(0.5);
    } else {
        btn = btn
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x8d2724)).border_color(rgb(0x8d2724)));
    }
    btn.child(label.into())
}

pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    leading_icon: Option<IconName>,
    color: u32,
    disabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .text_size(px(13.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color));

    if disabled {
        btn = btn.opacity(0.5);
    } else {
        btn = btn
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(palette.hover)));
    }

    if let Some(ic) = leading_icon {
        btn = btn.child(icon(ic, 15.0, color));
    }
    btn.child(label.into())
}

pub fn icon_button(
    id: impl Into<ElementId>,
    ic: IconName,
    color: u32,
    disabled: bool,
    palette: Palette,
) -> Stateful<Div> {
    let mut btn = div()
        .id(id)
        .size(px(28.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0();

    if disabled {
        btn = btn.opacity(0.45);
    } else {
        btn = btn
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(palette.hover)));
    }
    btn.child(icon(ic, 15.0, color))
}

pub fn kbd_badge(text: impl Into<SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(palette.line))
        .bg(rgb(palette.canvas))
        .text_size(px(11.0))
        .text_color(rgb(palette.muted))
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn bounded_image_cache_evicts_oldest_entries() {
        let mut cache = BoundedImageCache::new(3);
        for i in 0u8..5 {
            let mut key = [0u8; 32];
            key[0] = i;
            let _ = cache.get_or_insert_with(key, || None);
        }
        assert_eq!(cache.map.len(), 3);
        assert!(!cache.map.contains_key(&[0u8; 32]));
        let mut key4 = [0u8; 32];
        key4[0] = 4;
        assert!(cache.map.contains_key(&key4));
    }
}
