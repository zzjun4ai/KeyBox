use crate::appearance::{Palette, ThemePreference};
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{rgb, App, Window, WindowAppearance};

pub fn resolve_is_dark(pref: ThemePreference, window: &Window) -> bool {
    match pref {
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
        ThemePreference::System => matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    }
}

pub fn palette_for(pref: ThemePreference, window: &Window) -> Palette {
    if resolve_is_dark(pref, window) {
        Palette::dark()
    } else {
        Palette::light()
    }
}

pub fn apply_theme(pref: ThemePreference, window: &mut Window, cx: &mut App) {
    let is_dark = resolve_is_dark(pref, window);
    let mode = if is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, Some(window), cx);

    let p = if is_dark {
        Palette::dark()
    } else {
        Palette::light()
    };

    let theme = Theme::global_mut(cx);
    theme.colors.background = rgb(p.canvas).into();
    theme.colors.foreground = rgb(p.ink).into();
    theme.colors.muted_foreground = rgb(p.muted).into();
    theme.colors.border = rgb(p.line).into();
    theme.colors.input = rgb(p.line_strong).into();
    theme.colors.primary = rgb(p.accent).into();
    theme.colors.primary_hover = rgb(p.accent_dark).into();
    theme.colors.primary_foreground = rgb(0xffffff).into();
    theme.colors.ring = rgb(p.accent).into();
    theme.colors.danger = rgb(p.danger_fill).into();
    theme.colors.title_bar = rgb(p.canvas).into();
    theme.colors.title_bar_border = rgb(p.line).into();
    theme.colors.sidebar = rgb(p.sidebar).into();
    theme.colors.sidebar_border = rgb(p.line).into();
    theme.colors.popover = rgb(p.surface).into();
    theme.colors.popover_foreground = rgb(p.ink).into();
}
