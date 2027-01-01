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
    state: i64,
    /// 啟動、暫停、原點復歸、異常復歸的前次值
    prev: [bool; 4],
    estop_alarm: bool,
    stop_req: bool,
    step: i32,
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
        let stopped = self.bit("M_Stop");
        let manual = self.bit("M_Manual");
        let cycle_stop = self.bit("M_CycleStop");
        let level = ["M_Start", "M_Pause", "M_Home", "M_Reset"].map(|id| self.bit(id));
        let [start, pause, home, reset] = std::array::from_fn(|i| level[i] && !self.prev[i]);
        self.prev = level;
        // fx_machine（讀上一次掃描的站與氣缸狀態）
        let fault = self.error_ext || self.error_ret;
        self.estop_alarm = !estop_ok || (self.estop_alarm && !reset);
        let mut cmd_start = false;
        self.state = match self.state {
            _ if self.estop_alarm || fault => 4,
            4 => 0,
            5 => i64::from(manual) * 5,
            _ if stopped => 0,
            0 if manual => 5,
            0 if home => 1,
            0 if start && self.at_ret => {
                cmd_start = true;
                2
            }
            1 if self.at_ret => 0,
            2 if pause => 3,
            2 if self.step == 0 && (self.stop_req || cycle_stop) => 0,
            2 if self.step == 0 => {
                cmd_start = true;
                2
            }
            3 if start => 2,
            same => same,
        };
        self.stop_req = (self.stop_req || cycle_stop) && matches!(self.state, 2 | 3);
        let ena_run = (1..=3).contains(&self.state);
        let ena_man = self.state == 5;
        // fx_station
        if fault || !ena_run {
            self.step = 0;
        } else if self.state == 1 {
            self.step = 30;
        } else if self.step == 30 {
            self.step = 0;
        } else if self.state != 3 {
            if self.step == 0 {
                if cmd_start && self.at_ret {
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
        }
        let running = self.step == 10 || self.step == 20;
        // fx_cylinder
        let lim_ext = self.bit("X_CylExtLs");
        let lim_ret = self.bit("X_CylRetLs");
        let mut req_ext = self.step == 10 || (self.bit("M_CylManExt") && ena_man);
        let mut req_ret = self.step >= 20 || (self.bit("M_CylManRet") && ena_man);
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
        self.put("M_StationRunning", Value::Bool(running));
        self.put("M_StationAtHome", Value::Bool(self.at_ret));
        self.put("M_MachineRunning", Value::Bool(self.state == 2));
        self.put("M_EstopAlarm", Value::Bool(self.estop_alarm));
        self.put("M_CycleStopping", Value::Bool(self.stop_req));
        // 假 PLC 不模擬心跳逾時，一律視為通訊正常。
        self.put("M_CommOk", Value::Bool(true));
        self.put("D_State", Value::Int(self.state));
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
