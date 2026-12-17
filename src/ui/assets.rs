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
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = gpui_kit::assets::Assets.list(path)?;
        if path.is_empty() || LOGO_ASSET_PATH.starts_with(path) {
            items.push(SharedString::from(LOGO_ASSET_PATH));
        }
        Ok(items)
    }
}
