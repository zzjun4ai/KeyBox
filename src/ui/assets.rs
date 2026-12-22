use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

static LOGO_PNG: &[u8] = include_bytes!("../../assets/keybox-logo.png");
pub const LOGO_ASSET_PATH: &str = "keybox-logo.png";

pub struct KeyBoxAssets;

impl AssetSource for KeyBoxAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == LOGO_ASSET_PATH {
            return Ok(Some(Cow::Borrowed(LOGO_PNG)));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::AllAssets.list(path)?;
        if path.is_empty() || LOGO_ASSET_PATH.starts_with(path) {
            items.push(SharedString::from(LOGO_ASSET_PATH));
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::IconName;

    #[test]
    fn all_keybox_icons_are_bundled() {
        let required = [
            IconName::ArrowDownToLine,
            IconName::ArrowLeft,
            IconName::Clipboard,
            IconName::Cloud,
            IconName::CodeXml,
            IconName::CreditCard,
            IconName::Database,
            IconName::Eye,
            IconName::EyeOff,
            IconName::FileText,
            IconName::FingerprintPattern,
            IconName::Globe,
            IconName::ImagePlus,
            IconName::KeyRound,
            IconName::LayoutGrid,
            IconName::LockKeyhole,
            IconName::Monitor,
            IconName::Moon,
            IconName::Pencil,
            IconName::Plus,
            IconName::RefreshCw,
            IconName::Search,
            IconName::Settings2,
            IconName::ShieldCheck,
            IconName::Star,
            IconName::StarFill,
            IconName::Sun,
            IconName::Terminal,
            IconName::Trash,
            IconName::UserRound,
            IconName::Wifi,
            IconName::WindowClose,
            IconName::WindowMaximize,
            IconName::WindowMinimize,
            IconName::WindowRestore,
            IconName::X,
        ];
        for name in required {
            let loaded = KeyBoxAssets.load(name.path().as_ref());
            assert!(
                matches!(loaded, Ok(Some(ref bytes)) if !bytes.is_empty()),
                "icon missing from bundle: {:?} ({})",
                name,
                name.path()
            );
        }
    }
}
