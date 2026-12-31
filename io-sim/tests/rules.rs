//! SIM1～SIM6 與讀檔。

mod common;

use common::{catalog, model, specs};
use io_sim::{check, load_scenarios, load_sim_specs};
use machine_model::diag::Diagnostic;

fn codes(d: &[Diagnostic]) -> Vec<String> {
    d.iter().map(ToString::to_string).collect()
}

fn assert_code(found: &[Diagnostic], code: &str) {
    let text = codes(found).join("\n");
    assert!(text.contains(code), "預期 {code}，得到：{text}");
}

fn spec_codes(yaml: &str) -> Vec<Diagnostic> {
    match load_sim_specs(&[("sim/fx_cylinder.yaml", yaml)]) {
        Ok(s) => check(&model(), &catalog(), &s, &[]),
        Err(d) => d,
    }
}

fn scenario_codes(steps: &str) -> Vec<Diagnostic> {
    let text = format!("scenarios:\n  - name: a\n    steps:\n{steps}");
    match load_scenarios(&[("x.yaml", &text)]) {
        Ok(s) => check(&model(), &catalog(), &specs(), &s),
        Err(d) => d,
    }
}

const HEAD: &str = "type: fx_cylinder\ntype_version: 1\n";

#[test]
fn sim1_unknown_type_version_mismatch_and_file_name() {
    assert_code(
        &spec_codes("type: fx_cylinder\ntype_version: 2\ntransitions: []\n"),
        "SIM1",
    );
    let s = load_sim_specs(&[("sim/nope.yaml", "type: nope\ntype_version: 1\n")]).expect("讀取");
    assert_code(&check(&model(), &catalog(), &s, &[]), "SIM1");
    assert_code(&spec_codes("type: other\ntype_version: 1\n"), "SIM1");
    let text = format!("{HEAD}transitions: []\n");
    let twice = load_sim_specs(&[("fx_cylinder.yaml", &text), ("fx_cylinder.yaml", &text)]);
    assert_code(&twice.expect_err("重複"), "SIM1");
}

#[test]
fn sim2_pin_direction_and_value_type() {
    for body in [
        "initial: { valve_ext: true }\n",
        "initial: { lim_ret: 3 }\n",
        "transitions:\n  - { when: { lim_ext: true }, after_ms: 1, set: { lim_ext: true } }\n",
        "transitions:\n  - { when: { valve_ext: true }, after_ms: 1, set: { nope: true } }\n",
        "transitions:\n  - { when: { valve_ext: true }, immediately: { valve_ret: true }, after_ms: 1, set: { lim_ext: true } }\n",
    ] {
        assert_code(&spec_codes(&format!("{HEAD}{body}")), "SIM2");
    }
}

#[test]
fn sim3_negative_delay_and_empty_maps() {
    for t in [
        "{ when: { valve_ext: true }, after_ms: -1, set: { lim_ext: true } }",
        "{ when: {}, after_ms: 1, set: { lim_ext: true } }",
        "{ when: { valve_ext: true }, after_ms: 1, set: {} }",
        "{ when: { valve_ext: true }, after_ms: 1 }",
    ] {
        assert_code(
            &spec_codes(&format!("{HEAD}transitions:\n  - {t}\n")),
            "SIM3",
        );
    }
}

#[test]
fn sim4_missing_references() {
    for steps in [
        "      - set: { plc1.Nope: true }\n",
        "      - set: { plc1.M_Start: 5 }\n",
        "      - until: { plc1.Nope: true }\n        timeout_ms: 1\n",
        "      - expect: { plc1.Nope: true }\n",
        "      - force: { unit: nope, pin: lim_ext, value: true }\n",
        "      - force: { unit: cyl1, pin: nope, value: true }\n",
        "      - force: { unit: cyl1, pin: valve_ext, value: true }\n",
        "      - force: { unit: cyl1, pin: lim_ext, value: 7 }\n",
        "      - unforce: { unit: st1, pin: man_start }\n",
    ] {
        assert_code(&scenario_codes(steps), "SIM4");
    }
    let s = load_scenarios(&[(
        "x.yaml",
        "never:\n  - { plc1.Nope: true }\nscenarios:\n  - { name: a, steps: [ { delay_ms: 1 } ] }\n",
    )])
    .expect("讀取");
    assert_code(&check(&model(), &catalog(), &specs(), &s), "SIM4");
}

#[test]
fn sim5_set_must_not_write_driven_or_output_tags() {
    assert_code(
        &scenario_codes("      - set: { plc1.Y_CylExt: true }\n"),
        "SIM5",
    );
    assert_code(
        &scenario_codes("      - set: { plc1.X_CylExtLs: true }\n"),
        "SIM5",
    );
}

#[test]
fn sim6_warns_about_unit_type_without_behaviour() {
    let found = check(&model(), &catalog(), &[], &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_code(&found, "SIM6");
    assert!(!found[0].is_error());
}

#[test]
fn unknown_fields_and_malformed_steps_are_rejected() {
    assert!(
        load_sim_specs(&[(
            "fx_cylinder.yaml",
            "type: fx_cylinder\ntype_version: 1\nx: 1\n"
        )])
        .is_err()
    );
    let wrong = format!(
        "{HEAD}transitions:\n  - {{ when: {{ valve_ext: true }}, after_ms: 1, set: {{ lim_ext: true }}, x: 1 }}\n"
    );
    assert!(load_sim_specs(&[("fx_cylinder.yaml", &wrong)]).is_err());
    for steps in [
        "      - { wait: 1 }\n",
        "      - {}\n",
        "      - { delay_ms: 1, set: { a: true } }\n",
        "      - { until: { a: true } }\n",
        "      - { delay_ms: 1, timeout_ms: 1 }\n",
        "      - { expect: {} }\n",
        "      - { force: { unit: a, pin: b } }\n",
        "      - { unforce: { unit: a, pin: b, value: 1 } }\n",
    ] {
        let text = format!("scenarios:\n  - name: a\n    steps:\n{steps}");
        assert!(load_scenarios(&[("x.yaml", &text)]).is_err(), "{steps}");
    }
    let dup = "scenarios:\n  - { name: a, steps: [] }\n";
    assert!(load_scenarios(&[("x.yaml", dup), ("y.yaml", dup)]).is_err());
}
