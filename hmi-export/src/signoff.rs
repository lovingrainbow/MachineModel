//! 簽核檔 `hmi/signoff.yaml` 與規則 HMI1、HMI2。

use std::collections::BTreeSet;

use machine_model::diag::Diagnostic;
use machine_model::resolve::ResolvedModel;
use serde::Deserialize;

/// 人決定的按鈕安全欄位。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signoff {
    pub buttons: Vec<Button>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    /// `<單元 id>.<接腳>`。
    pub pin: String,
    pub action: Action,
    pub permission: String,
    pub confirm: bool,
    /// 人是否已確認這一列。
    pub confirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// 按一下：寫 `true` 再寫回 `false`。
    Pulse,
    /// 按住期間為 `true`。
    Hold,
    /// 開、關兩個按鈕。
    Toggle,
}

impl Signoff {
    /// 讀簽核檔；`name` 只用於錯誤訊息。
    pub fn parse(name: &str, text: &str) -> Result<Self, Diagnostic> {
        serde_yaml_ng::from_str(text.strip_prefix('\u{feff}').unwrap_or(text))
            .map_err(|e| Diagnostic::error("PARSE", name, format!("簽核檔格式錯誤：{e}")))
    }
}

pub(crate) fn check(model: &ResolvedModel, signoff: &Signoff) -> Vec<Diagnostic> {
    let bound: BTreeSet<String> = model
        .operations()
        .filter(|p| p.tag.is_some())
        .map(|p| format!("{}.{}", p.unit_id, p.pin))
        .collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for b in &signoff.buttons {
        if !bound.contains(&b.pin) {
            out.push(Diagnostic::error(
                "HMI1",
                &b.pin,
                "不是已綁定 Tag 的 `man_*` 接腳",
            ));
        }
        if !seen.insert(b.pin.as_str()) {
            out.push(Diagnostic::error("HMI1", &b.pin, "重複"));
        }
        let digits = b.permission.strip_prefix('P').unwrap_or_default();
        if digits.len() != 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
            out.push(Diagnostic::error(
                "HMI2",
                &b.pin,
                format!("權限 `{}` 應為 P 加兩位數字", b.permission),
            ));
        }
    }
    out
}
