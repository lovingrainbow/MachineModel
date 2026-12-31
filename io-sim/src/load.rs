//! 讀模擬行為與情境檔（格式見 `plans/2027-01-01-p4-p8-formats.md` §1、§2）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use machine_model::diag::Diagnostic;
use machine_model::strict::StrictMap;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::Value;

/// 一個 Unit 類型的模擬行為（`sim/<類型id>.yaml`）。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimSpec {
    #[serde(rename = "type")]
    pub(crate) ty: String,
    pub(crate) type_version: u32,
    #[serde(default)]
    pub(crate) initial: StrictMap<Value>,
    #[serde(default)]
    pub(crate) transitions: Vec<Transition>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transition {
    #[serde(default)]
    pub(crate) when: StrictMap<Value>,
    #[serde(default)]
    pub(crate) immediately: StrictMap<Value>,
    /// 有號數，負值才能以 SIM3 回報。
    pub(crate) after_ms: i64,
    #[serde(default)]
    pub(crate) set: StrictMap<Value>,
}

/// Tag id → 期望或要寫入的值。
pub(crate) type Values = BTreeMap<String, Value>;

/// 一個情境，附帶所在檔案的 `never` 條件。
#[derive(Debug, Clone)]
pub struct Scenario {
    pub name: String,
    pub(crate) never: Vec<Values>,
    pub(crate) steps: Vec<Step>,
}

#[derive(Debug, Clone)]
pub(crate) enum Step {
    Set(Values),
    Until {
        values: Values,
        timeout: Duration,
    },
    Expect(Values),
    Delay(Duration),
    Force {
        unit: String,
        pin: String,
        value: Value,
    },
    Unforce {
        unit: String,
        pin: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    never: Vec<StrictMap<Value>>,
    scenarios: Vec<RawScenario>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScenario {
    name: String,
    steps: Vec<RawStep>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    set: Option<StrictMap<Value>>,
    until: Option<StrictMap<Value>>,
    timeout_ms: Option<u64>,
    expect: Option<StrictMap<Value>>,
    delay_ms: Option<u64>,
    force: Option<RawForce>,
    unforce: Option<RawPin>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawForce {
    unit: String,
    pin: String,
    value: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPin {
    unit: String,
    pin: String,
}

fn parse<T: DeserializeOwned>(name: &str, text: &str) -> Result<T, Diagnostic> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_yaml_ng::from_str(text).map_err(|e| {
        let detail = e.to_string();
        let message = if detail.contains("unknown field") {
            format!("未知欄位：{detail}")
        } else {
            format!("YAML 格式或型別錯誤：{detail}")
        };
        Diagnostic::error("PARSE", name, message)
    })
}

/// 讀多份模擬行為：`(檔名, 內容)`。檔名（不含副檔名）必須等於 `type`。
pub fn load_sim_specs(sources: &[(&str, &str)]) -> Result<Vec<SimSpec>, Vec<Diagnostic>> {
    let mut specs = Vec::new();
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for (name, text) in sources {
        match parse::<SimSpec>(name, text) {
            Err(d) => errors.push(d),
            Ok(spec) => {
                if Path::new(name)
                    .file_stem()
                    .is_none_or(|s| s != spec.ty.as_str())
                {
                    errors.push(Diagnostic::error(
                        "SIM1",
                        *name,
                        format!("檔名必須是類型 id `{}`", spec.ty),
                    ));
                }
                if !seen.insert(spec.ty.clone()) {
                    errors.push(Diagnostic::error(
                        "SIM1",
                        *name,
                        format!("類型 `{}` 有重複的模擬行為", spec.ty),
                    ));
                }
                specs.push(spec);
            }
        }
    }
    if errors.is_empty() {
        Ok(specs)
    } else {
        Err(errors)
    }
}

/// 讀多份情境檔：`(檔名, 內容)`。回傳的順序是傳入順序，檔內順序不變。
pub fn load_scenarios(sources: &[(&str, &str)]) -> Result<Vec<Scenario>, Vec<Diagnostic>> {
    let mut out: Vec<Scenario> = Vec::new();
    let mut errors = Vec::new();
    let mut names = BTreeSet::new();
    for (file, text) in sources {
        let raw: RawFile = match parse(file, text) {
            Ok(r) => r,
            Err(d) => {
                errors.push(d);
                continue;
            }
        };
        let never: Vec<Values> = raw.never.into_iter().map(|m| m.0).collect();
        if never.iter().any(BTreeMap::is_empty) {
            errors.push(Diagnostic::error("PARSE", *file, "`never` 的條件不得為空"));
        }
        for s in raw.scenarios {
            if !names.insert(s.name.clone()) {
                errors.push(Diagnostic::error(
                    "PARSE",
                    *file,
                    format!("情境名稱 `{}` 重複", s.name),
                ));
            }
            let mut steps = Vec::new();
            for (i, raw) in s.steps.into_iter().enumerate() {
                match step(raw) {
                    Ok(step) => steps.push(step),
                    Err(message) => errors.push(Diagnostic::error(
                        "PARSE",
                        format!("{file} 情境 `{}` 第 {} 步", s.name, i + 1),
                        message,
                    )),
                }
            }
            out.push(Scenario {
                name: s.name,
                never: never.clone(),
                steps,
            });
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

fn step(raw: RawStep) -> Result<Step, &'static str> {
    let kinds = [
        raw.set.is_some(),
        raw.until.is_some(),
        raw.expect.is_some(),
        raw.delay_ms.is_some(),
        raw.force.is_some(),
        raw.unforce.is_some(),
    ];
    if kinds.into_iter().filter(|k| *k).count() != 1 {
        return Err("每一步必須恰好是 set、until、expect、delay_ms、force、unforce 其中一種");
    }
    if raw.until.is_some() != raw.timeout_ms.is_some() {
        return Err("`until` 與 `timeout_ms` 必須一起出現");
    }
    let values = |m: StrictMap<Value>| {
        if m.is_empty() {
            Err("`set`、`until`、`expect` 不得為空")
        } else {
            Ok(m.0)
        }
    };
    if let Some(m) = raw.set {
        return values(m).map(Step::Set);
    }
    if let Some(m) = raw.until {
        let timeout = Duration::from_millis(raw.timeout_ms.unwrap_or_default());
        return values(m).map(|values| Step::Until { values, timeout });
    }
    if let Some(m) = raw.expect {
        return values(m).map(Step::Expect);
    }
    if let Some(ms) = raw.delay_ms {
        return Ok(Step::Delay(Duration::from_millis(ms)));
    }
    if let Some(f) = raw.force {
        return Ok(Step::Force {
            unit: f.unit,
            pin: f.pin,
            value: f.value,
        });
    }
    raw.unforce
        .map(|p| Step::Unforce {
            unit: p.unit,
            pin: p.pin,
        })
        .ok_or("空的步驟")
}
