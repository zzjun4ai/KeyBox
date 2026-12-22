use crate::appearance::Palette;
use crate::i18n::t;
use crate::ui::common::{brand, icon, kbd_badge, primary_button, themed_icon};
use crate::ui::KeyBoxApp;
use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// 渲染统一扁平化标题栏（使用 cx.theme() 语义 Token）
pub fn render_titlebar(
    app: &KeyBoxApp,
    palette: Palette,
    is_unlocked: bool,
    window: &Window,
    cx: &mut Context<KeyBoxApp>,
) -> AnyElement {
    let theme = cx.theme();
    let lang = app.appearance.language;
    let max_icon = if window.is_maximized() {
        IconName::WindowRestore
    } else {
        IconName::WindowMaximize
    };

    let fg = theme.foreground;
    let hover = theme.list_hover;
    let danger = theme.danger;
    let danger_fg = theme.danger_foreground;

    let make_win_btn = |id: &'static str, ic: IconName, area: WindowControlArea, is_close: bool| {
        let hover_bg = if is_close { danger } else { hover };
        let hover_fg = if is_close { danger_fg } else { fg };
        div()
            .id(id)
            .w(px(44.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(fg)
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .window_control_area(area)
            .child(themed_icon(ic, 14.0, fg))
    };

    let mut title_bar = div()
        .id("merged-header")
        .h(px(44.0))
        .w_full()
        .flex_shrink_0()
        .pl(px(16.0))
        .bg(theme.title_bar)
        .border_b_1()
        .border_color(theme.title_bar_border)
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(180.0))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .window_control_area(WindowControlArea::Drag)
                .child(brand(true, palette)),
        );

    if is_unlocked {
        title_bar = title_bar
            .child(
                div().flex_1().max_w(px(480.0)).child(
                    Input::new(&app.search_input)
                        .cleanable(true)
                        .prefix(icon(IconName::Search, 14.0, palette.muted))
                        .suffix(kbd_badge("Ctrl K", palette)),
                ),
            )
            .child(
                primary_button(
                    "toolbar-new",
                    t(lang, "新建条目"),
                    Some(IconName::Plus),
                    false,
                    palette,
                )
                .flex_shrink_0()
                .test_support()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.record_activity();
                    this.open_new_entry(window, cx);
                })),
            );
    }

    title_bar
        .child(
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag),
        )
        .child(
            div()
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .child(make_win_btn(
                    "win-min",
                    IconName::WindowMinimize,
                    WindowControlArea::Min,
                    false,
                ))
                .child(make_win_btn(
                    "win-max",
                    max_icon,
                    WindowControlArea::Max,
                    false,
                ))
                .child(make_win_btn(
                    "win-close",
                    IconName::WindowClose,
                    WindowControlArea::Close,
                    true,
                )),
        )
        .into_any_element()
}
