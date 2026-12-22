use crate::vault::{Entry, Field};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Login,
    Note,
    Card,
    Identity,
    Api,
    Ssh,
    Wifi,
    Totp,
    Custom,
}

pub const KIND_LIST: [Kind; 9] = [
    Kind::Login,
    Kind::Note,
    Kind::Card,
    Kind::Identity,
    Kind::Api,
    Kind::Ssh,
    Kind::Wifi,
    Kind::Totp,
    Kind::Custom,
];

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Login => "login",
            Kind::Note => "note",
            Kind::Card => "card",
            Kind::Identity => "identity",
            Kind::Api => "api",
            Kind::Ssh => "ssh",
            Kind::Wifi => "wifi",
            Kind::Totp => "totp",
            Kind::Custom => "custom",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "login" => Kind::Login,
            "note" => Kind::Note,
            "card" => Kind::Card,
            "identity" => Kind::Identity,
            "api" => Kind::Api,
            "ssh" => Kind::Ssh,
            "wifi" => Kind::Wifi,
            "totp" => Kind::Totp,
            _ => Kind::Custom,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Login => "登录账号",
            Kind::Note => "安全笔记",
            Kind::Card => "银行卡",
            Kind::Identity => "身份证件",
            Kind::Api => "API 密钥",
            Kind::Ssh => "SSH 密钥",
            Kind::Wifi => "Wi-Fi",
            Kind::Totp => "动态验证码",
            Kind::Custom => "自定义",
        }
    }

    pub fn default_fields(self) -> &'static [(&'static str, bool)] {
        match self {
            Kind::Login => &[("用户名", false), ("密码", true), ("网址", false)],
            Kind::Note => &[],
            Kind::Card => &[
                ("持卡人", false),
                ("卡号", true),
                ("有效期", false),
                ("安全码", true),
            ],
            Kind::Identity => &[("姓名", false), ("证件号码", true), ("有效期", false)],
            Kind::Api => &[("服务", false), ("API 密钥", true), ("端点", false)],
            Kind::Ssh => &[
                ("主机", false),
                ("用户名", false),
                ("公钥", false),
                ("私钥", true),
                ("口令", true),
            ],
            Kind::Wifi => &[("网络名称", false), ("密码", true)],
            Kind::Totp => &[("账号", false), ("TOTP 密钥", true)],
            Kind::Custom => &[],
        }
    }

    pub fn tile_color_hex(self) -> u32 {
        match self {
            Kind::Login => 0x126b49,
            Kind::Note => 0x3266aa,
            Kind::Card => 0x7856a5,
            Kind::Identity => 0x885e33,
            Kind::Api => 0xa25427,
            Kind::Ssh => 0x374452,
            Kind::Wifi => 0x216c86,
            Kind::Totp => 0x2d6b57,
            Kind::Custom => 0x5b687d,
        }
    }
}

pub fn blank_entry(kind: Kind) -> Entry {
    Entry {
        id: Uuid::new_v4(),
        kind: kind.as_str().to_owned(),
        title: String::new(),
        fields: kind
            .default_fields()
            .iter()
            .map(|(label, secret)| Field {
                label: (*label).to_owned(),
                value: String::new(),
                secret: *secret,
            })
            .collect(),
        tags: Vec::new(),
        notes: String::new(),
        favorite: false,
        updated_at: 0,
        icon: None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    Kind(Kind),
}

impl Filter {
    pub fn matches(self, kind: &str, favorite: bool) -> bool {
        match self {
            Filter::All => true,
            Filter::Favorites => favorite,
            Filter::Kind(k) => kind == k.as_str(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "全部条目",
            Filter::Favorites => "收藏",
            Filter::Kind(k) => k.label(),
        }
    }
}
