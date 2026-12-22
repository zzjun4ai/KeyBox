use crate::i18n::Language;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    Light,
    Dark,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub density: Density,
    #[serde(default)]
    pub language: Language,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Light,
            density: Density::Comfortable,
            language: Language::ZhCn,
        }
    }
}

impl Appearance {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("appearance.json");
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        let path = dir.join("appearance.json");
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = crate::infra::paths::write_atomic(&path, &json);
        }
    }

    pub fn nav_height(self) -> f32 {
        match self.density {
            Density::Comfortable => 36.0,
            Density::Compact => 32.0,
        }
    }

    pub fn row_height(self) -> f32 {
        match self.density {
            Density::Comfortable => 56.0,
            Density::Compact => 46.0,
        }
    }

    pub fn row_padding(self) -> f32 {
        match self.density {
            Density::Comfortable => 8.0,
            Density::Compact => 4.0,
        }
    }

    pub fn tile_size(self) -> f32 {
        match self.density {
            Density::Comfortable => 37.0,
            Density::Compact => 32.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub surface: u32,
    pub canvas: u32,
    pub sidebar: u32,
    pub ink: u32,
    pub muted: u32,
    pub line: u32,
    pub line_strong: u32,
    pub accent: u32,
    pub accent_dark: u32,
    pub accent_text: u32,
    pub selection: u32,
    pub selection_ink: u32,
    pub hover: u32,
    pub danger: u32,
    pub danger_fill: u32,
    pub warning: u32,
    pub tag: u32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            is_dark: false,
            surface: 0xffffff,
            canvas: 0xf8f9f7,
            sidebar: 0xf4f5f1,
            ink: 0x19221d,
            muted: 0x5a675e,
            line: 0xe2e7e1,
            line_strong: 0xd5ded5,
            accent: 0x126b49,
            accent_dark: 0x0c5237,
            accent_text: 0x126b49,
            selection: 0xdcefe2,
            selection_ink: 0x11482e,
            hover: 0xeef3ee,
            danger: 0xa33632,
            danger_fill: 0xa33632,
            warning: 0xfff7e8,
            tag: 0xeaf0e9,
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            surface: 0x1d2622,
            canvas: 0x171e1b,
            sidebar: 0x121915,
            ink: 0xe7eee9,
            muted: 0xa5b5ab,
            line: 0x303e35,
            line_strong: 0x41544a,
            accent: 0x1a7854,
            accent_dark: 0x146745,
            accent_text: 0x94ddb4,
            selection: 0x244637,
            selection_ink: 0xd2f2df,
            hover: 0x27362f,
            danger: 0xf5a8a2,
            danger_fill: 0xa33632,
            warning: 0x382e20,
            tag: 0x2b3a31,
        }
    }
}
