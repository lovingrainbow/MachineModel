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
                    (Some("tag" | "write_tag" | "source_tag"), Some(tag)) => {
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
                    assert!(
                        matches!(
                            item.get("alarm_priority").and_then(Value::as_str),
                            Some("high" | "medium")
                        ),
                        "警報頁項目缺少合法 alarm_priority：{item:?}"
                    );
                    alarm_items += 1;
                }
            }
        } else {
            assert!(!has_key(&view, "is_alarm"), "{name} 不應出現 is_alarm");
            assert!(
                !has_key(&view, "alarm_priority"),
                "{name} 不應出現 alarm_priority"
            );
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

fn selector_and_param_model() -> (ResolvedModel, UnitCatalog) {
    let type_yaml = "\
id: ext_machine
version: 1
title: 擴充簽核測試機台
field: {}
ctrl:
  man_start:     { type: bool, label: 啟動, action: pulse }
  man_heartbeat: { type: bool, label: 心跳, action: heartbeat }
  man_mode:
    type: int16
    label: 運轉模式
    values:
      0: 停止
      2: 自動
      5: 手動
  man_mode_alt:
    type: int16
    label: 備用模式
    values:
      0: 一般
      1: 試車
  man_step:
    type: int16
    label: 單項模式
    values:
      0: 停止
  man_raw:       { type: int16, label: 無選項整數操作 }
  par_speed:     { type: int16, label: 速度, unit: '%', min: 0, max: 100, default: 50 }
  par_ratio:     { type: float32, label: 倍率, min: 0.1, max: 2.0, default: 1.0 }
  par_arr:       { type: 'int16[4]', label: 陣列參數, min: 0, max: 10, default: 1 }
  at_running:    { type: bool, label: 運轉中 }
  error_estop:   { message: 緊急停止 }
parts: {}
";
    let machine_yaml = "\
schema_version: 2
machine:
  id: ext_demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: ext_machine
    type_version: 1
    bind:
      man_start: plc1.M_Start
      man_heartbeat: plc1.M_Heartbeat
      man_mode: plc1.D_Mode
      man_mode_alt: plc1.D_ModeAlt
      man_step: plc1.D_Step
      man_raw: plc1.D_Raw
      par_speed: plc1.D_Speed
      par_ratio: plc1.D_Ratio
      par_arr: plc1.D_Arr
      at_running: plc1.M_Running
      error_estop: plc1.M_Estop
tags:
  - { id: plc1.M_Start, address: M0, type: bool }
  - { id: plc1.M_Heartbeat, address: M1, type: bool }
  - { id: plc1.D_Mode, address: D0, type: int16 }
  - { id: plc1.D_ModeAlt, address: D1, type: int16 }
  - { id: plc1.D_Step, address: D2, type: int16 }
  - { id: plc1.D_Raw, address: D3, type: int16 }
  - { id: plc1.D_Speed, address: D10, type: int16 }
  - { id: plc1.D_Ratio, address: D12, type: float32 }
  - { id: plc1.D_Arr, address: D20, type: 'int16[4]' }
  - { id: plc1.M_Running, address: M2, type: bool }
  - { id: plc1.M_Estop, address: M3, type: bool, safety_monitor: true }
";
    let catalog = UnitCatalog::standard()
        .with_local(&[("ext_machine", type_yaml)])
        .expect("類型")
        .0;
    let model = machine_model::load_checked(machine_yaml, &catalog)
        .expect("機台")
        .resolved;
    (model, catalog)
}

#[test]
fn old_signoff_without_selectors_and_parameters_loads_and_keeps_par_readonly() {
    for signoff_text in [
        read("hmi/signoff.yaml"),
        String::new(),
        "{}".to_owned(),
        "buttons:\n  - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true }\nselectors:\nparameters:\n".to_owned(),
    ] {
        let s = signoff(&signoff_text);
        let out = run(&s, false);
        let params = file(&out, "config/views/parameters.yaml").expect("參數頁");
        assert!(params.contains("type: metric_group"), "{params}");
        assert!(!params.contains("numeric_input"), "{params}");
        assert!(!params.contains("write_tag"), "{params}");
        assert!(params.contains("plc1.D_CylExtTime"), "{params}");
        assert!(params.contains("plc1.D_CylRetTime"), "{params}");

        let review = file(&out, "review.md").expect("審閱");
        assert!(review.contains("cyl1.par_ext_time"), "{review}");
        assert!(review.contains("cyl1.par_ret_time"), "{review}");
    }
}

#[test]
fn signoff_validates_selectors_and_parameters_with_hmi1_and_hmi2() {
    let (model, catalog) = selector_and_param_model();
    let bad_yaml = "\
buttons:
  - { pin: machine.man_heartbeat, permission: P01, confirm: false, confirmed: false }
  - { pin: machine.man_mode, permission: P01, confirm: false, confirmed: false }
  - { pin: machine.par_speed, permission: P01, confirm: false, confirmed: false }
selectors:
  - { pin: machine.man_start, permission: P02, confirm: true, confirmed: false }
  - { pin: machine.man_step, permission: P02, confirm: false, confirmed: false }
  - { pin: machine.man_raw, permission: P02, confirm: false, confirmed: false }
  - { pin: machine.man_mode, permission: P1, confirm: false, confirmed: false }
  - { pin: machine.man_mode, permission: P02, confirm: false, confirmed: false }
parameters:
  - { pin: machine.man_start, permission: P03, confirm: true, confirmed: false }
  - { pin: machine.par_arr, permission: P03, confirm: false, confirmed: false }
  - { pin: machine.par_speed, permission: admin, confirm: false, confirmed: false }
  - { pin: machine.par_speed, permission: P03, confirm: false, confirmed: false }
";
    let errors = export(&model, &catalog, &signoff(bad_yaml), false).expect_err("應失敗");
    let pairs: Vec<(&str, &str)> = errors
        .iter()
        .map(|d| (d.code, d.location.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        pairs,
        [
            ("HMI1", "machine.man_heartbeat"),
            ("HMI1", "machine.man_mode"),
            ("HMI1", "machine.par_speed"),
            ("HMI1", "machine.man_start"),
            ("HMI1", "machine.man_step"),
            ("HMI1", "machine.man_raw"),
            ("HMI1", "machine.man_mode"),
            ("HMI2", "machine.man_mode"),
            ("HMI1", "machine.man_mode"),
            ("HMI1", "machine.man_start"),
            ("HMI1", "machine.man_start"),
            ("HMI1", "machine.par_arr"),
            ("HMI1", "machine.par_speed"),
            ("HMI2", "machine.par_speed"),
            ("HMI1", "machine.par_speed"),
        ]
    );
}

#[test]
fn unconfirmed_and_unlisted_parameters_and_integer_man_are_readonly_and_reviewed() {
    let (model, catalog) = selector_and_param_model();
    let signoff_yaml = "\
buttons:
  - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true, confirm_message: null }
selectors:
  - { pin: machine.man_mode, permission: P02, confirm: true, confirmed: false, confirm_message: 確認切換運轉模式？ }
parameters:
  - { pin: machine.par_speed, permission: P03, confirm: true, confirmed: false }
";
    let s = signoff(signoff_yaml);
    assert_eq!(
        s.selectors[0].confirm_message.as_deref(),
        Some("確認切換運轉模式？")
    );
    let out = export(&model, &catalog, &s, false).expect("匯出");

    let overview = file(&out, "config/views/overview.yaml").expect("總覽");
    assert!(!overview.contains("selector"), "{overview}");
    assert_eq!(overview.matches("write_tag").count(), 1, "{overview}");

    let params = file(&out, "config/views/parameters.yaml").expect("參數頁");
    assert!(params.contains("type: metric_group"), "{params}");
    assert!(!params.contains("numeric_input"), "{params}");
    assert!(!params.contains("write_tag"), "{params}");
    assert!(params.contains("plc1.D_Speed"), "{params}");
    assert!(params.contains("plc1.D_Ratio"), "{params}");

    let warnings: Vec<(&str, &str)> = out
        .warnings
        .iter()
        .map(|w| (w.code, w.location.as_deref().unwrap_or("")))
        .collect();
    assert!(
        warnings.contains(&("HMI3", "machine.man_step")),
        "{warnings:?}"
    );
    assert!(
        warnings.contains(&("HMI3", "machine.man_raw")),
        "{warnings:?}"
    );
    assert!(
        warnings.contains(&("HMI6", "machine.par_arr")),
        "{warnings:?}"
    );
    assert!(
        !warnings
            .iter()
            .any(|(_, loc)| *loc == "machine.man_mode" || *loc == "machine.man_mode_alt"),
        "含 >=2 項 values 的整數 man_* 不應報 HMI3：{warnings:?}"
    );

    let review = file(&out, "review.md").expect("審閱");
    assert!(review.contains("- [ ] `machine.man_mode`"), "{review}");
    assert!(review.contains("- [ ] `machine.par_speed`"), "{review}");
    assert!(review.contains("- `machine.man_mode_alt`"), "{review}");
    assert!(review.contains("- `machine.par_ratio`"), "{review}");
    assert!(review.contains("- `machine.man_step`"), "{review}");
    assert!(review.contains("- `machine.par_arr`"), "{review}");
}

fn alarm_items_by_tag(out: &Output) -> std::collections::BTreeMap<String, Value> {
    let text = file(out, "config/views/alarms.yaml").expect("警報頁");
    let view: Value = serde_yaml_ng::from_str(text).expect("YAML");
    let mut map = std::collections::BTreeMap::new();
    for card in view["cards"].as_sequence().expect("cards") {
        for item in card["items"].as_sequence().expect("items") {
            let tag = item["tag"].as_str().expect("tag").to_owned();
            map.insert(tag, item.clone());
        }
    }
    map
}

#[test]
fn fixture_alarms_export_estop_high_and_timeout_medium() {
    let out = run(&signoff(&read("hmi/signoff.yaml")), true);
    let items = alarm_items_by_tag(&out);

    let estop = &items["plc1.M_EstopAlarm"];
    assert_eq!(estop["alarm_priority"].as_str(), Some("high"));
    assert_eq!(estop["is_alarm"].as_bool(), Some(true));
    assert_eq!(estop["label"].as_str(), Some("緊急停止警報"));

    for (tag, expected_label) in [
        ("plc1.M_StationFault", "站異常"),
        ("plc1.M_CylErrExt", "伸出逾時"),
        ("plc1.M_CylErrRet", "縮回逾時"),
    ] {
        let item = &items[tag];
        assert_eq!(item["alarm_priority"].as_str(), Some("medium"), "{tag}");
        assert_eq!(item["is_alarm"].as_bool(), Some(true), "{tag}");
        assert_eq!(item["label"].as_str(), Some(expected_label), "{tag}");
    }
}

#[test]
fn alarm_priority_boundary_69_medium_70_high_and_message_overrides() {
    let root_type = "\
id: root_alarm_test
version: 1
title: 根機台
ctrl:
  at_running: { type: bool, label: 運轉中 }
  error_estop: { message: 緊急停止, priority: 90 }
  error_p69: { message: 邊界69, priority: 69 }
  error_p70: { message: 邊界70, priority: 70 }
  error_p1: { message: 最低優先, priority: 1 }
  error_p100: { message: 最高優先, priority: 100 }
  error_default: { message: 預設優先 }
parts:
  cyl: single_cyl
";
    let cyl_type = "\
id: single_cyl
version: 1
title: 單動氣缸
ctrl:
  error_on: { message: ON 端逾時 }
  error_off: { message: OFF 端逾時 }
  error_blank: { message: 空白標籤後備, priority: 70 }
  error_fallback: { message: 類型預設逾時 }
";
    let (catalog, _) = UnitCatalog::standard()
        .with_local(&[("root_alarm_test", root_type), ("single_cyl", cyl_type)])
        .expect("類型");
    let machine_yaml = "\
schema_version: 2
machine:
  id: alarm_boundary_demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: root_alarm_test
    type_version: 1
    bind:
      at_running: plc1.M_Running
      error_estop: plc1.M_Estop
      error_p69: plc1.M_P69
      error_p70: plc1.M_P70
      error_p1: plc1.M_P1
      error_p100: plc1.M_P100
      error_default: plc1.M_Default
      cyl: cyl_clamp
  - id: cyl_clamp
    type: single_cyl
    type_version: 1
    bind:
      error_on: plc1.M_ErrOn
      error_off: plc1.M_ErrOff
      error_blank: plc1.M_ErrBlank
      error_fallback: plc1.M_ErrFallback
    messages:
      error_on: 夾緊逾時
tags:
  - { id: plc1.M_Running, address: M0, type: bool }
  - { id: plc1.M_Estop, address: M1, type: bool, safety_monitor: true }
  - { id: plc1.M_P69, address: M2, type: bool }
  - { id: plc1.M_P70, address: M3, type: bool }
  - { id: plc1.M_P1, address: M4, type: bool }
  - { id: plc1.M_P100, address: M5, type: bool }
  - { id: plc1.M_Default, address: M6, type: bool }
  - { id: plc1.M_ErrOn, address: M10, type: bool, label: ON端異常 }
  - { id: plc1.M_ErrOff, address: M11, type: bool, label: 鬆開逾時 }
  - { id: plc1.M_ErrBlank, address: M12, type: bool, label: '   ' }
  - { id: plc1.M_ErrFallback, address: M13, type: bool }
";
    let model = machine_model::load_checked(machine_yaml, &catalog)
        .expect("機台")
        .resolved;
    let out = export(&model, &catalog, &Signoff::default(), false).expect("匯出");
    let items = alarm_items_by_tag(&out);

    for (tag, expected_priority, expected_label) in [
        ("plc1.M_Estop", "high", "緊急停止"),
        ("plc1.M_P69", "medium", "邊界69"),
        ("plc1.M_P70", "high", "邊界70"),
        ("plc1.M_P1", "medium", "最低優先"),
        ("plc1.M_P100", "high", "最高優先"),
        ("plc1.M_Default", "medium", "預設優先"),
        ("plc1.M_ErrOn", "medium", "夾緊逾時"),
        ("plc1.M_ErrOff", "medium", "鬆開逾時"),
        ("plc1.M_ErrBlank", "high", "空白標籤後備"),
        ("plc1.M_ErrFallback", "medium", "類型預設逾時"),
    ] {
        let item = &items[tag];
        assert_eq!(item["is_alarm"].as_bool(), Some(true), "{tag}");
        assert_eq!(
            item["alarm_priority"].as_str(),
            Some(expected_priority),
            "{tag}"
        );
        assert_eq!(item["label"].as_str(), Some(expected_label), "{tag}");
    }
}

#[test]
fn fixture_at_state_exports_as_message_board_with_six_state_names() {
    let out = run(&signoff(&read("hmi/signoff.yaml")), false);
    let overview = file(&out, "config/views/overview.yaml").expect("總覽");
    let view: Value = serde_yaml_ng::from_str(overview).expect("YAML");
    let cards = view["cards"].as_sequence().expect("cards");

    let board = cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_at_state"))
        .expect("應產生 machine_at_state message_board");
    assert_eq!(board["type"].as_str(), Some("message_board"));
    assert_eq!(board["source_tag"].as_str(), Some("plc1.D_State"));
    assert_eq!(board["empty_text"].as_str(), Some("目前無訊息"));
    assert_eq!(
        board["span"],
        serde_yaml_ng::from_str::<Value>("[1, 1]").unwrap()
    );

    let values = board["values"].as_mapping().expect("values");
    let expected = [
        (0, "停止"),
        (1, "原點復歸"),
        (2, "自動"),
        (3, "暫停"),
        (4, "異常"),
        (5, "手動"),
    ];
    assert_eq!(values.len(), expected.len());
    for (k, v) in expected {
        assert_eq!(
            values.get(Value::Number(k.into())).and_then(Value::as_str),
            Some(v),
            "狀態 {k}"
        );
    }

    // `at_state` 轉成 message_board 後不應重複出現在 machine_status_values metric_group。
    assert!(
        !cards
            .iter()
            .any(|c| c["id"].as_str() == Some("machine_status_values")),
        "{overview}"
    );
}

#[test]
fn message_board_numeric_input_and_selector_export_with_signoff_and_draft() {
    let root_type = "\
id: p2_root
version: 1
title: 主機台
ctrl:
  man_start: { type: bool, label: 啟動, action: pulse }
  man_mode:
    type: int16
    label: 運轉模式
    values:
      10: 維修
      0: 停止
      -1: 未知
      2: 自動
  man_single:
    type: int16
    label: 單項操作
    values:
      0: 關閉
  at_state:
    type: int16
    label: 機台狀態
    values:
      10: 清洗
      0: 停止
      2: 自動
      -1: 未初始化
  at_running: { type: bool, label: 運轉中 }
  msg_status: { type: 'string:32', label: 站台訊息 }
  par_speed: { type: int16, label: 速度, unit: '%', min: 0, max: 100, default: 50 }
  par_ratio: { type: float32, label: 倍率, min: 0.1, max: 2.0, default: 1.0 }
  par_bad_range: { type: int16, label: 無效範圍參數, min: 0, max: 100, default: 50 }
  par_readonly: { type: int16, label: 未簽核參數, unit: ms, min: 10, max: 500, default: 100 }
  error_estop: { message: 緊急停止, priority: 90 }
parts:
  sub: p2_sub
";
    let sub_type = "\
id: p2_sub
version: 1
title: 子單元
ctrl:
  man_sub_mode:
    type: int16
    label: 子單元模式
    values:
      1: 模式一
      2: 模式二
  par_sub_delay: { type: int16, label: 子延遲, min: 5, max: 50, default: 10 }
  error_sub: { message: 子單元異常 }
";
    let (catalog, _) = UnitCatalog::standard()
        .with_local(&[("p2_root", root_type), ("p2_sub", sub_type)])
        .expect("類型");

    let machine_yaml = "\
schema_version: 2
machine:
  id: p2_cards_demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: p2_root
    type_version: 1
    bind:
      man_start: plc1.M_Start
      man_mode: plc1.D_Mode
      man_single: plc1.D_Single
      at_state: plc1.D_State
      at_running: plc1.M_Running
      msg_status: plc1.S_Msg
      par_speed: plc1.D_Speed
      par_ratio: plc1.D_Ratio
      par_bad_range: plc1.D_BadRange
      par_readonly: plc1.D_Readonly
      error_estop: plc1.M_Estop
      sub: sub1
  - id: sub1
    type: p2_sub
    type_version: 1
    bind:
      man_sub_mode: plc1.D_SubMode
      par_sub_delay: plc1.D_SubDelay
      error_sub: plc1.M_SubErr
tags:
  - { id: plc1.M_Start, address: M0, type: bool }
  - { id: plc1.D_Mode, address: D0, type: int16 }
  - { id: plc1.D_Single, address: D1, type: int16 }
  - { id: plc1.D_State, address: D2, type: int16 }
  - { id: plc1.M_Running, address: M1, type: bool }
  - { id: plc1.S_Msg, address: D100, type: 'string:32' }
  - { id: plc1.D_Speed, address: D10, type: int16, label: 主軸速度, min: 10, max: 90 }
  - { id: plc1.D_Ratio, address: D12, type: float32 }
  - { id: plc1.D_BadRange, address: D14, type: int16, min: 80 }
  - { id: plc1.D_Readonly, address: D15, type: int16 }
  - { id: plc1.M_Estop, address: M2, type: bool, safety_monitor: true }
  - { id: plc1.D_SubMode, address: D20, type: int16 }
  - { id: plc1.D_SubDelay, address: D21, type: int16, unit: s }
  - { id: plc1.M_SubErr, address: M3, type: bool }
";
    // note: D_BadRange has tag.min = 80 and pin.max = 100 -> valid; let's test tag.min = 120 > pin.max = 100
    let machine_yaml = machine_yaml.replace("min: 80", "min: 120");
    let model = machine_model::load_checked(&machine_yaml, &catalog)
        .expect("機台")
        .resolved;

    let signoff_yaml = "\
buttons:
  - { pin: machine.man_start, permission: P01, confirm: false, confirmed: true }
selectors:
  - { pin: machine.man_mode, permission: P02, confirm: true, confirmed: true, confirm_message: 自訂切換運轉模式？ }
  - { pin: sub1.man_sub_mode, permission: P04, confirm: true, confirmed: false }
parameters:
  - { pin: machine.par_speed, permission: P03, confirm: true, confirmed: true }
  - { pin: machine.par_ratio, permission: P03, confirm: false, confirmed: true }
  - { pin: machine.par_bad_range, permission: P03, confirm: false, confirmed: true }
  - { pin: sub1.par_sub_delay, permission: P05, confirm: true, confirmed: false }
";
    let s = signoff(signoff_yaml);

    // 正式模式：只產生 confirmed: true 的 selector 與 numeric_input；未簽核者維持唯讀或省略。
    let prod = export(&model, &catalog, &s, false).expect("正式匯出");
    assert_eq!(
        prod.files,
        export(&model, &catalog, &s, false).expect("重複匯出").files
    );
    assert!(
        prod.warnings
            .iter()
            .any(|w| w.code == "HMI3" && w.location.as_deref() == Some("machine.man_single")),
        "{:?}",
        prod.warnings
    );

    let overview: Value =
        serde_yaml_ng::from_str(file(&prod, "config/views/overview.yaml").expect("總覽"))
            .expect("YAML");
    let overview_cards = overview["cards"].as_sequence().expect("cards");

    // 1. selector（根單元放 overview）
    let sel = overview_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_man_mode"))
        .expect("應產生 machine_man_mode selector");
    assert_eq!(sel["type"].as_str(), Some("selector"));
    assert_eq!(sel["title"].as_str(), Some("運轉模式"));
    assert_eq!(sel["write_tag"].as_str(), Some("plc1.D_Mode"));
    assert_eq!(sel["permission"].as_str(), Some("P02"));
    assert_eq!(sel["confirm"].as_bool(), Some(true));
    assert_eq!(sel["confirm_message"].as_str(), Some("自訂切換運轉模式？"));
    let opts: Vec<(i64, &str)> = sel["options"]
        .as_sequence()
        .expect("options")
        .iter()
        .map(|o| {
            (
                o["value"].as_i64().expect("value"),
                o["label"].as_str().expect("label"),
            )
        })
        .collect();
    assert_eq!(opts, [(-1, "未知"), (0, "停止"), (2, "自動"), (10, "維修")]);

    // man_single 不應產生 selector
    assert!(
        !overview_cards
            .iter()
            .any(|c| c["id"].as_str() == Some("machine_man_single"))
    );
    // sub1.man_sub_mode 在正式模式 confirmed: false，無其他按鈕時不應產生 manual.yaml
    assert!(file(&prod, "config/views/manual.yaml").is_none());

    // 2. message_board（at_state 與 msg_status 皆放 overview，鍵依整數升序排列）
    let state_board = overview_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_at_state"))
        .expect("應產生 machine_at_state message_board");
    assert_eq!(state_board["type"].as_str(), Some("message_board"));
    assert_eq!(state_board["source_tag"].as_str(), Some("plc1.D_State"));
    assert_eq!(state_board["empty_text"].as_str(), Some("目前無訊息"));
    let state_keys: Vec<i64> = state_board["values"]
        .as_mapping()
        .expect("values")
        .keys()
        .map(|k| k.as_i64().expect("整數鍵"))
        .collect();
    assert_eq!(state_keys, [-1, 0, 2, 10]);

    let msg_board = overview_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_msg_status"))
        .expect("應產生 machine_msg_status message_board");
    assert_eq!(msg_board["type"].as_str(), Some("message_board"));
    assert_eq!(msg_board["source_tag"].as_str(), Some("plc1.S_Msg"));
    assert!(msg_board.get("values").is_none());

    // 3. numeric_input（parameters.yaml）
    let params_yaml = file(&prod, "config/views/parameters.yaml").expect("參數頁");
    let params: Value = serde_yaml_ng::from_str(params_yaml).expect("YAML");
    let param_cards = params["cards"].as_sequence().expect("cards");

    let speed = param_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_par_speed"))
        .expect("應產生 machine_par_speed numeric_input");
    assert_eq!(speed["type"].as_str(), Some("numeric_input"));
    assert_eq!(speed["title"].as_str(), Some("主軸速度"));
    assert_eq!(speed["write_tag"].as_str(), Some("plc1.D_Speed"));
    assert_eq!(speed["unit"].as_str(), Some("%"));
    assert_eq!(speed["format"].as_str(), Some("%d"));
    assert_eq!(speed["min"].as_f64(), Some(10.0));
    assert_eq!(speed["max"].as_f64(), Some(90.0));
    assert_eq!(speed["permission"].as_str(), Some("P03"));
    assert_eq!(speed["confirm"].as_bool(), Some(true));
    assert_eq!(
        speed["confirm_message"].as_str(),
        Some("確認修改主軸速度？")
    );

    let ratio = param_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_par_ratio"))
        .expect("應產生 machine_par_ratio numeric_input");
    assert_eq!(ratio["format"].as_str(), Some("%.2f"));
    assert_eq!(ratio["unit"].as_str(), Some(""));
    assert_eq!(ratio["confirm"].as_bool(), Some(false));
    assert!(ratio.get("confirm_message").is_none());

    // tag.min (120) >= pin.max (100) 時省略 min/max
    let bad_range = param_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_par_bad_range"))
        .expect("應產生 machine_par_bad_range numeric_input");
    assert!(bad_range.get("min").is_none());
    assert!(bad_range.get("max").is_none());

    // 未簽核與 confirmed: false 維持唯讀 metric_group
    assert!(!params_yaml.contains("sub1_par_sub_delay"));
    assert!(!params_yaml.contains("machine_par_readonly"));
    let ro_machine = param_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("machine_parameters_values"))
        .expect("未簽核參數應為唯讀 metric_group");
    assert_eq!(ro_machine["type"].as_str(), Some("metric_group"));
    assert_eq!(
        ro_machine["metrics"][0]["tag"].as_str(),
        Some("plc1.D_Readonly")
    );
    let ro_sub = param_cards
        .iter()
        .find(|c| c["id"].as_str() == Some("sub1_parameters_values"))
        .expect("未確認子單元參數在正式模式應為唯讀 metric_group");
    assert_eq!(ro_sub["type"].as_str(), Some("metric_group"));

    // 草稿模式（--draft）：已列出但 confirmed: false 的 selector 與 numeric_input 也產生。
    let draft = export(&model, &catalog, &s, true).expect("草稿匯出");
    let manual: Value =
        serde_yaml_ng::from_str(file(&draft, "config/views/manual.yaml").expect("手動頁"))
            .expect("YAML");
    let sub_sel = manual["cards"]
        .as_sequence()
        .expect("cards")
        .iter()
        .find(|c| c["id"].as_str() == Some("sub1_man_sub_mode"))
        .expect("草稿模式子單元應產生 selector");
    assert_eq!(sub_sel["type"].as_str(), Some("selector"));
    assert_eq!(
        sub_sel["confirm_message"].as_str(),
        Some("確認切換子單元模式？")
    );

    let draft_params: Value =
        serde_yaml_ng::from_str(file(&draft, "config/views/parameters.yaml").expect("參數頁"))
            .expect("YAML");
    let sub_par = draft_params["cards"]
        .as_sequence()
        .expect("cards")
        .iter()
        .find(|c| c["id"].as_str() == Some("sub1_par_sub_delay"))
        .expect("草稿模式應產生 sub1_par_sub_delay numeric_input");
    assert_eq!(sub_par["type"].as_str(), Some("numeric_input"));
    assert_eq!(sub_par["unit"].as_str(), Some("s"));
    assert_eq!(
        sub_par["confirm_message"].as_str(),
        Some("確認修改子延遲？")
    );
}
