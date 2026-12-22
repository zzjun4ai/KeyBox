use crate::ui::actions::*;
use gpui_kit::*;

pub fn register_default_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-k", FocusSearch, None),
        KeyBinding::new("cmd-k", FocusSearch, None),
        KeyBinding::new("ctrl-l", LockVault, None),
        KeyBinding::new("cmd-l", LockVault, None),
        KeyBinding::new("ctrl-n", NewEntry, None),
        KeyBinding::new("cmd-n", NewEntry, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("ctrl-s", TriggerSync, None),
        KeyBinding::new("cmd-s", TriggerSync, None),
        KeyBinding::new("escape", CloseOverlay, None),
    ]);
}
