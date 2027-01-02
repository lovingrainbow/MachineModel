//! 四種單動氣缸夾具情境對假 PLC。

use std::collections::BTreeMap;
use std::time::Duration;

use io_sim::{
    PlcIo, Scenario, SimSpec, Simulator, Value, load_scenarios, load_sim_specs, run_scenario,
};
use machine_model::catalog::UnitCatalog;
use machine_model::resolve::ResolvedModel;

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../st-export/tests/fixtures/cyl_single"
);
const POLL: Duration = Duration::from_millis(10);
const SCAN: Duration = Duration::from_millis(10);

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{path}")).expect("讀取單動氣缸夾具")
}

fn catalog() -> UnitCatalog {
    let ids = [
        "cylinder_single_2lim",
        "cylinder_single_lim_on",
        "cylinder_single_lim_off",
        "cylinder_single_0lim",
        "fx_single_machine",
        "fx_single_station",
    ];
    let yamls: Vec<String> = ids
        .iter()
        .map(|n| read(&format!("types/{n}.yaml")))
        .collect();
    let sts: Vec<String> = ids.iter().map(|n| read(&format!("types/{n}.st"))).collect();
    let yaml_refs: Vec<(&str, &str)> = ids
        .iter()
        .zip(&yamls)
        .map(|(n, t)| (*n, t.as_str()))
        .collect();
    let st_refs: Vec<(&str, &str)> = ids
        .iter()
        .zip(&sts)
        .map(|(n, t)| (*n, t.as_str()))
        .collect();
    UnitCatalog::standard()
        .with_local(&yaml_refs)
        .expect("類型")
        .0
        .with_st(&st_refs)
        .expect("旁檔")
        .0
}

fn model() -> ResolvedModel {
    machine_model::load_checked(&read("machine.yaml"), &catalog())
        .expect("機台")
        .resolved
}

fn specs() -> Vec<SimSpec> {
    let names = [
        "sim/cylinder_single_2lim.yaml",
        "sim/cylinder_single_lim_on.yaml",
        "sim/cylinder_single_lim_off.yaml",
        "sim/cylinder_single_0lim.yaml",
    ];
    let texts: Vec<String> = names.iter().map(|n| read(n)).collect();
    let refs: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(n, t)| (*n, t.as_str()))
        .collect();
    load_sim_specs(&refs).expect("模擬行為")
}

fn scenarios() -> Vec<Scenario> {
    let text = read("scenarios/cyl_single.yaml");
    load_scenarios(&[("scenarios/cyl_single.yaml", &text)]).expect("情境")
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Moving {
    #[default]
    Idle,
    ToOn,
    ToOff,
}

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)]
struct SingleCylState {
    valve: bool,
    moving: Moving,
    on_since: Option<Duration>,
    off_since: Option<Duration>,
    error_on: bool,
    error_off: bool,
    at_on: bool,
    at_off: bool,
}

#[allow(clippy::struct_excessive_bools)]
struct StepCtx {
    cmd_on: bool,
    cmd_off: bool,
    reset: bool,
    ena_run: bool,
    ena_man: bool,
}

struct CylSpec {
    lim_on: Option<&'static str>,
    lim_off: Option<&'static str>,
    man_on: &'static str,
    man_off: &'static str,
    par_on: &'static str,
    par_off: &'static str,
    has_err_on: bool,
    has_err_off: bool,
}

#[derive(Default)]
struct FakeSinglePlc {
    tags: BTreeMap<String, Value>,
    now: Duration,
    state: i64,
    prev: [bool; 4],
    estop_alarm: bool,
    stop_req: bool,
    step: i32,
    c2: SingleCylState,
    con: SingleCylState,
    coff: SingleCylState,
    c0: SingleCylState,
}

impl FakeSinglePlc {
    fn new() -> Self {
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

    fn expired(now: Duration, since: Option<Duration>, ms: i64) -> bool {
        since.is_some_and(|s| {
            now.saturating_sub(s) >= Duration::from_millis(u64::try_from(ms).unwrap_or(0))
        })
    }

    fn step_cyl(&self, st: &mut SingleCylState, spec: &CylSpec, ctx: &StepCtx) {
        let lim_on = spec.lim_on.map(|id| self.bit(id));
        let lim_off = spec.lim_off.map(|id| self.bit(id));
        let ena = ctx.ena_run || ctx.ena_man;
        let mut req_on = (ctx.cmd_on || (self.bit(spec.man_on) && ctx.ena_man)) && ena;
        let mut req_off = (ctx.cmd_off || (self.bit(spec.man_off) && ctx.ena_man)) && ena;
        if req_on && req_off {
            req_on = false;
            req_off = false;
        }
        if !st.error_on && !st.error_off {
            if req_on {
                st.valve = true;
                st.moving = if lim_on == Some(true) {
                    Moving::Idle
                } else {
                    Moving::ToOn
                };
            } else if req_off {
                st.valve = false;
                st.moving = if lim_off == Some(true) {
                    Moving::Idle
                } else {
                    Moving::ToOff
                };
            }
        }
        if (st.moving == Moving::ToOn && lim_on == Some(true))
            || (st.moving == Moving::ToOff && lim_off == Some(true))
        {
            st.moving = Moving::Idle;
        }

        let now = self.now;
        if spec.has_err_on {
            st.on_since =
                (st.moving == Moving::ToOn && !st.error_on).then(|| st.on_since.unwrap_or(now));
            if Self::expired(now, st.on_since, self.int(spec.par_on)) {
                st.error_on = true;
                st.moving = Moving::Idle;
            }
        } else {
            let timing_on = st.valve && lim_off != Some(true);
            st.on_since = timing_on.then(|| st.on_since.unwrap_or(now));
        }

        if spec.has_err_off {
            st.off_since =
                (st.moving == Moving::ToOff && !st.error_off).then(|| st.off_since.unwrap_or(now));
            if Self::expired(now, st.off_since, self.int(spec.par_off)) {
                st.error_off = true;
                st.moving = Moving::Idle;
            }
        } else {
            let timing_off = !st.valve && lim_on != Some(true);
            st.off_since = timing_off.then(|| st.off_since.unwrap_or(now));
        }

        if ctx.reset {
            st.error_on = false;
            st.error_off = false;
            st.moving = Moving::Idle;
        }

        st.at_on = match (lim_on, lim_off) {
            (Some(on), Some(off)) => on && !off,
            (Some(on), None) => on,
            (None, Some(off)) => Self::expired(now, st.on_since, self.int(spec.par_on)) && !off,
            (None, None) => Self::expired(now, st.on_since, self.int(spec.par_on)),
        };
        st.at_off = match (lim_on, lim_off) {
            (Some(on), Some(off)) => off && !on,
            (None, Some(off)) => off,
            (Some(on), None) => Self::expired(now, st.off_since, self.int(spec.par_off)) && !on,
            (None, None) => Self::expired(now, st.off_since, self.int(spec.par_off)),
        };
    }

    fn scan(&mut self) {
        let estop_ok = self.bit("X_EstopOk");
        let stopped = self.bit("M_Stop");
        let manual = self.bit("M_Manual");
        let cycle_stop = self.bit("M_CycleStop");
        let level = ["M_Start", "M_Pause", "M_Home", "M_Reset"].map(|id| self.bit(id));
        let [start, pause, home, reset] = std::array::from_fn(|i| level[i] && !self.prev[i]);
        self.prev = level;

        let fault =
            self.c2.error_on || self.c2.error_off || self.con.error_on || self.coff.error_off;
        let all_on = self.c2.at_on && self.con.at_on && self.coff.at_on && self.c0.at_on;
        let all_off = self.c2.at_off && self.con.at_off && self.coff.at_off && self.c0.at_off;
        self.estop_alarm = !estop_ok || (self.estop_alarm && !reset);
        let mut cmd_start = false;
        self.state = match self.state {
            _ if self.estop_alarm || fault => 4,
            4 => 0,
            5 => i64::from(manual) * 5,
            _ if stopped => 0,
            0 if manual => 5,
            0 if home => 1,
            0 if start && all_off => {
                cmd_start = true;
                2
            }
            1 if all_off => 0,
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

        if fault || !ena_run {
            self.step = 0;
        } else if self.state == 1 {
            self.step = 30;
        } else if self.step == 30 {
            self.step = 0;
        } else if self.state != 3 {
            if self.step == 0 {
                if cmd_start && all_off {
                    self.step = 10;
                }
            } else if self.step == 10 {
                if all_on {
                    self.step = 20;
                }
            } else if all_off {
                let n = self.int("D_DoneCount") + 1;
                self.put("D_DoneCount", Value::Int(n));
                self.step = 0;
            }
        }
        let running = self.step == 10 || self.step == 20;
        let ctx = StepCtx {
            cmd_on: self.step == 10,
            cmd_off: self.step >= 20,
            reset,
            ena_run,
            ena_man,
        };

        let mut c2 = std::mem::take(&mut self.c2);
        let mut con = std::mem::take(&mut self.con);
        let mut coff = std::mem::take(&mut self.coff);
        let mut c0 = std::mem::take(&mut self.c0);
        self.step_cyl(
            &mut c2,
            &CylSpec {
                lim_on: Some("X_Cyl2OnLs"),
                lim_off: Some("X_Cyl2OffLs"),
                man_on: "M_Cyl2ManOn",
                man_off: "M_Cyl2ManOff",
                par_on: "D_Cyl2OnTime",
                par_off: "D_Cyl2OffTime",
                has_err_on: true,
                has_err_off: true,
            },
            &ctx,
        );
        self.step_cyl(
            &mut con,
            &CylSpec {
                lim_on: Some("X_CylOnLs"),
                lim_off: None,
                man_on: "M_CylOnManOn",
                man_off: "M_CylOnManOff",
                par_on: "D_CylOnOnTime",
                par_off: "D_CylOnOffTime",
                has_err_on: true,
                has_err_off: false,
            },
            &ctx,
        );
        self.step_cyl(
            &mut coff,
            &CylSpec {
                lim_on: None,
                lim_off: Some("X_CylOffLs"),
                man_on: "M_CylOffManOn",
                man_off: "M_CylOffManOff",
                par_on: "D_CylOffOnTime",
                par_off: "D_CylOffOffTime",
                has_err_on: false,
                has_err_off: true,
            },
            &ctx,
        );
        self.step_cyl(
            &mut c0,
            &CylSpec {
                lim_on: None,
                lim_off: None,
                man_on: "M_Cyl0ManOn",
                man_off: "M_Cyl0ManOff",
                par_on: "D_Cyl0OnTime",
                par_off: "D_Cyl0OffTime",
                has_err_on: false,
                has_err_off: false,
            },
            &ctx,
        );
        self.c2 = c2;
        self.con = con;
        self.coff = coff;
        self.c0 = c0;

        self.put("Y_Cyl2Valve", Value::Bool(self.c2.valve));
        self.put("Y_CylOnValve", Value::Bool(self.con.valve));
        self.put("Y_CylOffValve", Value::Bool(self.coff.valve));
        self.put("Y_Cyl0Valve", Value::Bool(self.c0.valve));
        self.put("M_Cyl2AtOn", Value::Bool(self.c2.at_on));
        self.put("M_Cyl2AtOff", Value::Bool(self.c2.at_off));
        self.put("M_Cyl2ErrOn", Value::Bool(self.c2.error_on));
        self.put("M_Cyl2ErrOff", Value::Bool(self.c2.error_off));
        self.put("M_CylOnAtOn", Value::Bool(self.con.at_on));
        self.put("M_CylOnAtOff", Value::Bool(self.con.at_off));
        self.put("M_CylOnErrOn", Value::Bool(self.con.error_on));
        self.put("M_CylOffAtOn", Value::Bool(self.coff.at_on));
        self.put("M_CylOffAtOff", Value::Bool(self.coff.at_off));
        self.put("M_CylOffErrOff", Value::Bool(self.coff.error_off));
        self.put("M_Cyl0AtOn", Value::Bool(self.c0.at_on));
        self.put("M_Cyl0AtOff", Value::Bool(self.c0.at_off));
        self.put(
            "M_StationFault",
            Value::Bool(
                self.c2.error_on || self.c2.error_off || self.con.error_on || self.coff.error_off,
            ),
        );
        self.put("M_StationRunning", Value::Bool(running));
        self.put(
            "M_StationAtHome",
            Value::Bool(self.c2.at_off && self.con.at_off && self.coff.at_off && self.c0.at_off),
        );
        self.put("M_MachineRunning", Value::Bool(self.state == 2));
        self.put("M_EstopAlarm", Value::Bool(self.estop_alarm));
        self.put("M_CycleStopping", Value::Bool(self.stop_req));
        self.put("M_CommOk", Value::Bool(true));
        self.put("D_State", Value::Int(self.state));
    }
}

impl PlcIo for FakeSinglePlc {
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

#[test]
fn cyl_single_fixtures_pass_static_checks_without_diagnostics() {
    let found = io_sim::check(&model(), &catalog(), &specs(), &scenarios());
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn cyl_single_scenarios_pass_in_order() {
    let mut sim = Simulator::new(&model(), &catalog(), &specs()).expect("模擬器");
    let mut plc = FakeSinglePlc::new();
    for s in &scenarios() {
        if let Err(f) = run_scenario(&mut sim, &mut plc, s, POLL) {
            panic!("{f}");
        }
    }
}
