//! 需求表、安全需求與裝置清單的格式與檢查（藍圖 P7，格式 §3，規則 INT1～INT7）。
//!
//! 本 crate 不做任何 I/O；呼叫外部起草程式由 `machinemodel intake draft` 負責。

use std::collections::HashSet;

use machine_model::catalog::UnitCatalog;
use machine_model::diag::{Diagnostic, Severity};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// `intake/requirements.yaml`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub requirements: Vec<Requirement>,
    pub safety: Safety,
    #[serde(default)]
    pub followups: Vec<Followup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub id: String,
    pub station: String,
    pub text: String,
    pub source: String,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Safety {
    pub none: bool,
    pub items: Vec<SafetyItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SafetyItem {
    pub id: String,
    pub station: String,
    pub text: String,
    pub source: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handled_by: Option<HandledBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Followup {
    pub id: String,
    pub question: String,
    pub status: FollowupStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    #[serde(rename = "待確認")]
    Pending,
    #[serde(rename = "已確認")]
    Confirmed,
    #[serde(rename = "不做")]
    Dropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FollowupStatus {
    #[serde(rename = "open")]
    Open,
    #[serde(rename = "answered")]
    Answered,
    #[serde(rename = "不做")]
    Dropped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandledBy {
    SafetyCircuit,
    PlcNonSafety,
}

/// `intake/devices.yaml`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Devices {
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub device_type: String,
    #[serde(default)]
    pub covers: Vec<String>,
}

/// 解析需求表；格式錯誤（含未知欄位）回 `PARSE` 診斷。
pub fn parse_requirements(text: &str) -> Result<Requirements, Vec<Diagnostic>> {
    parse_yaml(text, "requirements.yaml")
}

/// 解析裝置清單；格式錯誤（含未知欄位）回 `PARSE` 診斷。
pub fn parse_devices(text: &str) -> Result<Devices, Vec<Diagnostic>> {
    parse_yaml(text, "devices.yaml")
}

fn parse_yaml<T: DeserializeOwned>(text: &str, file: &str) -> Result<T, Vec<Diagnostic>> {
    serde_yaml_ng::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| vec![parse_error(file, &e)])
}

fn parse_error(location: &str, error: &dyn std::fmt::Display) -> Diagnostic {
    Diagnostic::error("PARSE", location, format!("格式錯誤：{error}"))
}

/// 執行 INT1～INT7。`devices` 為 `None`（沒有裝置清單）時略過 INT6、INT7。
/// INT3 平時為警告，`strict` 時為錯誤。
pub fn check(
    requirements: &Requirements,
    devices: Option<&Devices>,
    catalog: &UnitCatalog,
    strict: bool,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut seen = HashSet::new();
    check_requirements(requirements, strict, &mut seen, &mut diags);
    if let Some(devices) = devices {
        check_devices(requirements, devices, catalog, &mut seen, &mut diags);
    }
    diags
}

/// 只看需求表本身的規則（INT1～INT5）。
fn check_requirements<'a>(
    file: &'a Requirements,
    strict: bool,
    seen: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    for r in &file.requirements {
        check_id(&r.id, "R", seen, diags);
        check_row(&r.id, &r.text, &r.source, diags);
    }
    for s in &file.safety.items {
        check_id(&s.id, "SR", seen, diags);
        check_row(&s.id, &s.text, &s.source, diags);
    }
    for f in &file.followups {
        check_id(&f.id, "F", seen, diags);
        if f.status == FollowupStatus::Open {
            let message = format!("追問尚未回覆：{}", f.question);
            diags.push(if strict {
                Diagnostic::error("INT3", &f.id, message)
            } else {
                Diagnostic::warning("INT3", &f.id, message)
            });
        }
    }
    if file.safety.none != file.safety.items.is_empty() {
        let message = if file.safety.none {
            "safety.none 為 true，安全需求清單必須是空的"
        } else {
            "安全需求清單是空的；沒有安全需求時必須明確寫 none: true"
        };
        diags.push(Diagnostic::error("INT4", "safety", message));
    }
    for s in &file.safety.items {
        if s.status != Status::Confirmed {
            continue;
        }
        match s.handled_by {
            None => diags.push(Diagnostic::error(
                "INT5",
                &s.id,
                "已確認的安全需求必須填 handled_by",
            )),
            Some(HandledBy::SafetyCircuit)
                if s.component.as_deref().is_none_or(|c| c.trim().is_empty()) =>
            {
                diags.push(Diagnostic::error(
                    "INT5",
                    &s.id,
                    "handled_by 為 safety_circuit 時必須填 component",
                ));
            }
            Some(_) => {}
        }
    }
}

/// 裝置清單的規則（INT1、INT6、INT7）。
fn check_devices<'a>(
    requirements: &'a Requirements,
    file: &'a Devices,
    catalog: &UnitCatalog,
    seen: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    let known: HashSet<&str> = requirements
        .requirements
        .iter()
        .map(|r| r.id.as_str())
        .chain(requirements.safety.items.iter().map(|s| s.id.as_str()))
        .collect();
    let mut covered = HashSet::new();
    for d in &file.devices {
        check_id(&d.id, "DEV", seen, diags);
        if catalog.get(&d.device_type).is_none() {
            diags.push(Diagnostic::error(
                "INT6",
                &d.id,
                format!(
                    "裝置類型 {} 不在 Unit 類型目錄中（新類型須由人新增）",
                    d.device_type
                ),
            ));
        }
        for id in &d.covers {
            if !known.contains(id.as_str()) {
                diags.push(Diagnostic::error(
                    "INT7",
                    &d.id,
                    format!("covers 引用的需求 {id} 不存在"),
                ));
            }
            covered.insert(id.as_str());
        }
    }
    for r in &requirements.requirements {
        if r.status == Status::Confirmed && !covered.contains(r.id.as_str()) {
            diags.push(Diagnostic::error(
                "INT7",
                &r.id,
                "已確認的需求沒有任何裝置負責（covers）",
            ));
        }
    }
}

/// INT1：`<前綴>-` 加三位數字，且不重複。
fn check_id<'a>(
    id: &'a str,
    prefix: &str,
    seen: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    let number = id.strip_prefix(prefix).and_then(|r| r.strip_prefix('-'));
    if !number.is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit())) {
        diags.push(Diagnostic::error(
            "INT1",
            id,
            format!("id 格式應為 {prefix}-nnn"),
        ));
    }
    if !seen.insert(id) {
        diags.push(Diagnostic::error("INT1", id, "id 重複"));
    }
}

/// INT2：`text` 與 `source` 不得空白。
fn check_row(id: &str, text: &str, source: &str, diags: &mut Vec<Diagnostic>) {
    for (field, value) in [("text", text), ("source", source)] {
        if value.trim().is_empty() {
            diags.push(Diagnostic::error("INT2", id, format!("{field} 不得為空")));
        }
    }
}

/// 送給外部起草程式的指示。
const INSTRUCTIONS: &str = r#"你是設備需求整理助手。請從 input（會議紀錄或逐字稿）整理出需求表、安全需求清單與追問清單。
只輸出一個 JSON 物件，不要加說明文字或 Markdown 標記，不得加入下列以外的欄位：
{
  "requirements": [
    { "id": "R-001", "station": "工站名稱", "text": "一項需求", "source": "哪次會議、誰提出", "status": "待確認" }
  ],
  "safety": {
    "none": false,
    "items": [
      { "id": "SR-001", "station": "全機", "text": "一項安全需求", "source": "哪次會議、誰提出", "status": "待確認" }
    ]
  },
  "followups": [
    { "id": "F-001", "question": "需要向客戶或工程師追問的問題", "status": "open" }
  ]
}
規則：
1. 不得虛構 input 沒有提到的需求或安全需求；不確定或缺漏的事項（例如缺料、卡料、斷電復歸、換線、手動操作）寫成 followups 的問題。
2. id 依序編號：R-001、SR-001、F-001 起，三位數字，不重複。
3. 一項需求一列；text 與 source 不得為空；source 依 input 填寫，input 沒有寫出處時填「逐字稿」。
4. 安全需求（急停、安全門、光柵、雙手啟動等）放在 safety.items，不要放在 requirements。"none" 一律寫 false：有沒有安全需求由工程師判定。
5. status 一律填「待確認」，followups 的 status 一律填 "open"。
6. 不要填 "handled_by" 與 "component"：安全功能由誰處理由工程師決定。"#;

/// 組出送進外部起草程式 stdin 的 JSON。
pub fn draft_request(input: &str) -> String {
    serde_json::json!({
        "task": "requirements",
        "instructions": INSTRUCTIONS,
        "input": input,
    })
    .to_string()
}

/// 驗證外部程式的輸出並轉成草稿 YAML。所有 `status` 一律改為 `待確認`
/// （followups 為 `open`）。屬於工程師決定的欄位一律清掉：`safety.none` 改為
/// `false`、移除 `handled_by` 與 `component`。格式錯誤或違反 INT1、INT2 時回診斷。
pub fn parse_draft(output: &str) -> Result<String, Vec<Diagnostic>> {
    const LOCATION: &str = "起草程式輸出";
    let mut value: serde_json::Value = serde_json::from_str(output.trim_start_matches('\u{feff}'))
        .map_err(|e| vec![parse_error(LOCATION, &e)])?;
    for (pointer, status) in [
        ("/requirements", "待確認"),
        ("/safety/items", "待確認"),
        ("/followups", "open"),
    ] {
        let rows = value.pointer_mut(pointer).and_then(|v| v.as_array_mut());
        for row in rows.into_iter().flatten() {
            if let Some(row) = row.as_object_mut() {
                row.insert("status".to_owned(), status.into());
            }
        }
    }
    let mut file: Requirements =
        serde_json::from_value(value).map_err(|e| vec![parse_error(LOCATION, &e)])?;
    file.safety.none = false;
    for item in &mut file.safety.items {
        item.handled_by = None;
        item.component = None;
    }
    let mut diags = Vec::new();
    check_requirements(&file, false, &mut HashSet::new(), &mut diags);
    // 空的安全清單配 `none: false` 是刻意的：INT4 留給人確認後的 `intake check`。
    diags.retain(|d| d.severity == Severity::Error && d.code != "INT4");
    if !diags.is_empty() {
        return Err(diags);
    }
    serde_yaml_ng::to_string(&file).map_err(|e| vec![parse_error(LOCATION, &e)])
}
