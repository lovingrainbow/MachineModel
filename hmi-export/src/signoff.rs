//! 簽核檔 `hmi/signoff.yaml` 與規則 HMI1、HMI2。

use std::collections::BTreeSet;

use machine_model::diag::Diagnostic;
use machine_model::naming::Prefix;
use machine_model::resolve::ResolvedModel;
use machine_model::types::ScalarType;
use machine_model::unit_type::WriteAction;
use serde::Deserialize;

/// 人決定的安全欄位（按鈕、下拉選單、參數）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signoff {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub buttons: Vec<Button>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub selectors: Vec<Selector>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub parameters: Vec<Parameter>,
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// 簽核檔中的單一安全欄位條目（按鈕、下拉選單或參數）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignoffEntry {
    /// `<單元 id>.<接腳>`。
    pub pin: String,
    pub permission: String,
    pub confirm: bool,
    /// 人是否已確認這一列。
    pub confirmed: bool,
    /// `confirm: true` 時可自訂確認訊息（選填）。
    #[serde(default)]
    pub confirm_message: Option<String>,
}

pub type Button = SignoffEntry;
pub type Selector = SignoffEntry;
pub type Parameter = SignoffEntry;

impl Signoff {
    /// 讀簽核檔；`name` 只用於錯誤訊息。
    pub fn parse(name: &str, text: &str) -> Result<Self, Diagnostic> {
        serde_yaml_ng::from_str::<Option<Self>>(text.strip_prefix('\u{feff}').unwrap_or(text))
            .map(Option::unwrap_or_default)
            .map_err(|e| Diagnostic::error("PARSE", name, format!("簽核檔格式錯誤：{e}")))
    }
}

pub(crate) fn check(model: &ResolvedModel, signoff: &Signoff) -> Vec<Diagnostic> {
    let mut valid_buttons = BTreeSet::new();
    let mut valid_selectors = BTreeSet::new();
    let mut valid_parameters = BTreeSet::new();

    for pin in &model.pins {
        let Some(tag_id) = pin.tag.as_deref() else {
            continue;
        };
        let Some(tag) = model.tag(tag_id) else {
            continue;
        };
        let key = format!("{}.{}", pin.unit_id, pin.pin);
        match pin.prefix {
            Prefix::Man => {
                if pin.action == Some(WriteAction::Heartbeat) {
                    continue;
                }
                if crate::scalar(tag) == Some(ScalarType::Bool) {
                    valid_buttons.insert(key);
                } else if crate::is_int_scalar(tag)
                    && pin.values.as_ref().is_some_and(|v| v.len() >= 2)
                {
                    valid_selectors.insert(key);
                }
            }
            Prefix::Par if crate::is_numeric_scalar(tag) => {
                valid_parameters.insert(key);
            }
            _ => {}
        }
    }

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    check_section(
        &signoff.buttons,
        &valid_buttons,
        "不是已綁定且非 heartbeat 的 bool 型別 `man_*` 接腳",
        &mut seen,
        &mut out,
    );
    check_section(
        &signoff.selectors,
        &valid_selectors,
        "不是已綁定且含至少 2 項 `values` 的整數標量 `man_*` 接腳",
        &mut seen,
        &mut out,
    );
    check_section(
        &signoff.parameters,
        &valid_parameters,
        "不是已綁定非陣列數值型別 Tag 的 `par_*` 接腳",
        &mut seen,
        &mut out,
    );
    out
}

fn check_section<'a>(
    entries: &'a [SignoffEntry],
    valid: &BTreeSet<String>,
    invalid_msg: &str,
    seen: &mut BTreeSet<&'a str>,
    out: &mut Vec<Diagnostic>,
) {
    for entry in entries {
        if !valid.contains(&entry.pin) {
            out.push(Diagnostic::error("HMI1", &entry.pin, invalid_msg));
        }
        if !seen.insert(entry.pin.as_str()) {
            out.push(Diagnostic::error("HMI1", &entry.pin, "重複"));
        }
        let digits = entry.permission.strip_prefix('P').unwrap_or_default();
        if digits.len() != 2 || !digits.bytes().all(|c| c.is_ascii_digit()) {
            out.push(Diagnostic::error(
                "HMI2",
                &entry.pin,
                format!("權限 `{}` 應為 P 加兩位數字", entry.permission),
            ));
        }
    }
}
