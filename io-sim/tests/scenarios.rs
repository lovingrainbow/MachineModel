//! 夾具情境對假 PLC。

mod common;

use std::time::Duration;

use common::{FakePlc, catalog, model, read, specs};
use io_sim::{FailureKind, PlcIo, Scenario, Simulator, Value, load_scenarios, run_scenario};

const POLL: Duration = Duration::from_millis(10);

fn fixture() -> Vec<Scenario> {
    let text = read("scenarios/cyl_station.yaml");
    load_scenarios(&[("scenarios/cyl_station.yaml", &text)]).expect("情境")
}

fn sim() -> Simulator {
    Simulator::new(&model(), &catalog(), &specs()).expect("模擬器")
}

fn inline(steps: &str) -> Scenario {
    let text = format!("scenarios:\n  - name: 測試\n    steps:\n{steps}");
    load_scenarios(&[("x.yaml", &text)])
        .expect("情境")
        .remove(0)
}

#[test]
fn fixtures_pass_static_checks_without_diagnostics() {
    let found = io_sim::check(&model(), &catalog(), &specs(), &fixture());
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn all_fixture_scenarios_pass_in_order() {
    let mut sim = sim();
    let mut plc = FakePlc::new();
    let scenarios = fixture();
    let names: Vec<&str> = scenarios.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "啟動後循環停止，只做一次循環",
            "連續循環",
            "立即停止",
            "伸出感測器失效",
            "緊急停止、軟體復歸、原點復歸",
            "暫停與繼續",
            "手動伸出，放開即停"
        ]
    );
    for s in &scenarios {
        if let Err(f) = run_scenario(&mut sim, &mut plc, s, POLL) {
            panic!("{f}");
        }
    }
}

#[test]
fn timeout_reports_step_and_actual_values() {
    // 緊急停止迴路沒寫成正常，啟動不會動作。
    let s = inline(
        "      - set: { plc1.M_Start: true }\n      - until: { plc1.Y_CylExt: true }\n        timeout_ms: 100\n",
    );
    let mut plc = FakePlc::new();
    let f = run_scenario(&mut sim(), &mut plc, &s, POLL).expect_err("應逾時");
    assert_eq!((f.step, f.kind.clone()), (2, FailureKind::Timeout));
    assert_eq!(f.actual, [("plc1.Y_CylExt".to_owned(), Value::Bool(false))]);
    assert!(f.to_string().contains("第 2 步"), "{f}");
    assert_eq!(plc.now(), Duration::from_millis(100));
}

#[test]
fn fault_injection_makes_single_cycle_fail() {
    let s = inline(concat!(
        "      - set: { plc1.X_EstopOk: true, plc1.D_CylExtTime: 500 }\n",
        "      - force: { unit: cyl1, pin: lim_ext, value: false }\n",
        "      - set: { plc1.M_Reset: true }\n",
        "      - delay_ms: 50\n",
        "      - set: { plc1.M_Start: true }\n",
        "      - until: { plc1.D_DoneCount: 1 }\n",
        "        timeout_ms: 2000\n",
    ));
    let f = run_scenario(&mut sim(), &mut FakePlc::new(), &s, POLL).expect_err("應失敗");
    assert_eq!(f.step, 6);
    assert_eq!(f.actual, [("plc1.D_DoneCount".to_owned(), Value::Int(0))]);
}

#[test]
fn expect_failure_is_reported() {
    let s = inline("      - expect: { plc1.M_StationFault: true }\n");
    let f = run_scenario(&mut sim(), &mut FakePlc::new(), &s, POLL).expect_err("應失敗");
    assert_eq!((f.step, f.kind), (1, FailureKind::Expect));
}

#[test]
fn never_condition_is_checked_on_every_poll() {
    let text = "never:\n  - { plc1.Y_CylExt: true }\nscenarios:\n  - name: 手動\n    steps:\n      - set: { plc1.X_EstopOk: true, plc1.M_Reset: true, plc1.M_Manual: true, plc1.D_CylExtTime: 1000, plc1.M_CylManExt: true }\n      - delay_ms: 100\n";
    let s = load_scenarios(&[("x.yaml", text)]).expect("情境").remove(0);
    let f = run_scenario(&mut sim(), &mut FakePlc::new(), &s, POLL).expect_err("應失敗");
    assert_eq!((f.step, f.kind), (2, FailureKind::Never));
    assert_eq!(f.actual, [("plc1.Y_CylExt".to_owned(), Value::Bool(true))]);
}

#[test]
fn broken_plc_is_caught_by_the_estop_scenario() {
    let mut plc = FakePlc::new();
    plc.ignore_estop = true;
    let f = run_scenario(&mut sim(), &mut plc, &fixture()[4], POLL).expect_err("應失敗");
    assert_eq!(f.scenario, "緊急停止、軟體復歸、原點復歸");
    assert_eq!(f.kind, FailureKind::Timeout);
}

#[test]
fn each_scenario_resets_the_simulator_and_clears_forces() {
    let force = inline("      - force: { unit: cyl1, pin: lim_ret, value: false }\n");
    let plain = inline("      - expect: { plc1.X_CylRetLs: true, plc1.X_CylExtLs: false }\n");
    let mut sim = sim();
    let mut plc = FakePlc::new();
    run_scenario(&mut sim, &mut plc, &force, POLL).expect("force");
    assert_eq!(plc.read("plc1.X_CylRetLs"), Ok(Value::Bool(false)));
    run_scenario(&mut sim, &mut plc, &plain, POLL).expect("重置");
}

#[test]
fn forced_value_wins_over_set_and_unforce_restores_it() {
    let s = inline(concat!(
        "      - force: { unit: machine, pin: estop_ok, value: false }\n",
        "      - set: { plc1.X_EstopOk: true }\n",
        "      - delay_ms: 20\n",
        "      - expect: { plc1.X_EstopOk: false }\n",
        "      - unforce: { unit: machine, pin: estop_ok }\n",
        "      - expect: { plc1.X_EstopOk: true }\n",
    ));
    if let Err(f) = run_scenario(&mut sim(), &mut FakePlc::new(), &s, POLL) {
        panic!("{f}");
    }
}

#[test]
fn transition_timer_restarts_when_condition_drops() {
    // 伸出 700 ms、放開、再伸出 700 ms（動作時間 1000 ms）：不累計，未到位。
    let s = inline(concat!(
        "      - set: { plc1.X_EstopOk: true, plc1.M_Reset: true, plc1.M_Manual: true, plc1.D_CylExtTime: 5000, plc1.M_CylManExt: true }\n",
        "      - delay_ms: 700\n",
        "      - set: { plc1.M_CylManExt: false }\n",
        "      - delay_ms: 50\n",
        "      - set: { plc1.M_CylManExt: true }\n",
        "      - delay_ms: 700\n",
        "      - expect: { plc1.X_CylExtLs: false, plc1.X_CylRetLs: false }\n",
        "      - delay_ms: 400\n",
        "      - expect: { plc1.X_CylExtLs: true }\n",
    ));
    if let Err(f) = run_scenario(&mut sim(), &mut FakePlc::new(), &s, POLL) {
        panic!("{f}");
    }
}

#[test]
fn io_errors_become_failures() {
    let s = inline("      - expect: { plc1.M_Start: false }\n");
    let mut plc = FakePlc::new();
    plc.tags.remove("plc1.M_Start");
    let f = run_scenario(&mut sim(), &mut plc, &s, POLL).expect_err("應失敗");
    assert!(matches!(f.kind, FailureKind::Io(_)), "{f}");
}
