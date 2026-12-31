//! 規則 SIM1～SIM6。

use std::collections::{BTreeMap, BTreeSet};

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::resolve::{ResolvedModel, ResolvedUnit};
use machine_model::types::{DataType, ScalarType};
use machine_model::unit_type::{FieldPin, UnitType};

use crate::Value;
use crate::load::{Scenario, SimSpec, Step, Values};

/// 把值轉成型別 `ty` 的寫法；不相符（含陣列）回 `None`。
pub(crate) fn coerce(ty: &str, value: &Value) -> Option<Value> {
    let ty = DataType::parse(ty).ok().filter(|t| !t.array)?;
    let int = |v: &Value, min: i128, max: i128| match v {
        Value::Int(i) if (min..=max).contains(&i128::from(*i)) => Some(Value::Int(*i)),
        _ => None,
    };
    match (ty.scalar, value) {
        (ScalarType::Bool, Value::Bool(b)) => Some(Value::Bool(*b)),
        (ScalarType::Bool, Value::Int(i @ (0 | 1))) => Some(Value::Bool(*i == 1)),
        (ScalarType::Int16, v) => int(v, i16::MIN.into(), i16::MAX.into()),
        (ScalarType::Uint16, v) => int(v, 0, u16::MAX.into()),
        (ScalarType::Int32, v) => int(v, i32::MIN.into(), i32::MAX.into()),
        (ScalarType::Uint32, v) => int(v, 0, u32::MAX.into()),
        (ScalarType::Int64, v) => int(v, i64::MIN.into(), i64::MAX.into()),
        (ScalarType::Uint64, v) => int(v, 0, u64::MAX.into()),
        #[allow(clippy::cast_precision_loss)]
        (ScalarType::Float32 | ScalarType::Float64, Value::Int(i)) => Some(Value::Float(*i as f64)),
        (ScalarType::Float32 | ScalarType::Float64, Value::Float(f)) if f.is_finite() => {
            Some(Value::Float(*f))
        }
        (ScalarType::Text(n), Value::Text(s)) if s.len() <= usize::from(n) => {
            Some(Value::Text(s.clone()))
        }
        _ => None,
    }
}

/// 型別的零值（`false`、0、空字串）。
pub(crate) fn zero(ty: &str) -> Value {
    match DataType::parse(ty).map(|t| t.scalar) {
        Ok(ScalarType::Bool) => Value::Bool(false),
        Ok(ScalarType::Float32 | ScalarType::Float64) => Value::Float(0.0),
        Ok(ScalarType::Text(_)) => Value::Text(String::new()),
        _ => Value::Int(0),
    }
}

/// 單元接到 Tag 的接腳。
pub(crate) fn bound<'a>(unit: &'a ResolvedUnit, pin: &str) -> Option<&'a str> {
    unit.bind.get(pin)?.as_deref()
}

/// 靜態檢查模擬行為與情境。回傳全部診斷（SIM6 是警告，其餘是錯誤）。
pub fn check(
    model: &ResolvedModel,
    catalog: &UnitCatalog,
    specs: &[SimSpec],
    scenarios: &[Scenario],
) -> Vec<Diagnostic> {
    let mut out = check_specs(catalog, specs);
    missing_behaviour(model, catalog, specs, &mut out);
    check_scenarios(model, catalog, specs, scenarios, &mut out);
    let mut unique: Vec<Diagnostic> = Vec::new();
    for d in out {
        if !unique.contains(&d) {
            unique.push(d);
        }
    }
    unique
}

/// SIM1～SIM3。
pub(crate) fn check_specs(catalog: &UnitCatalog, specs: &[SimSpec]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for spec in specs {
        let at = format!("sim[{}]", spec.ty);
        let Some(ty) = catalog.get(&spec.ty) else {
            out.push(Diagnostic::error(
                "SIM1",
                at,
                format!("類型 `{}` 不存在", spec.ty),
            ));
            continue;
        };
        if ty.version != spec.type_version {
            out.push(Diagnostic::error(
                "SIM1",
                &at,
                format!(
                    "type_version 是 {}，但類型 `{}` 目前是 {}",
                    spec.type_version, ty.id, ty.version
                ),
            ));
        }
        let inputs = &ty.field.input.0;
        check_pins(
            &at,
            "initial",
            &spec.initial.0,
            inputs,
            "field.in",
            &mut out,
        );
        for (i, t) in spec.transitions.iter().enumerate() {
            let at = format!("{at}.transitions[{i}]");
            check_pins(
                &at,
                "when",
                &t.when.0,
                &ty.field.output.0,
                "field.out",
                &mut out,
            );
            check_pins(
                &at,
                "immediately",
                &t.immediately.0,
                inputs,
                "field.in",
                &mut out,
            );
            check_pins(&at, "set", &t.set.0, inputs, "field.in", &mut out);
            if t.after_ms < 0 {
                out.push(Diagnostic::error("SIM3", &at, "after_ms 不得小於 0"));
            }
            for (name, empty) in [("when", t.when.is_empty()), ("set", t.set.is_empty())] {
                if empty {
                    out.push(Diagnostic::error("SIM3", &at, format!("`{name}` 不得為空")));
                }
            }
        }
    }
    out
}

/// SIM2。
fn check_pins(
    at: &str,
    key: &str,
    values: &Values,
    pins: &BTreeMap<String, FieldPin>,
    side: &str,
    out: &mut Vec<Diagnostic>,
) {
    for (name, value) in values {
        let problem = match pins.get(name) {
            None => format!("`{name}` 不是 {side} 接腳"),
            Some(pin) if coerce(&pin.ty, value).is_none() => {
                format!("`{name}` 的值與型別 `{}` 不符", pin.ty)
            }
            Some(_) => continue,
        };
        out.push(Diagnostic::error("SIM2", format!("{at}.{key}"), problem));
    }
}

fn missing_behaviour(
    model: &ResolvedModel,
    catalog: &UnitCatalog,
    specs: &[SimSpec],
    out: &mut Vec<Diagnostic>,
) {
    let used: BTreeSet<&str> = model.units.iter().map(|u| u.ty.as_str()).collect();
    for id in used {
        let has_io = catalog
            .get(id)
            .is_some_and(|t| !t.field.input.is_empty() && !t.field.output.is_empty());
        if has_io && !specs.iter().any(|s| s.ty == id) {
            out.push(Diagnostic::warning(
                "SIM6",
                format!("types[{id}]"),
                format!("類型 `{id}` 有 field.in 與 field.out，但沒有模擬行為"),
            ));
        }
    }
}

/// SIM4、SIM5。
fn check_scenarios(
    model: &ResolvedModel,
    catalog: &UnitCatalog,
    specs: &[SimSpec],
    scenarios: &[Scenario],
    out: &mut Vec<Diagnostic>,
) {
    let types: BTreeMap<&str, (&ResolvedUnit, &UnitType)> = model
        .units
        .iter()
        .filter_map(|u| Some((u.id.as_str(), (u, catalog.get(&u.ty)?))))
        .collect();
    // 被模擬器驅動或 `field.out` 綁定的 Tag → 原因。
    let mut owned: BTreeMap<&str, &str> = BTreeMap::new();
    for &(unit, ty) in types.values() {
        let driven = specs
            .iter()
            .filter(|s| s.ty == unit.ty)
            .flat_map(|s| &s.transitions)
            .flat_map(|t| t.immediately.0.keys().chain(t.set.0.keys()));
        for pin in driven {
            if let Some(tag) = bound(unit, pin) {
                owned.insert(tag, "由模擬器驅動");
            }
        }
        for pin in ty.field.output.0.keys() {
            if let Some(tag) = bound(unit, pin) {
                owned.insert(tag, "綁在 field.out 接腳");
            }
        }
    }
    let values = |at: &str, values: &Values, out: &mut Vec<Diagnostic>| {
        for (id, value) in values {
            let problem = match model.tag(id) {
                None => format!("Tag `{id}` 不存在"),
                Some(tag) if coerce(&tag.ty, value).is_none() => {
                    format!("Tag `{id}` 的值與型別 `{}` 不符", tag.ty)
                }
                Some(_) => continue,
            };
            out.push(Diagnostic::error("SIM4", at, problem));
        }
    };
    for s in scenarios {
        for (i, never) in s.never.iter().enumerate() {
            values(&format!("never[{i}]"), never, out);
        }
        for (i, step) in s.steps.iter().enumerate() {
            let at = format!("情境 `{}` 第 {} 步", s.name, i + 1);
            let (unit, pin, value) = match step {
                Step::Set(m) => {
                    values(&at, m, out);
                    for id in m.keys() {
                        if let Some(why) = owned.get(id.as_str()) {
                            out.push(Diagnostic::error(
                                "SIM5",
                                &at,
                                format!("`set` 不得寫 `{id}`：{why}"),
                            ));
                        }
                    }
                    continue;
                }
                Step::Until { values: m, .. } | Step::Expect(m) => {
                    values(&at, m, out);
                    continue;
                }
                Step::Delay(_) => continue,
                Step::Force { unit, pin, value } => (unit, pin, Some(value)),
                Step::Unforce { unit, pin } => (unit, pin, None),
            };
            let problem = match types.get(unit.as_str()) {
                None => format!("單元 `{unit}` 不存在"),
                Some((u, ty)) => match ty.field.input.get(pin) {
                    None => format!("`{unit}.{pin}` 不是 field.in 接腳"),
                    Some(_) if bound(u, pin).is_none() => format!("`{unit}.{pin}` 沒有綁定"),
                    Some(p) if value.is_some_and(|v| coerce(&p.ty, v).is_none()) => {
                        format!("`{unit}.{pin}` 的值與型別 `{}` 不符", p.ty)
                    }
                    Some(_) => continue,
                },
            };
            out.push(Diagnostic::error("SIM4", at, problem));
        }
    }
}
