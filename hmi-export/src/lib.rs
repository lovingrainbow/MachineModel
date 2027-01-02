//! 由解析後的機台模型產生 `GeneralMachineHmi` 設定檔（`plans/2027-01-01-p2-hmi-spec.md`）。
//!
//! 本 crate 不做 I/O：[`export`] 回 `(路徑, 內容)`。安全欄位（權限、二次確認）只取自簽核檔，不猜。

mod signoff;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::naming::Prefix;
use machine_model::resolve::{ResolvedModel, ResolvedPin, ResolvedTag, ResolvedUnit};
use machine_model::schema::Scalar;
use machine_model::types::{DataType, ScalarType};
use machine_model::unit_type::WriteAction;
use serde::Serialize;
use serde_json::{Value, json};
use serde_yaml_ng::Value as YamlValue;

pub use signoff::{Button, Parameter, Selector, Signoff, SignoffEntry};

const GREEN: &str = "#22c55e";
const GREY: &str = "#64748b";
const RED: &str = "#ef4444";

/// 產生結果。
#[derive(Debug)]
pub struct Output {
    /// `config/` 底下是 HMI 設定；`review.md` 是給人簽核的清單。
    pub files: Vec<(String, String)>,
    pub warnings: Vec<Diagnostic>,
}

/// 產生設定。`draft` 為真時，未確認的按鈕也產生（僅供預覽）。
///
/// `model` 必須來自通過 `machine_model::load_checked` 的模型，且使用同一份 `catalog`。
pub fn export(
    model: &ResolvedModel,
    catalog: &UnitCatalog,
    signoff: &Signoff,
    draft: bool,
) -> Result<Output, Vec<Diagnostic>> {
    let errors = signoff::check(model, signoff);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut g = Generator {
        model,
        catalog,
        used: BTreeSet::new(),
    };
    let mut review = Review::default();
    let mut warnings = Vec::new();
    let (root_buttons, unit_buttons) = g.buttons(signoff, draft, &mut review, &mut warnings);
    let parameters = g.parameter_cards(signoff, draft, &mut review, &mut warnings);

    let mut overview = root_buttons;
    overview.extend(g.status_cards());
    let views = [
        ("overview", "機台總覽", "dashboard", overview),
        ("manual", "手動操作", "manual", unit_buttons),
        ("alarms", "警報", "alarm", g.alarm_cards()),
        ("parameters", "參數", "settings", parameters),
        ("io_monitor", "I/O 監看", "io", g.io_cards()),
    ];

    let header = format!(
        "# 由 machinemodel export-hmi 產生，請勿手改（來源 {}）。未經實機驗證。{}\n",
        model.fingerprint.source_hash,
        if draft {
            "\n# 草稿：含未簽核的項目，不可上線。"
        } else {
            ""
        }
    );
    let mut files = Vec::new();
    let mut screens = Vec::new();
    for (id, title, icon, cards) in views {
        if cards.is_empty() {
            continue;
        }
        let file = format!("views/{id}.yaml");
        screens.push(json!({ "id": id, "title": title, "icon": icon, "view_file": file }));
        let view = View {
            schema_version: 1,
            screen_id: id,
            title,
            layout: "grid_cards",
            cards,
        };
        files.push((format!("config/{file}"), yaml(&header, &view)));
    }
    let Some(default_screen) = screens.first().map(|s| s["id"].clone()) else {
        return Err(vec![Diagnostic::error(
            "HMI0",
            "machine",
            "沒有任何可顯示的接腳",
        )]);
    };
    files.push((
        "config/screens.yaml".into(),
        yaml(
            &header,
            &json!({ "schema_version": 1, "default_screen": default_screen, "screens": screens }),
        ),
    ));
    let running = g.running_tag();
    if running.is_none() {
        warnings.push(Diagnostic::warning(
            "HMI4",
            "units",
            "根單元沒有綁定 `at_running`：HMI 的手動畫面會一律停用",
        ));
    }
    files.push((
        "config/interlock.yaml".into(),
        yaml(&header, &json!({ "auto_running_tag": running })),
    ));
    files.push((
        "config/virtual_tags.yaml".into(),
        yaml(&header, &json!({ "tags": g.virtual_tags() })),
    ));
    files.push(("review.md".into(), review.render(&model.machine_id, draft)));
    files.sort();
    Ok(Output { files, warnings })
}

#[derive(Serialize)]
struct View<'a> {
    schema_version: u32,
    screen_id: &'a str,
    title: &'a str,
    layout: &'a str,
    cards: Vec<YamlValue>,
}

fn to_yaml_value(value: &impl Serialize) -> YamlValue {
    serde_yaml_ng::to_value(value).expect("YAML 值轉換")
}

fn yaml(header: &str, value: &impl Serialize) -> String {
    // 只含字串鍵的資料，序列化不會失敗。
    let body = serde_yaml_ng::to_string(value).expect("YAML 序列化");
    format!("{header}{body}")
}

struct Generator<'a> {
    model: &'a ResolvedModel,
    catalog: &'a UnitCatalog,
    /// 畫面引用過的 Tag。
    used: BTreeSet<&'a str>,
}

/// 接腳與它綁定的 Tag。
type Bound<'a> = (&'a ResolvedPin, &'a ResolvedTag);

impl<'a> Generator<'a> {
    fn root(&self) -> Option<&'a ResolvedUnit> {
        self.model.units.iter().find(|u| u.parent.is_none())
    }

    fn running_tag(&mut self) -> Option<&'a str> {
        let tag = self.root()?.bind.get("at_running")?.as_deref()?;
        self.used.insert(tag);
        Some(tag)
    }

    fn title(&self, unit: &ResolvedUnit) -> String {
        let ty = self
            .catalog
            .get(&unit.ty)
            .map_or(unit.ty.as_str(), |t| t.title.as_str());
        format!("{ty}（{}）", unit.id)
    }

    /// 單元中符合前綴且有綁定的接腳。
    fn pins(&mut self, unit: &ResolvedUnit, prefixes: &[Prefix]) -> Vec<Bound<'a>> {
        let model = self.model;
        let found: Vec<Bound<'a>> = model
            .pins
            .iter()
            .filter(|p| p.unit_id == unit.id && prefixes.contains(&p.prefix))
            .filter_map(|p| Some((p, model.tag(p.tag.as_deref()?)?)))
            .collect();
        self.used.extend(found.iter().map(|(_, t)| t.id.as_str()));
        found
    }

    fn buttons(
        &mut self,
        signoff: &Signoff,
        draft: bool,
        review: &mut Review,
        warnings: &mut Vec<Diagnostic>,
    ) -> (Vec<YamlValue>, Vec<YamlValue>) {
        let (mut root_cards, mut unit_cards) = (Vec::new(), Vec::new());
        for unit in &self.model.units {
            let mut items = Vec::new();
            let mut selectors = Vec::new();
            for (pin, tag) in self.pins(unit, &[Prefix::Man]) {
                let name = format!("{}.{}", unit.id, pin.pin);
                let label = label(pin, tag);
                // 心跳由 DataService 自己寫，不是按鈕。
                if pin.action == Some(WriteAction::Heartbeat) {
                    continue;
                }
                if is_int_scalar(tag) {
                    if let Some(values) = pin.values.as_ref().filter(|v| v.len() >= 2) {
                        if let Some(s) = signoff.selectors.iter().find(|s| s.pin == name) {
                            review.selector(s, label, &tag.id);
                            if s.confirmed || draft {
                                selectors.push(selector_card(&unit.id, pin, tag, values, s));
                            }
                        } else {
                            review.skip(&name, label, "簽核檔沒有列出");
                        }
                    } else {
                        warnings.push(Diagnostic::warning(
                            "HMI3",
                            &name,
                            "整數操作接腳沒有宣告至少 2 項 `values`，沒有對應的操作卡片，未產生",
                        ));
                        review.skip(&name, label, "整數操作接腳沒有至少 2 項 values，未產生");
                    }
                    continue;
                }
                if scalar(tag) != Some(ScalarType::Bool) {
                    warnings.push(Diagnostic::warning(
                        "HMI3",
                        &name,
                        format!("型別 `{}` 沒有對應的操作卡片，未產生", tag.ty),
                    ));
                    review.skip(
                        &name,
                        label,
                        "型別不是 bool 或含 values 的整數標量，HMI 沒有對應卡片",
                    );
                    continue;
                }
                let Some(action) = pin.action else {
                    warnings.push(Diagnostic::warning(
                        "HMI5",
                        &name,
                        "類型檔沒有宣告 `action`，無法決定按鈕怎麼放開，未產生",
                    ));
                    review.skip(&name, label, "類型檔沒有宣告 action");
                    continue;
                };
                let Some(b) = signoff.buttons.iter().find(|b| b.pin == name) else {
                    review.skip(&name, label, "簽核檔沒有列出");
                    continue;
                };
                review.button(b, action, label, &tag.id);
                if !b.confirmed && !draft {
                    continue;
                }
                let writes: &[(&str, &str, bool)] = match action {
                    WriteAction::Latch => &[("：開", "set", true), ("：關", "reset", false)],
                    WriteAction::Jog => &[("", "jog", true)],
                    WriteAction::Pulse | WriteAction::Heartbeat => &[("", "pulse", true)],
                };
                for (suffix, op, value) in writes {
                    items.push(json!({
                        "label": format!("{label}{suffix}"),
                        "write_tag": tag.id,
                        "action": op,
                        "write_value": value,
                        "permission": b.permission,
                        "confirm": b.confirm,
                    }));
                }
            }
            let target = if unit.parent.is_none() {
                &mut root_cards
            } else {
                &mut unit_cards
            };
            if !items.is_empty() {
                target.push(to_yaml_value(&json!({
                    "type": "action_card",
                    "id": format!("{}_actions", unit.id),
                    "title": format!("{} 操作", self.title(unit)),
                    "buttons": items,
                    "span": [2, 1],
                })));
            }
            target.extend(selectors);
        }
        (root_cards, unit_cards)
    }

    fn status_cards(&mut self) -> Vec<YamlValue> {
        let mut cards = Vec::new();
        for unit in &self.model.units {
            let pins = self.pins(
                unit,
                &[
                    Prefix::At,
                    Prefix::Sts,
                    Prefix::Count,
                    Prefix::Pv,
                    Prefix::Msg,
                ],
            );
            let mut rest = Vec::with_capacity(pins.len());
            let mut boards = Vec::new();
            for (pin, tag) in pins {
                if pin.prefix == Prefix::At && is_int_scalar(tag) {
                    if let Some(values) = pin.values.as_ref().filter(|v| !v.is_empty()) {
                        boards.push(message_board_card(&unit.id, pin, tag, Some(values)));
                        continue;
                    }
                }
                if pin.prefix == Prefix::Msg {
                    if matches!(scalar(tag), Some(ScalarType::Text(_))) {
                        boards.push(message_board_card(&unit.id, pin, tag, None));
                    }
                    continue;
                }
                rest.push((pin, tag));
            }
            let title = self.title(unit);
            cards.extend(split(
                &unit.id,
                "status",
                &title,
                rest,
                LampKind::Indicator,
                label,
            ));
            cards.extend(boards);
        }
        cards
    }

    fn alarm_cards(&mut self) -> Vec<YamlValue> {
        let mut cards = Vec::new();
        for unit in &self.model.units {
            let pins = self.pins(unit, &[Prefix::Error]);
            let title = self.title(unit);
            cards.extend(split(
                &unit.id,
                "alarms",
                &title,
                pins,
                LampKind::Alarm,
                |p, t| alarm_label(unit, p, t),
            ));
        }
        cards
    }

    fn parameter_cards(
        &mut self,
        signoff: &Signoff,
        draft: bool,
        review: &mut Review,
        warnings: &mut Vec<Diagnostic>,
    ) -> Vec<YamlValue> {
        let mut cards = Vec::new();
        for unit in &self.model.units {
            let pins = self.pins(unit, &[Prefix::Par]);
            let mut readonly = Vec::with_capacity(pins.len());
            let mut inputs = Vec::new();
            for (pin, tag) in pins {
                let name = format!("{}.{}", unit.id, pin.pin);
                let label = label(pin, tag);
                if !is_numeric_scalar(tag) {
                    warnings.push(Diagnostic::warning(
                        "HMI6",
                        &name,
                        format!("型別 `{}` 不是非陣列數值型別，無法產生可寫參數元件", tag.ty),
                    ));
                    review.skip(&name, label, "型別不是非陣列數值型別，無法產生可寫參數元件");
                    readonly.push((pin, tag));
                } else if let Some(p) = signoff.parameters.iter().find(|p| p.pin == name) {
                    review.parameter(p, label, &tag.id);
                    if p.confirmed || draft {
                        inputs.push(numeric_input_card(&unit.id, pin, tag, p));
                    } else {
                        readonly.push((pin, tag));
                    }
                } else {
                    review.skip(&name, label, "簽核檔沒有列出（僅唯讀顯示）");
                    readonly.push((pin, tag));
                }
            }
            let title = self.title(unit);
            cards.extend(inputs);
            cards.extend(split(
                &unit.id,
                "parameters",
                &title,
                readonly,
                LampKind::Indicator,
                label,
            ));
        }
        cards
    }

    fn io_cards(&mut self) -> Vec<YamlValue> {
        let model = self.model;
        let mut cards = Vec::new();
        for unit in &model.units {
            let Some(ty) = self.catalog.get(&unit.ty) else {
                continue;
            };
            let title = self.title(unit);
            for (kind, name, pins) in [
                ("inputs", "輸入", &ty.field.input.0),
                ("outputs", "輸出", &ty.field.output.0),
            ] {
                let tags: Vec<&'a ResolvedTag> = pins
                    .keys()
                    .filter_map(|pin| model.tag(unit.bind.get(pin)?.as_deref()?))
                    .collect();
                self.used.extend(tags.iter().map(|t| t.id.as_str()));
                let rows = tags
                    .iter()
                    .map(|t| {
                        let label = t.label.as_deref().unwrap_or(&t.id);
                        CardRow {
                            label: format!("{} {label}", t.address),
                            tag: t,
                            unit: t.unit.as_deref(),
                            alarm_priority: None,
                        }
                    })
                    .collect();
                cards.extend(rows_to_cards(
                    &format!("{}_{kind}", unit.id),
                    &format!("{title} {name}"),
                    rows,
                    LampKind::Indicator,
                ));
            }
        }
        cards
    }

    /// 離線預覽用的點位清單（HMI `virtual_tags.yaml`）。
    fn virtual_tags(&self) -> Vec<Value> {
        self.model
            .tags
            .iter()
            .filter(|t| self.used.contains(t.id.as_str()))
            .map(|t| {
                let (kind, zero) = match scalar(t) {
                    Some(ScalarType::Bool) => ("bool", json!(false)),
                    Some(ScalarType::Float32 | ScalarType::Float64) => ("float", json!(0.0)),
                    Some(ScalarType::Text(_)) => ("text", json!("")),
                    _ => ("int", json!(0)),
                };
                let initial = match (&t.default, kind) {
                    (Some(Scalar::Bool(b)), "bool") => json!(b),
                    (Some(Scalar::Int(i)), "int") => json!(i),
                    #[allow(clippy::cast_precision_loss)]
                    (Some(Scalar::Int(i)), "float") => json!(*i as f64),
                    (Some(Scalar::Float(f)), "float") => json!(f),
                    (Some(Scalar::Text(s)), "text") => json!(s),
                    _ => zero,
                };
                json!({ "name": t.id, "type": kind, "initial": initial })
            })
            .collect()
    }
}

pub(crate) fn scalar(tag: &ResolvedTag) -> Option<ScalarType> {
    DataType::parse(&tag.ty)
        .ok()
        .filter(|t| !t.array)
        .map(|t| t.scalar)
}

pub(crate) fn is_int_scalar(tag: &ResolvedTag) -> bool {
    DataType::parse(&tag.ty)
        .ok()
        .filter(|t| !t.array)
        .and_then(|t| t.int_bounds())
        .is_some()
}

pub(crate) fn is_numeric_scalar(tag: &ResolvedTag) -> bool {
    matches!(
        scalar(tag),
        Some(
            ScalarType::Int16
                | ScalarType::Uint16
                | ScalarType::Int32
                | ScalarType::Uint32
                | ScalarType::Int64
                | ScalarType::Uint64
                | ScalarType::Float32
                | ScalarType::Float64
        )
    )
}

fn label<'a>(pin: &'a ResolvedPin, tag: &'a ResolvedTag) -> &'a str {
    tag.label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&pin.label)
}

fn number_format(tag: &ResolvedTag) -> &'static str {
    if matches!(scalar(tag), Some(ScalarType::Float32 | ScalarType::Float64)) {
        "%.2f"
    } else {
        "%d"
    }
}

fn confirm_message(entry: &SignoffEntry, prefix: &str, title: &str) -> Option<String> {
    if !entry.confirm {
        return None;
    }
    Some(
        entry
            .confirm_message
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map_or_else(|| format!("{prefix}{title}？"), str::to_owned),
    )
}

#[derive(Serialize)]
struct MessageBoardCard<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
    title: &'a str,
    source_tag: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<&'a BTreeMap<i64, String>>,
    empty_text: &'static str,
    span: [u32; 2],
}

fn message_board_card(
    unit_id: &str,
    pin: &ResolvedPin,
    tag: &ResolvedTag,
    values: Option<&BTreeMap<i64, String>>,
) -> YamlValue {
    to_yaml_value(&MessageBoardCard {
        kind: "message_board",
        id: format!("{unit_id}_{}", pin.pin),
        title: label(pin, tag),
        source_tag: &tag.id,
        values,
        empty_text: "目前無訊息",
        span: [1, 1],
    })
}

#[derive(Serialize)]
struct NumericInputCard<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
    title: &'a str,
    write_tag: &'a str,
    unit: &'a str,
    format: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<f64>,
    permission: &'a str,
    confirm: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    confirm_message: Option<String>,
    span: [u32; 2],
}

fn numeric_input_card(
    unit_id: &str,
    pin: &ResolvedPin,
    tag: &ResolvedTag,
    entry: &Parameter,
) -> YamlValue {
    let title = label(pin, tag);
    let (min, max) = match (tag.min.or(pin.min), tag.max.or(pin.max)) {
        (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() && lo < hi => (Some(lo), Some(hi)),
        _ => (None, None),
    };
    to_yaml_value(&NumericInputCard {
        kind: "numeric_input",
        id: format!("{unit_id}_{}", pin.pin),
        title,
        write_tag: &tag.id,
        unit: pin.unit.as_deref().or(tag.unit.as_deref()).unwrap_or(""),
        format: number_format(tag),
        min,
        max,
        permission: &entry.permission,
        confirm: entry.confirm,
        confirm_message: confirm_message(entry, "確認修改", title),
        span: [1, 1],
    })
}

#[derive(Serialize)]
struct SelectorOption<'a> {
    label: &'a str,
    value: i64,
}

#[derive(Serialize)]
struct SelectorCard<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
    title: &'a str,
    write_tag: &'a str,
    options: Vec<SelectorOption<'a>>,
    permission: &'a str,
    confirm: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    confirm_message: Option<String>,
    span: [u32; 2],
}

fn selector_card(
    unit_id: &str,
    pin: &ResolvedPin,
    tag: &ResolvedTag,
    values: &BTreeMap<i64, String>,
    entry: &Selector,
) -> YamlValue {
    let title = label(pin, tag);
    let options = values
        .iter()
        .map(|(&value, text)| SelectorOption {
            label: text.as_str(),
            value,
        })
        .collect();
    to_yaml_value(&SelectorCard {
        kind: "selector",
        id: format!("{unit_id}_{}", pin.pin),
        title,
        write_tag: &tag.id,
        options,
        permission: &entry.permission,
        confirm: entry.confirm,
        confirm_message: confirm_message(entry, "確認切換", title),
        span: [1, 1],
    })
}

/// 依覆寫優先序決定警報文字：`units[].messages` > 非空 `tags[].label` > 類型檔預設 `message`。
fn alarm_label<'a>(unit: &'a ResolvedUnit, pin: &'a ResolvedPin, tag: &'a ResolvedTag) -> &'a str {
    unit.messages
        .get(&pin.pin)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| tag.label.as_deref().filter(|s| !s.trim().is_empty()))
        .or(pin.message.as_deref())
        .unwrap_or_else(|| label(pin, tag))
}

/// 依 `priority`（省略預設 `50`）換算 HMI `alarm_priority`（規格：`70～100` → `high`，`1～69` → `medium`）。
fn alarm_priority(pin: &ResolvedPin) -> &'static str {
    if pin.priority.unwrap_or(50) >= 70 {
        "high"
    } else {
        "medium"
    }
}

/// 指示燈用途：區分一般狀態與進 HMI 警報中心的布林警報。
#[derive(Clone, Copy)]
enum LampKind {
    Indicator,
    Alarm,
}

struct CardRow<'a> {
    label: String,
    tag: &'a ResolvedTag,
    unit: Option<&'a str>,
    alarm_priority: Option<&'static str>,
}

fn split<'a>(
    unit: &str,
    kind: &str,
    title: &str,
    pins: Vec<Bound<'a>>,
    lamp_kind: LampKind,
    name: impl Fn(&'a ResolvedPin, &'a ResolvedTag) -> &'a str,
) -> Vec<YamlValue> {
    let rows = pins
        .into_iter()
        .map(|(p, t)| CardRow {
            label: name(p, t).to_owned(),
            tag: t,
            unit: p.unit.as_deref().or(t.unit.as_deref()),
            alarm_priority: matches!(lamp_kind, LampKind::Alarm).then(|| alarm_priority(p)),
        })
        .collect();
    rows_to_cards(&format!("{unit}_{kind}"), title, rows, lamp_kind)
}

/// bool 放指示燈卡，其餘純量放數值卡；陣列沒有對應卡片，略過。
fn rows_to_cards(id: &str, title: &str, rows: Vec<CardRow<'_>>, kind: LampKind) -> Vec<YamlValue> {
    let (on, is_alarm) = match kind {
        LampKind::Indicator => (GREEN, false),
        LampKind::Alarm => (RED, true),
    };
    let (mut lamps, mut metrics) = (Vec::new(), Vec::new());
    for row in rows {
        match scalar(row.tag) {
            None => {}
            Some(ScalarType::Bool) => {
                let mut item = json!({
                    "label": row.label, "tag": row.tag.id, "active_color": on, "inactive_color": GREY,
                });
                if is_alarm {
                    item["is_alarm"] = json!(true);
                    item["alarm_priority"] = json!(row.alarm_priority.unwrap_or("medium"));
                }
                lamps.push(item);
            }
            Some(ty) => {
                let float = matches!(ty, ScalarType::Float32 | ScalarType::Float64);
                metrics.push(json!({
                    "label": row.label,
                    "tag": row.tag.id,
                    "unit": row.unit.unwrap_or_default(),
                    "format": if float { "%.2f" } else { "%d" },
                }));
            }
        }
    }
    let mut cards = Vec::new();
    if !lamps.is_empty() {
        cards.push(to_yaml_value(&json!({
            "type": "status_group", "id": format!("{id}_lamps"), "title": title, "items": lamps,
        })));
    }
    if !metrics.is_empty() {
        cards.push(to_yaml_value(&json!({
            "type": "metric_group", "id": format!("{id}_values"), "title": title, "metrics": metrics,
        })));
    }
    cards
}

/// `review.md` 的內容。
#[derive(Default)]
struct Review {
    buttons: String,
    selectors: String,
    parameters: String,
    skipped: String,
}

impl Review {
    fn entry(
        target: &mut String,
        e: &SignoffEntry,
        kind: &str,
        extra: &str,
        label: &str,
        tag: &str,
    ) {
        let mark = if e.confirmed { 'x' } else { ' ' };
        let confirm = if e.confirm { "要" } else { "不要" };
        let _ = writeln!(
            target,
            "- [{mark}] `{}` {label}（`{tag}`）：{kind}、權限 {}、二次確認 {confirm}{extra}",
            e.pin, e.permission
        );
    }

    fn button(&mut self, b: &Button, action: WriteAction, label: &str, tag: &str) {
        let action = match action {
            WriteAction::Pulse => "點動",
            WriteAction::Jog => "JOG（按住）",
            WriteAction::Latch => "SET／RESET",
            WriteAction::Heartbeat => "心跳",
        };
        Self::entry(
            &mut self.buttons,
            b,
            action,
            "、啟用條件 未設定",
            label,
            tag,
        );
    }

    fn selector(&mut self, s: &Selector, label: &str, tag: &str) {
        Self::entry(&mut self.selectors, s, "下拉選單", "", label, tag);
    }

    fn parameter(&mut self, p: &Parameter, label: &str, tag: &str) {
        Self::entry(&mut self.parameters, p, "參數", "", label, tag);
    }

    fn skip(&mut self, pin: &str, label: &str, why: &str) {
        let _ = writeln!(self.skipped, "- `{pin}` {label}：{why}");
    }

    fn render(&self, machine: &str, draft: bool) -> String {
        let none = |s: &str| {
            if s.is_empty() {
                "（無）\n".to_owned()
            } else {
                s.to_owned()
            }
        };
        let state = if draft {
            "**草稿：含未簽核的項目，不可上線。**"
        } else {
            "未勾選的項目沒有產生可寫元件。"
        };
        format!(
            "# {machine} HMI 安全欄位審閱\n\n{state}\n要修改請改 `hmi/signoff.yaml` 後重新產生，不要改本檔。\n\n\
             ## 按鈕\n\n{}\n## 下拉選單\n\n{}\n## 參數\n\n{}\n## 沒有產生的操作／參數接腳\n\n{}\n## 上線前必須解決\n\n\
             - 按鈕的 `action` 要由 DataService 的 `/api/v1/operate` 執行；不支援 `action` 的 HMI 只會寫入 `true` 而不放開，不可接到實機或 Runtime。\n",
            none(&self.buttons),
            none(&self.selectors),
            none(&self.parameters),
            none(&self.skipped)
        )
    }
}
