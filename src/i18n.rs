use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    #[default]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

fn english_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let raw = include_str!("../assets/en.json");
        serde_json::from_str(raw).unwrap_or_default()
    })
}

pub fn t(lang: Language, message: &str) -> String {
    t_args(lang, message, &[])
}

pub fn t_args(lang: Language, message: &str, values: &[(&str, String)]) -> String {
    let mut text = if lang == Language::En {
        if let Some(status) = parse_webdav_http_status(message) {
            return t_args(
                lang,
                "WebDAV 请求失败（HTTP {status}）",
                &[("status", status.to_owned())],
            );
        }
        let save_err = "。同步设置保存失败，请重新同步";
        if let Some(prefix) = message.strip_suffix(save_err) {
            let left = t_args(lang, prefix, &[]);
            let right = t_args(lang, "同步设置保存失败，请重新同步", &[]);
            let combined = if left.ends_with('.') {
                format!("{left} {right}")
            } else {
                format!("{left}. {right}")
            };
            return apply_values(&combined, values);
        }
        english_map()
            .get(message)
            .cloned()
            .unwrap_or_else(|| message.to_owned())
    } else {
        message.to_owned()
    };

    if !values.is_empty() {
        text = apply_values(&text, values);
    }
    text
}

fn parse_webdav_http_status(message: &str) -> Option<&str> {
    let inner = message
        .strip_prefix("WebDAV 请求失败（HTTP ")?
        .strip_suffix('）')?;
    if inner.len() == 3 && inner.bytes().all(|b| b.is_ascii_digit()) {
        Some(inner)
    } else {
        None
    }
}

fn apply_values(template: &str, values: &[(&str, String)]) -> String {
    let mut out = template.to_owned();
    for (key, value) in values {
        let token = format!("{{{key}}}");
        out = out.replace(&token, value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_english_and_interpolates_values() {
        assert_eq!(t(Language::ZhCn, "全部条目"), "全部条目");
        assert_eq!(t(Language::En, "全部条目"), "All items");
        assert_eq!(
            t_args(Language::En, "共 {count} 条", &[("count", "5".into())]),
            "Items: 5"
        );
        assert_eq!(
            t(Language::En, "WebDAV 请求失败（HTTP 403）"),
            "WebDAV request failed (HTTP 403)."
        );
        assert_eq!(
            t(Language::En, "本地版本已上传。同步设置保存失败，请重新同步"),
            "Uploaded the local version. Could not save sync settings. Sync again."
        );
    }
}
