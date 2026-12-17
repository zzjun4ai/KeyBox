use crate::appearance::Palette;
use crate::model::Kind;
use crate::ui::assets::LOGO_ASSET_PATH;
use gpui_kit::assets::IconName;
use gpui_kit::*;

pub fn icon(name: IconName, size: f32, color: u32) -> impl IntoElement {
    svg()
        .path(name.path())
        .flex_shrink_0()
        .size(px(size))
        .text_color(rgb(color))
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
    let box_size = if compact { 23.0 } else { 32.0 };
    let radius = if compact { 6.0 } else { 9.0 };
    let font_size = if compact { 16.0 } else { 22.0 };
    let logo_size = box_size * 0.86;

    div()
        .flex()
        .items_center()
        .gap(px(if compact { 8.0 } else { 10.0 }))
        .child(
            div()
                .size(px(box_size))
                .rounded(px(radius))
                .bg(rgb(0x126b4e))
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

pub fn tile(kind_str: &str, title: &str, size: f32, large: bool) -> impl IntoElement {
    let kind = Kind::from_str(kind_str);
    let bg = kind.tile_color_hex();
    let radius = if large { 13.0 } else { 10.0 };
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
                .text_size(px(if large { 28.0 } else { 17.0 }))
                .font_weight(FontWeight::BOLD)
                .child(letter);
        }
    }

    el = el.child(icon(
        kind_icon(kind),
        if large { 26.0 } else { 18.0 },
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
        .h(px(37.0))
        .px(px(14.0))
        .rounded(px(9.0))
        .bg(rgb(palette.accent))
        .border_1()
        .border_color(rgb(palette.accent))
        .text_size(px(14.0))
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
        btn = btn.child(icon(ic, 16.0, 0xffffff));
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
        .h(px(37.0))
        .px(px(14.0))
        .rounded(px(9.0))
        .bg(rgb(palette.surface))
        .border_1()
        .border_color(rgb(palette.line))
        .text_size(px(14.0))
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
        btn = btn.child(icon(ic, 16.0, palette.ink));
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
        .h(px(37.0))
        .px(px(14.0))
        .rounded(px(9.0))
        .bg(rgb(palette.danger_fill))
        .border_1()
        .border_color(rgb(palette.danger_fill))
        .text_size(px(14.0))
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
        .gap(px(7.0))
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .text_size(px(13.5))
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
        .size(px(34.0))
        .rounded(px(8.0))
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
    btn.child(icon(ic, 16.0, color))
}

pub fn kbd_badge(text: impl Into<SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(rgb(palette.line))
        .bg(rgb(palette.canvas))
        .text_size(px(11.0))
        .text_color(rgb(palette.muted))
        .child(text.into())
}
