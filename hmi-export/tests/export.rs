//! 夾具機台的 HMI 設定。

use std::collections::BTreeSet;

use hmi_export::{Output, Signoff, export};
use machine_model::catalog::UnitCatalog;
use machine_model::resolve::ResolvedModel;
use serde_yaml_ng::Value;

const DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../st-export/tests/fixtures/cyl_station"
);

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{path}")).expect("讀取夾具")
}

fn load() -> (ResolvedModel, UnitCatalog) {
    let names = ["fx_cylinder", "fx_machine", "fx_station"];
    let texts = names.map(|n| read(&format!("types/{n}.yaml")));
    let refs: Vec<(&str, &str)> = names
        .iter()
        .zip(&texts)
        .map(|(n, t)| (*n, t.as_str()))
        .collect();
    let catalog = UnitCatalog::standard().with_local(&refs).expect("類型").0;
    let model = machine_model::load_checked(&read("machine.yaml"), &catalog)
        .expect("機台")
        .resolved;
    (model, catalog)
}

fn signoff(text: &str) -> Signoff {
    Signoff::parse("signoff.yaml", text).expect("簽核檔")
}

fn run(signoff: &Signoff, draft: bool) -> Output {
    let (model, catalog) = load();
    export(&model, &catalog, signoff, draft).expect("匯出")
}

fn file<'a>(out: &'a Output, name: &str) -> Option<&'a str> {
    let found = out.files.iter().find(|(n, _)| n == name)?;
    Some(&found.1)
}

/// 所有畫面引用的點位。
fn referenced(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Mapping(m) => {
            for (k, v) in m {
                match (k.as_str(), v.as_str()) {
                    (Some("tag" | "write_tag"), Some(tag)) => {
                        out.insert(tag.to_owned());
                    }
                    _ => referenced(v, out),
                }
            }
        }
        Value::Sequence(s) => s.iter().for_each(|v| referenced(v, out)),
        _ => {}
    }
}

#[test]
fn draft_covers_every_bound_tag_and_invents_none() {
    let out = run(&signoff(&read("hmi/signoff.yaml")), true);
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    let mut tags = BTreeSet::new();
    for (_, text) in out.files.iter().filter(|(n, _)| n.contains("/views/")) {
        referenced(&serde_yaml_ng::from_str(text).expect("YAML"), &mut tags);
    }
    let mut expected: BTreeSet<String> = load().0.tags.into_iter().map(|t| t.id).collect();
    // 心跳不是給人按的。
    expected.remove("plc1.M_Heartbeat");
    assert_eq!(tags, expected);
}

#[test]
fn unconfirmed_and_unlisted_buttons_are_not_generated() {
    let text = "buttons:\n\
        - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true }\n\
        - { pin: machine.man_stop, permission: P01, confirm: false, confirmed: false }\n";
    let out = run(&signoff(text), false);
    let overview = file(&out, "config/views/overview.yaml").expect("總覽");
    assert!(overview.contains("write_tag: plc1.M_Start"));
    assert_eq!(overview.matches("write_tag").count(), 1, "{overview}");
    assert!(file(&out, "config/views/manual.yaml").is_none());
    let review = file(&out, "review.md").expect("審閱");
    assert!(review.contains("- [x] `machine.man_start`"), "{review}");
    assert!(review.contains("- [ ] `machine.man_stop`"), "{review}");
    assert!(review.contains("- `cyl1.man_ext`"), "{review}");
}

#[test]
fn buttons_carry_the_action_from_the_type_file() {
    let out = run(&signoff(&read("hmi/signoff.yaml")), true);
    let overview = file(&out, "config/views/overview.yaml").expect("總覽");
    assert_eq!(overview.matches("write_tag: plc1.M_Manual").count(), 2);
    assert!(overview.contains("action: reset"));
    let manual = file(&out, "config/views/manual.yaml").expect("手動");
    assert_eq!(manual.matches("action: jog").count(), 2);
}

#[test]
fn bad_signoff_rows_are_errors() {
    let row = |pin: &str, permission: &str| {
        format!("- {{ pin: {pin}, permission: {permission}, confirm: false, confirmed: true }}\n")
    };
    let text = format!(
        "buttons:\n{}{}{}",
        row("machine.at_running", "P01"),
        row("machine.man_start", "admin"),
        row("machine.man_start", "P01")
    );
    let (model, catalog) = load();
    let errors = export(&model, &catalog, &signoff(&text), false).expect_err("應失敗");
    let codes: Vec<&str> = errors.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["HMI1", "HMI2", "HMI1"]);
}

#[test]
fn output_is_deterministic() {
    let s = signoff(&read("hmi/signoff.yaml"));
    assert_eq!(run(&s, true).files, run(&s, true).files);
}

fn has_key(value: &Value, key: &str) -> bool {
    match value {
        Value::Mapping(m) => m
            .iter()
            .any(|(k, v)| k.as_str() == Some(key) || has_key(v, key)),
        Value::Sequence(s) => s.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

#[test]
fn only_alarm_status_items_have_is_alarm_true() {
    let out = run(&signoff(&read("hmi/signoff.yaml")), true);
    let mut alarm_items = 0usize;
    let mut other_lamp_items = 0usize;

    for (name, text) in out.files.iter().filter(|(n, _)| n.contains("/views/")) {
        let view: Value = serde_yaml_ng::from_str(text).expect("YAML");
        let cards = view["cards"].as_sequence().expect("cards");
        if name == "config/views/alarms.yaml" {
            for card in cards {
                assert_eq!(card["type"].as_str(), Some("status_group"), "{name}");
                for item in card["items"].as_sequence().expect("items") {
                    assert_eq!(
                        item.get("is_alarm"),
                        Some(&Value::Bool(true)),
                        "警報頁項目缺少 is_alarm: true：{item:?}"
                    );
                    alarm_items += 1;
                }
            }
        } else {
            assert!(!has_key(&view, "is_alarm"), "{name} 不應出現 is_alarm");
            for card in cards {
                if card["type"].as_str() == Some("status_group") {
                    other_lamp_items += card["items"].as_sequence().expect("items").len();
                }
            }
        }
    }

    assert!(alarm_items > 0, "警報頁應至少有一個布林警報項目");
    assert!(other_lamp_items > 0, "其他頁應至少有一個非警報指示燈項目");
}

#[test]
fn standard_machine_ctrl_and_cylinder_double_export_without_hmi5() {
    let yaml = "\
schema_version: 2
machine:
  id: std_demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: machine_ctrl
    type_version: 3
    bind:
      stn: st1
      man_start: plc1.M_Start
      man_stop: plc1.M_Stop
      man_reset: plc1.M_Reset
      at_state: plc1.D_State
      at_running: plc1.M_Running
      error_estop: plc1.M_Estop
  - { id: st1, type: station_load, type_version: 1, bind: { cyl: cyl1 } }
  - id: cyl1
    type: cylinder_double
    type_version: 2
    bind:
      lim_ext: plc1.X_Ext
      lim_ret: plc1.X_Ret
      valve_ext: plc1.Y_Ext
      valve_ret: plc1.Y_Ret
      man_ext: plc1.M_Ext
      man_ret: plc1.M_Ret
      error_ext: plc1.M_ErrExt
      error_ret: plc1.M_ErrRet
tags:
  - { id: plc1.M_Start, address: M0, type: bool }
  - { id: plc1.M_Stop, address: M1, type: bool }
  - { id: plc1.M_Reset, address: M2, type: bool }
  - { id: plc1.D_State, address: D0, type: int16 }
  - { id: plc1.M_Running, address: M3, type: bool }
  - { id: plc1.M_Estop, address: M4, type: bool, safety_monitor: true }
  - { id: plc1.X_Ext, address: X0, type: bool }
  - { id: plc1.X_Ret, address: X1, type: bool }
  - { id: plc1.Y_Ext, address: Y0, type: bool }
  - { id: plc1.Y_Ret, address: Y1, type: bool }
  - { id: plc1.M_Ext, address: M10, type: bool }
  - { id: plc1.M_Ret, address: M11, type: bool }
  - { id: plc1.M_ErrExt, address: M20, type: bool }
  - { id: plc1.M_ErrRet, address: M21, type: bool }
";
    let catalog = UnitCatalog::standard();
    let model = machine_model::load_checked(yaml, &catalog)
        .expect("標準機台模型應通過檢查")
        .resolved;
    let signoff_yaml = "\
buttons:
  - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true }
  - { pin: machine.man_stop, permission: P01, confirm: false, confirmed: true }
  - { pin: machine.man_reset, permission: P01, confirm: false, confirmed: true }
  - { pin: cyl1.man_ext, permission: P01, confirm: false, confirmed: true }
  - { pin: cyl1.man_ret, permission: P01, confirm: false, confirmed: true }
";
    let out = export(&model, &catalog, &signoff(signoff_yaml), false).expect("匯出");
    assert!(
        !out.warnings.iter().any(|w| w.code == "HMI5"),
        "不應出現 HMI5：{:?}",
        out.warnings
    );
    let overview = file(&out, "config/views/overview.yaml").expect("總覽");
    assert_eq!(overview.matches("action: pulse").count(), 3, "{overview}");
    let manual = file(&out, "config/views/manual.yaml").expect("手動");
    assert_eq!(manual.matches("action: jog").count(), 2, "{manual}");
}
