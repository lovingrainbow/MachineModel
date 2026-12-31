//! 共用：夾具機台，以及照 `types/*.st` 行為寫的假 PLC。

#![allow(dead_code)] // 各測試檔只用到一部分。

use std::collections::BTreeMap;
use std::time::Duration;

use io_sim::{PlcIo, SimSpec, Value};
use machine_model::catalog::UnitCatalog;
use machine_model::resolve::ResolvedModel;

pub const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../st-export/tests/fixtures/cyl_station"
);

pub fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{path}")).expect("讀取夾具")
}

pub fn catalog() -> UnitCatalog {
    let names = ["fx_cylinder", "fx_machine", "fx_station"];
    let texts: Vec<String> = names
        .iter()
        .map(|n| read(&format!("types/{n}.yaml")))
        .collect();
    let refs: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(n, t)| (*n, t.as_str()))
        .collect();
    UnitCatalog::standard().with_local(&refs).expect("類型").0
}

pub fn model() -> ResolvedModel {
    machine_model::load_checked(&read("machine.yaml"), &catalog())
        .expect("機台")
        .resolved
}

pub fn specs() -> Vec<SimSpec> {
    let text = read("sim/fx_cylinder.yaml");
    io_sim::load_sim_specs(&[("sim/fx_cylinder.yaml", &text)]).expect("模擬行為")
}

/// 掃描週期。
const SCAN: Duration = Duration::from_millis(10);

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct FakePlc {
    pub tags: BTreeMap<String, Value>,
    now: Duration,
    step: i32,
    start_prev: bool,
    error_ext: bool,
    error_ret: bool,
    ext_since: Option<Duration>,
    ret_since: Option<Duration>,
    at_ext: bool,
    at_ret: bool,
    /// 故意忽略緊急停止（用來驗證情境抓得到錯誤）。
    pub ignore_estop: bool,
}

impl FakePlc {
    pub fn new() -> Self {
        let mut p = Self::default();
        for t in model().tags {
            let v = match t.ty.as_str() {
                "bool" => Value::Bool(false),
                _ => Value::Int(0),
            };
            p.tags.insert(t.id, v);
        }
        p
    }

    fn bit(&self, id: &str) -> bool {
        self.tags.get(&format!("plc1.{id}")) == Some(&Value::Bool(true))
    }

    fn int(&self, id: &str) -> i64 {
        match self.tags.get(&format!("plc1.{id}")) {
            Some(Value::Int(i)) => *i,
            _ => 0,
        }
    }

    fn put(&mut self, id: &str, v: Value) {
        self.tags.insert(format!("plc1.{id}"), v);
    }

    fn scan(&mut self) {
        let estop_ok = self.bit("X_EstopOk") || self.ignore_estop;
        let reset = self.bit("M_Reset");
        // fx_station（讀上一次掃描的氣缸狀態）
        let fault = self.error_ext || self.error_ret;
        let start = self.bit("M_Start");
        if self.bit("M_Stop") || fault || !estop_ok {
            self.step = 0;
        } else if self.step == 0 {
            if start && !self.start_prev && self.at_ret {
                self.step = 10;
            }
        } else if self.step == 10 {
            if self.at_ext {
                self.step = 20;
            }
        } else if self.at_ret {
            let n = self.int("D_DoneCount") + 1;
            self.put("D_DoneCount", Value::Int(n));
            self.step = 0;
        }
        self.start_prev = start;
        // fx_cylinder
        let lim_ext = self.bit("X_CylExtLs");
        let lim_ret = self.bit("X_CylRetLs");
        let mut req_ext = (self.step == 10 || self.bit("M_CylManExt")) && estop_ok;
        let mut req_ret = (self.step == 20 || self.bit("M_CylManRet")) && estop_ok;
        if req_ext && req_ret {
            req_ext = false;
            req_ret = false;
        }
        let now = self.now;
        let ext_in = req_ext && !lim_ext && !self.error_ext;
        let ret_in = req_ret && !lim_ret && !self.error_ret;
        self.ext_since = ext_in.then(|| self.ext_since.unwrap_or(now));
        self.ret_since = ret_in.then(|| self.ret_since.unwrap_or(now));
        let expired = |since: Option<Duration>, ms: i64| {
            since.is_some_and(|s| {
                now.saturating_sub(s) >= Duration::from_millis(u64::try_from(ms).unwrap_or(0))
            })
        };
        self.error_ext |= expired(self.ext_since, self.int("D_CylExtTime"));
        self.error_ret |= expired(self.ret_since, self.int("D_CylRetTime"));
        if reset {
            self.error_ext = false;
            self.error_ret = false;
        }
        self.at_ext = lim_ext && !lim_ret;
        self.at_ret = lim_ret && !lim_ext;
        self.put("Y_CylExt", Value::Bool(req_ext && !self.error_ext));
        self.put("Y_CylRet", Value::Bool(req_ret && !self.error_ret));
        self.put("M_CylAtExt", Value::Bool(self.at_ext));
        self.put("M_CylErrExt", Value::Bool(self.error_ext));
        self.put("M_CylErrRet", Value::Bool(self.error_ret));
        self.put(
            "M_StationFault",
            Value::Bool(self.error_ext || self.error_ret),
        );
        self.put("M_StationRunning", Value::Bool(self.step != 0));
        self.put("M_MachineRunning", Value::Bool(self.step != 0));
        self.put("M_EstopAlarm", Value::Bool(!estop_ok));
    }
}

impl PlcIo for FakePlc {
    fn read(&mut self, tag: &str) -> Result<Value, String> {
        self.tags
            .get(tag)
            .cloned()
            .ok_or_else(|| format!("沒有 {tag}"))
    }

    fn write(&mut self, tag: &str, value: &Value) -> Result<(), String> {
        let slot = self
            .tags
            .get_mut(tag)
            .ok_or_else(|| format!("沒有 {tag}"))?;
        *slot = value.clone();
        Ok(())
    }

    fn sleep(&mut self, duration: Duration) {
        let end = self.now + duration;
        while self.now < end {
            self.now += SCAN.min(end.saturating_sub(self.now));
            self.scan();
        }
    }

    fn now(&self) -> Duration {
        self.now
    }
}
