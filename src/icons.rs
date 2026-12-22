use crate::vault::Entry;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use image::imageops::FilterType;
use image::ImageFormat;
use reqwest::blocking::Client;
use reqwest::Url;
use std::io::{Cursor, Read};
use std::time::Duration;

pub const PRESET_PREFIX: &str = "preset:";
pub const DATA_IMAGE_PREFIX: &str = "data:image/";
pub const MAX_RAW_IMAGE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ENCODED_ICON_BYTES: usize = 256 * 1024;
pub const ICON_DIMENSION: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppIconPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub badge: &'static str,
    pub bg_hex: u32,
    pub fg_hex: u32,
    pub keywords: &'static [&'static str],
}

pub const APP_ICON_PRESETS: &[AppIconPreset] = &[
    // Dev & Cloud
    AppIconPreset {
        id: "github",
        label: "GitHub",
        badge: "GH",
        bg_hex: 0x24292f,
        fg_hex: 0xffffff,
        keywords: &["github", "github.com"],
    },
    AppIconPreset {
        id: "gitlab",
        label: "GitLab",
        badge: "GL",
        bg_hex: 0xe24329,
        fg_hex: 0xffffff,
        keywords: &["gitlab", "gitlab.com"],
    },
    AppIconPreset {
        id: "google",
        label: "Google",
        badge: "G",
        bg_hex: 0x4285f4,
        fg_hex: 0xffffff,
        keywords: &["google", "gmail", "google.com", "youtube.com", "accounts.google"],
    },
    AppIconPreset {
        id: "microsoft",
        label: "Microsoft",
        badge: "MS",
        bg_hex: 0x0078d4,
        fg_hex: 0xffffff,
        keywords: &["microsoft", "outlook", "hotmail", "live.com", "office", "azure", "微软"],
    },
    AppIconPreset {
        id: "apple",
        label: "Apple",
        badge: "AP",
        bg_hex: 0x1d1d1f,
        fg_hex: 0xffffff,
        keywords: &["apple", "icloud", "apple.com", "苹果"],
    },
    AppIconPreset {
        id: "openai",
        label: "OpenAI",
        badge: "AI",
        bg_hex: 0x10a37f,
        fg_hex: 0xffffff,
        keywords: &["openai", "chatgpt", "openai.com", "chatgpt.com"],
    },
    AppIconPreset {
        id: "anthropic",
        label: "Claude",
        badge: "CL",
        bg_hex: 0xc96442,
        fg_hex: 0xffffff,
        keywords: &["anthropic", "claude", "claude.ai", "anthropic.com"],
    },
    AppIconPreset {
        id: "aws",
        label: "AWS",
        badge: "AW",
        bg_hex: 0x232f3e,
        fg_hex: 0xff9900,
        keywords: &["aws", "amazonaws.com", "amazon web services"],
    },
    AppIconPreset {
        id: "cloudflare",
        label: "Cloudflare",
        badge: "CF",
        bg_hex: 0xf38020,
        fg_hex: 0xffffff,
        keywords: &["cloudflare", "cloudflare.com"],
    },
    AppIconPreset {
        id: "vercel",
        label: "Vercel",
        badge: "VC",
        bg_hex: 0x111111,
        fg_hex: 0xffffff,
        keywords: &["vercel", "vercel.com"],
    },
    AppIconPreset {
        id: "docker",
        label: "Docker",
        badge: "DK",
        bg_hex: 0x2496ed,
        fg_hex: 0xffffff,
        keywords: &["docker", "docker.com", "hub.docker"],
    },
    AppIconPreset {
        id: "notion",
        label: "Notion",
        badge: "N",
        bg_hex: 0x2f3437,
        fg_hex: 0xffffff,
        keywords: &["notion", "notion.so"],
    },
    AppIconPreset {
        id: "figma",
        label: "Figma",
        badge: "FG",
        bg_hex: 0xa259ff,
        fg_hex: 0xffffff,
        keywords: &["figma", "figma.com"],
    },
    AppIconPreset {
        id: "huggingface",
        label: "Hugging Face",
        badge: "HF",
        bg_hex: 0xd99b00,
        fg_hex: 0xffffff,
        keywords: &["huggingface", "hugging face", "huggingface.co"],
    },
    AppIconPreset {
        id: "aliyun",
        label: "阿里云",
        badge: "阿里",
        bg_hex: 0xff6a00,
        fg_hex: 0xffffff,
        keywords: &["aliyun", "alibaba cloud", "阿里云", "aliyun.com"],
    },
    AppIconPreset {
        id: "tencentcloud",
        label: "腾讯云",
        badge: "腾讯",
        bg_hex: 0x006eff,
        fg_hex: 0xffffff,
        keywords: &["tencentcloud", "qcloud", "腾讯云", "cloud.tencent"],
    },
    AppIconPreset {
        id: "huaweicloud",
        label: "华为云",
        badge: "华为",
        bg_hex: 0xcf0a2c,
        fg_hex: 0xffffff,
        keywords: &["huaweicloud", "华为云", "huawei"],
    },
    // Social & Productivity
    AppIconPreset {
        id: "wechat",
        label: "微信",
        badge: "微",
        bg_hex: 0x07c160,
        fg_hex: 0xffffff,
        keywords: &["wechat", "weixin", "微信", "wx.qq"],
    },
    AppIconPreset {
        id: "qq",
        label: "QQ",
        badge: "QQ",
        bg_hex: 0x12b7f5,
        fg_hex: 0xffffff,
        keywords: &["qq", "qq.com", "tim", "qq邮箱", "mail.qq"],
    },
    AppIconPreset {
        id: "feishu",
        label: "飞书",
        badge: "飞",
        bg_hex: 0x3370ff,
        fg_hex: 0xffffff,
        keywords: &["feishu", "lark", "飞书", "feishu.cn", "larksuite"],
    },
    AppIconPreset {
        id: "dingtalk",
        label: "钉钉",
        badge: "钉",
        bg_hex: 0x007fff,
        fg_hex: 0xffffff,
        keywords: &["dingtalk", "钉钉", "dingtalk.com"],
    },
    AppIconPreset {
        id: "bilibili",
        label: "Bilibili",
        badge: "B",
        bg_hex: 0xfb7299,
        fg_hex: 0xffffff,
        keywords: &["bilibili", "b站", "bilibili.com", "哔哩哔哩"],
    },
    AppIconPreset {
        id: "zhihu",
        label: "知乎",
        badge: "知",
        bg_hex: 0x0066ff,
        fg_hex: 0xffffff,
        keywords: &["zhihu", "知乎", "zhihu.com"],
    },
    AppIconPreset {
        id: "weibo",
        label: "微博",
        badge: "博",
        bg_hex: 0xe6162d,
        fg_hex: 0xffffff,
        keywords: &["weibo", "微博", "weibo.com"],
    },
    AppIconPreset {
        id: "xiaohongshu",
        label: "小红书",
        badge: "红",
        bg_hex: 0xff2442,
        fg_hex: 0xffffff,
        keywords: &["xiaohongshu", "xhs", "小红书", "redbook"],
    },
    AppIconPreset {
        id: "discord",
        label: "Discord",
        badge: "DC",
        bg_hex: 0x5865f2,
        fg_hex: 0xffffff,
        keywords: &["discord", "discord.com"],
    },
    AppIconPreset {
        id: "slack",
        label: "Slack",
        badge: "SL",
        bg_hex: 0x4a154b,
        fg_hex: 0xffffff,
        keywords: &["slack", "slack.com"],
    },
    AppIconPreset {
        id: "telegram",
        label: "Telegram",
        badge: "TG",
        bg_hex: 0x26a5e4,
        fg_hex: 0xffffff,
        keywords: &["telegram", "t.me", "telegram.org", "电报"],
    },
    AppIconPreset {
        id: "x",
        label: "X / Twitter",
        badge: "X",
        bg_hex: 0x14171a,
        fg_hex: 0xffffff,
        keywords: &["twitter", "x.com", "twitter.com", "推特"],
    },
    AppIconPreset {
        id: "reddit",
        label: "Reddit",
        badge: "RD",
        bg_hex: 0xff4500,
        fg_hex: 0xffffff,
        keywords: &["reddit", "reddit.com"],
    },
    AppIconPreset {
        id: "linkedin",
        label: "LinkedIn",
        badge: "in",
        bg_hex: 0x0a66c2,
        fg_hex: 0xffffff,
        keywords: &["linkedin", "linkedin.com", "领英"],
    },
    AppIconPreset {
        id: "youtube",
        label: "YouTube",
        badge: "YT",
        bg_hex: 0xff0000,
        fg_hex: 0xffffff,
        keywords: &["youtube", "youtu.be"],
    },
    // Commerce, Finance, Media & Mail
    AppIconPreset {
        id: "taobao",
        label: "淘宝",
        badge: "淘",
        bg_hex: 0xff5000,
        fg_hex: 0xffffff,
        keywords: &["taobao", "tmall", "淘宝", "天猫"],
    },
    AppIconPreset {
        id: "jd",
        label: "京东",
        badge: "京",
        bg_hex: 0xe1251b,
        fg_hex: 0xffffff,
        keywords: &["jd.com", "jingdong", "京东"],
    },
    AppIconPreset {
        id: "alipay",
        label: "支付宝",
        badge: "支",
        bg_hex: 0x1677ff,
        fg_hex: 0xffffff,
        keywords: &["alipay", "支付宝", "alipay.com"],
    },
    AppIconPreset {
        id: "amazon",
        label: "Amazon",
        badge: "AZ",
        bg_hex: 0x232f3e,
        fg_hex: 0xffffff,
        keywords: &["amazon", "amazon.com", "亚马逊"],
    },
    AppIconPreset {
        id: "paypal",
        label: "PayPal",
        badge: "PP",
        bg_hex: 0x003087,
        fg_hex: 0xffffff,
        keywords: &["paypal", "paypal.com"],
    },
    AppIconPreset {
        id: "stripe",
        label: "Stripe",
        badge: "ST",
        bg_hex: 0x635bff,
        fg_hex: 0xffffff,
        keywords: &["stripe", "stripe.com"],
    },
    AppIconPreset {
        id: "steam",
        label: "Steam",
        badge: "SM",
        bg_hex: 0x1b2838,
        fg_hex: 0xffffff,
        keywords: &["steam", "steampowered.com"],
    },
    AppIconPreset {
        id: "spotify",
        label: "Spotify",
        badge: "SP",
        bg_hex: 0x1db954,
        fg_hex: 0xffffff,
        keywords: &["spotify", "spotify.com"],
    },
    AppIconPreset {
        id: "netflix",
        label: "Netflix",
        badge: "NF",
        bg_hex: 0xe50914,
        fg_hex: 0xffffff,
        keywords: &["netflix", "netflix.com"],
    },
    AppIconPreset {
        id: "netease",
        label: "网易邮箱",
        badge: "网",
        bg_hex: 0xd43c33,
        fg_hex: 0xffffff,
        keywords: &["163.com", "126.com", "netease", "网易", "yeah.net"],
    },
    AppIconPreset {
        id: "baidu",
        label: "百度",
        badge: "百",
        bg_hex: 0x2932e1,
        fg_hex: 0xffffff,
        keywords: &["baidu", "百度", "baidu.com", "pan.baidu"],
    },
    AppIconPreset {
        id: "csdn",
        label: "CSDN",
        badge: "CS",
        bg_hex: 0xfc5531,
        fg_hex: 0xffffff,
        keywords: &["csdn", "csdn.net"],
    },
];

pub fn find_preset(id: &str) -> Option<&'static AppIconPreset> {
    APP_ICON_PRESETS.iter().find(|p| p.id == id)
}

pub fn preset_from_icon_value(value: &str) -> Option<&'static AppIconPreset> {
    value.strip_prefix(PRESET_PREFIX).and_then(find_preset)
}

pub fn match_preset(title: &str, hint: &str) -> Option<&'static AppIconPreset> {
    let haystack = format!("{} {}", title.trim(), hint.trim()).to_lowercase();
    if haystack.trim().is_empty() {
        return None;
    }
    for preset in APP_ICON_PRESETS {
        for kw in preset.keywords {
            if kw.len() <= 2 {
                // Avoid accidental substring matches for tiny tokens like "qq" or "x".
                if title.trim().eq_ignore_ascii_case(kw)
                    || haystack
                        .split(|c: char| !c.is_alphanumeric() && c != '.')
                        .any(|tok| tok == *kw)
                {
                    return Some(preset);
                }
            } else if haystack.contains(kw) {
                return Some(preset);
            }
        }
    }
    None
}

pub fn resolve_entry_icon(entry: &Entry) -> Option<String> {
    if let Some(icon) = entry.icon.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(icon.to_owned());
    }
    let hint = entry
        .fields
        .iter()
        .find(|f| !f.secret && !f.value.is_empty() && matches!(f.label.as_str(), "网址" | "服务" | "端点"))
        .map(|f| f.value.as_str())
        .unwrap_or("");
    match_preset(&entry.title, hint).map(|p| format!("{PRESET_PREFIX}{}", p.id))
}

pub fn is_data_image(value: &str) -> bool {
    value.starts_with(DATA_IMAGE_PREFIX) && value.contains(";base64,")
}

pub fn is_http_url(value: &str) -> bool {
    value.starts_with("https://") || value.starts_with("http://")
}

pub fn decode_data_uri(uri: &str) -> Option<Vec<u8>> {
    if !is_data_image(uri) {
        return None;
    }
    let (_, encoded) = uri.split_once(";base64,")?;
    BASE64.decode(encoded.trim()).ok()
}

pub fn encode_image_bytes(raw: &[u8]) -> Result<String, String> {
    if raw.is_empty() {
        return Err("图片文件为空".into());
    }
    if raw.len() > MAX_RAW_IMAGE_BYTES {
        return Err("图片文件过大（最大 4 MiB）".into());
    }
    let decoded = image::load_from_memory(raw).map_err(|_| "无法识别图片格式，请使用 PNG/JPG/WebP/GIF")?;
    let resized = if decoded.width() > ICON_DIMENSION || decoded.height() > ICON_DIMENSION {
        decoded.resize(ICON_DIMENSION, ICON_DIMENSION, FilterType::Lanczos3)
    } else {
        decoded
    };
    let mut png_bytes = Vec::new();
    resized
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .map_err(|_| "无法编码图标图片")?;
    let uri = format!("data:image/png;base64,{}", BASE64.encode(&png_bytes));
    if uri.len() > MAX_ENCODED_ICON_BYTES {
        return Err("图标编码后体积过大，请选择更简单的图片".into());
    }
    Ok(uri)
}

pub fn favicon_url_for(website: &str) -> Option<String> {
    let trimmed = website.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let url = Url::parse(&candidate).ok()?;
    let host = url.host_str()?;
    if host.is_empty() {
        return None;
    }
    Some(format!(
        "https://www.google.com/s2/favicons?domain={host}&sz=128"
    ))
}

pub fn fetch_and_encode_url(raw_url: &str) -> Result<String, String> {
    let trimmed = raw_url.trim();
    let url = Url::parse(trimmed).map_err(|_| "请输入有效的图片 URL")?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && loopback)) {
        return Err("图标 URL 需要使用 HTTPS 协议".into());
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "无法初始化网络请求")?;
    let response = client
        .get(url)
        .send()
        .map_err(|_| "无法下载图标，请检查网络或 URL")?;
    if !response.status().is_success() {
        return Err(format!("图标下载失败（HTTP {}）", response.status().as_u16()));
    }
    let mut data = Vec::new();
    response
        .take((MAX_RAW_IMAGE_BYTES + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| "无法读取下载的图标数据")?;
    if data.len() > MAX_RAW_IMAGE_BYTES {
        return Err("图片文件过大（最大 4 MiB）".into());
    }
    encode_image_bytes(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_apps_by_title_or_url() {
        assert_eq!(match_preset("GitHub", "").unwrap().id, "github");
        assert_eq!(
            match_preset("My code repo", "https://github.com/org/repo")
                .unwrap()
                .id,
            "github"
        );
        assert_eq!(match_preset("微信账号", "").unwrap().id, "wechat");
        assert_eq!(match_preset("QQ", "").unwrap().id, "qq");
        assert_eq!(match_preset("Random Private Note", ""), None);
    }

    #[test]
    fn encodes_and_decodes_png_data_uri() {
        let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([18, 107, 73, 255]));
        let mut raw = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut raw), ImageFormat::Png)
            .unwrap();
        let uri = encode_image_bytes(&raw).unwrap();
        assert!(is_data_image(&uri));
        let decoded = decode_data_uri(&uri).unwrap();
        let parsed = image::load_from_memory(&decoded).unwrap();
        assert_eq!(parsed.width(), ICON_DIMENSION);
        assert_eq!(parsed.height(), ICON_DIMENSION);
    }

    #[test]
    fn builds_favicon_url_from_domain() {
        assert_eq!(
            favicon_url_for("https://github.com/login").as_deref(),
            Some("https://www.google.com/s2/favicons?domain=github.com&sz=128")
        );
        assert_eq!(
            favicon_url_for("example.com").as_deref(),
            Some("https://www.google.com/s2/favicons?domain=example.com&sz=128")
        );
    }
}
