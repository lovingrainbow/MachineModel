//! 模擬引擎：依輸出 Tag 值與經過時間產生輸入 Tag 值。

use std::collections::BTreeMap;
use std::time::Duration;

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::resolve::ResolvedModel;

use crate::check::{bound, check_specs, coerce, zero};
use crate::load::{SimSpec, Values};
use crate::{PlcIo, Value};

/// 一個單元實例的一條轉換，接腳已換成 Tag id。
struct Rule {
    /// `(輸出 Tag, 期望值)`；沒綁定的接腳在建立時就以零值判定，見 `never_matches`。
    when: Vec<(String, Value)>,
    never_matches: bool,
    immediately: Vec<(String, Value)>,
    after: Duration,
    set: Vec<(String, Value)>,
    /// `(條件成立起點, set 是否已套用)`。
    timer: Option<(Duration, bool)>,
}

/// I/O 模擬器。由 [`crate::run_scenario`] 驅動；每個情境開始時回到初值。
pub struct Simulator {
    tags: BTreeMap<String, String>,
    /// `(單元, field.in 接腳)` → `(Tag, 型別)`。
    inputs: BTreeMap<(String, String), (String, String)>,
    initial: Values,
    rules: Vec<Rule>,
    /// 沒有強制時 Tag 應有的值。
    values: Values,
    forced: Values,
    written: Values,
}

impl Simulator {
    /// 依模型與模擬行為建立；SIM1～SIM3 有錯時回全部診斷。
    pub fn new(
        model: &ResolvedModel,
        catalog: &UnitCatalog,
        specs: &[SimSpec],
    ) -> Result<Self, Vec<Diagnostic>> {
        let errors = check_specs(catalog, specs);
        if !errors.is_empty() {
            return Err(errors);
        }
        let tags: BTreeMap<String, String> = model
            .tags
            .iter()
            .map(|t| (t.id.clone(), t.ty.clone()))
            .collect();
        let mut inputs = BTreeMap::new();
        let mut initial = Values::new();
        let mut rules = Vec::new();
        for unit in &model.units {
            let Some(ty) = catalog.get(&unit.ty) else {
                continue;
            };
            for (pin, field) in &ty.field.input.0 {
                if let Some(tag) = bound(unit, pin) {
                    inputs.insert(
                        (unit.id.clone(), pin.clone()),
                        (tag.to_owned(), field.ty.clone()),
                    );
                }
            }
            let Some(spec) = specs.iter().find(|s| s.ty == unit.ty) else {
                continue;
            };
            for (pin, field) in &ty.field.input.0 {
                if let Some(tag) = bound(unit, pin) {
                    let value = spec.initial.get(pin).and_then(|v| coerce(&field.ty, v));
                    initial.insert(tag.to_owned(), value.unwrap_or_else(|| zero(&field.ty)));
                }
            }
            // `check_specs` 已保證接腳與型別正確。
            let resolve = |values: &Values| -> Vec<(String, Value)> {
                values
                    .iter()
                    .filter_map(|(pin, v)| {
                        let tag = bound(unit, pin)?;
                        let field = ty.field.input.get(pin)?;
                        Some((tag.to_owned(), coerce(&field.ty, v)?))
                    })
                    .collect()
            };
            for t in &spec.transitions {
                let mut when = Vec::new();
                let mut never_matches = false;
                for (pin, v) in &t.when.0 {
                    let Some(field) = ty.field.output.get(pin) else {
                        continue;
                    };
                    let Some(value) = coerce(&field.ty, v) else {
                        continue;
                    };
                    match bound(unit, pin) {
                        Some(tag) => when.push((tag.to_owned(), value)),
                        None => never_matches |= value != zero(&field.ty),
                    }
                }
                rules.push(Rule {
                    when,
                    never_matches,
                    immediately: resolve(&t.immediately.0),
                    after: Duration::from_millis(u64::try_from(t.after_ms).unwrap_or_default()),
                    set: resolve(&t.set.0),
                    timer: None,
                });
            }
        }
        Ok(Self {
            tags,
            inputs,
            initial,
            rules,
            values: Values::new(),
            forced: Values::new(),
            written: Values::new(),
        })
    }

    pub(crate) fn reset(&mut self, io: &mut (impl PlcIo + ?Sized)) -> Result<(), String> {
        for rule in &mut self.rules {
            rule.timer = None;
        }
        self.values = self.initial.clone();
        self.forced.clear();
        self.written.clear();
        self.flush(io)
    }

    pub(crate) fn step(&mut self, io: &mut (impl PlcIo + ?Sized)) -> Result<(), String> {
        let now = io.now();
        for rule in &mut self.rules {
            let mut matched = !rule.never_matches;
            for (tag, expected) in &rule.when {
                matched &= same(&io.read(tag)?, expected);
            }
            if !matched {
                rule.timer = None;
                continue;
            }
            if rule.timer.is_none() {
                self.values.extend(rule.immediately.iter().cloned());
            }
            let (since, mut applied) = *rule.timer.get_or_insert((now, false));
            if !applied && now.saturating_sub(since) >= rule.after {
                self.values.extend(rule.set.iter().cloned());
                applied = true;
            }
            rule.timer = Some((since, applied));
        }
        self.flush(io)
    }

    /// 情境的 `set`。強制中的 Tag 仍維持強制值，解除後才是這個值。
    pub(crate) fn set(
        &mut self,
        io: &mut (impl PlcIo + ?Sized),
        tag: &str,
        value: &Value,
    ) -> Result<(), String> {
        let value = self.typed(tag, value)?;
        self.written.remove(tag);
        self.values.insert(tag.to_owned(), value);
        self.flush(io)
    }

    pub(crate) fn force(
        &mut self,
        io: &mut (impl PlcIo + ?Sized),
        unit: &str,
        pin: &str,
        value: &Value,
    ) -> Result<(), String> {
        let (tag, ty) = self.input(unit, pin)?;
        let value = coerce(&ty, value).ok_or_else(|| format!("`{unit}.{pin}` 的值型別不符"))?;
        if !self.values.contains_key(&tag) {
            let current = io.read(&tag)?;
            self.written.insert(tag.clone(), current.clone());
            self.values.insert(tag.clone(), current);
        }
        self.forced.insert(tag, value);
        self.flush(io)
    }

    pub(crate) fn unforce(
        &mut self,
        io: &mut (impl PlcIo + ?Sized),
        unit: &str,
        pin: &str,
    ) -> Result<(), String> {
        let (tag, _) = self.input(unit, pin)?;
        self.forced.remove(&tag);
        self.flush(io)
    }

    fn input(&self, unit: &str, pin: &str) -> Result<(String, String), String> {
        self.inputs
            .get(&(unit.to_owned(), pin.to_owned()))
            .cloned()
            .ok_or_else(|| format!("`{unit}.{pin}` 不是有綁定的 field.in 接腳"))
    }

    fn typed(&self, tag: &str, value: &Value) -> Result<Value, String> {
        let ty = self
            .tags
            .get(tag)
            .ok_or_else(|| format!("Tag `{tag}` 不存在"))?;
        coerce(ty, value).ok_or_else(|| format!("Tag `{tag}` 的值與型別 `{ty}` 不符"))
    }

    /// 只寫和上次寫入不同的值。
    fn flush(&mut self, io: &mut (impl PlcIo + ?Sized)) -> Result<(), String> {
        for (tag, value) in &self.values {
            let value = self.forced.get(tag).unwrap_or(value);
            if self.written.get(tag) != Some(value) {
                io.write(tag, value)?;
                self.written.insert(tag.clone(), value.clone());
            }
        }
        Ok(())
    }
}

/// 值是否相等；整數與浮點可互比，浮點容許 `float32` 的捨入誤差。
pub(crate) fn same(a: &Value, b: &Value) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let number = |v: &Value| match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    };
    match (a, b) {
        (Value::Float(_), _) | (_, Value::Float(_)) => number(a)
            .zip(number(b))
            .is_some_and(|(x, y)| (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0)),
        _ => a == b,
    }
}
