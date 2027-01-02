#![allow(clippy::assert_is_empty)]

use machine_model::catalog::UnitCatalog;
use machine_model::naming::Prefix;
use machine_model::resolve::{ResolvedModel, RoleSource, resolve};
use machine_model::schema::Role;

const FIXTURE: &str = include_str!("fixtures/valid_units.yaml");

fn resolved() -> ResolvedModel {
    let model = machine_model::load(FIXTURE).expect("fixture 必須通過載入安全規則");
    let catalog = UnitCatalog::standard();
    let diags = machine_model::analyze::check(&model, &catalog);
    assert!(diags.is_empty(), "{diags:#?}");
    resolve(&model, &catalog, FIXTURE)
}

#[test]
fn write_candidate_is_true_only_for_man_and_par_bindings() {
    let r = resolved();
    let wc = |id: &str| r.tag(id).unwrap().write_candidate;
    for id in [
        "plc1.M_Cyl1_ManExt",
        "plc1.M_Cyl1_ManRet",
        "plc1.D_Cyl1_ExtTime", // par_ext_time
        "plc1.D_ModeCmd",      // man_mode
    ] {
        assert!(wc(id), "{id}");
    }
    for id in [
        "plc1.X_Cyl1_Ext_LS", // field 腳
        "plc1.Y_Cyl1_Ext",    // field 腳
        "plc1.M_Cyl1_ErrExt", // error_
        "plc1.M_Estop",
        "plc1.D_ModeAct", // at_mode
        "plc1.M_Spare",   // 沒被任何 Unit 綁定：fail-closed
    ] {
        assert!(!wc(id), "{id}");
    }
}

#[test]
fn role_comes_from_the_pin_prefix_unless_explicit() {
    let r = resolved();
    let t = r.tag("plc1.M_Cyl1_ManExt").unwrap();
    assert_eq!(t.role, Some(Role::Command));
    assert_eq!(t.role_source, RoleSource::Pin(Prefix::Man));
    assert_eq!(r.tag("plc1.M_Cyl1_ErrExt").unwrap().role, Some(Role::Alarm));
    assert_eq!(
        r.tag("plc1.D_Cyl1_ExtTime").unwrap().role,
        Some(Role::Setpoint)
    );
    // field 腳與未綁定的 Tag 沒有 role
    for id in ["plc1.X_Cyl1_Ext_LS", "plc1.M_Spare"] {
        let t = r.tag(id).unwrap();
        assert_eq!((t.role, t.role_source), (None, RoleSource::Unknown), "{id}");
    }
}

#[test]
fn explicit_role_wins_and_is_reported_as_explicit() {
    let text = FIXTURE.replace(
        "{ id: plc1.M_Spare, address: M130, type: bool }",
        "{ id: plc1.M_Spare, address: M130, type: bool, role: status }",
    );
    let model = machine_model::load(&text).unwrap();
    let r = resolve(&model, &UnitCatalog::standard(), &text);
    let t = r.tag("plc1.M_Spare").unwrap();
    assert_eq!(
        (t.role, t.role_source),
        (Some(Role::Status), RoleSource::Explicit)
    );
    assert!(!t.write_candidate);
}

#[test]
fn par_pin_supplies_range_default_and_unit_when_the_tag_has_none() {
    let r = resolved();
    let t = r.tag("plc1.D_Cyl1_ExtTime").unwrap();
    assert_eq!((t.min, t.max), (Some(0.0), Some(30000.0)));
    assert_eq!(t.default, Some(machine_model::schema::Scalar::Int(3000)));
    assert_eq!(t.unit.as_deref(), Some("ms"));
}

#[test]
fn tag_values_beat_pin_values() {
    let text = FIXTURE.replace(
        "{ id: plc1.D_Cyl1_ExtTime, address: D100, type: int16 }",
        "{ id: plc1.D_Cyl1_ExtTime, address: D100, type: int16, min: 100, max: 9000, default: 500, unit: s }",
    );
    let model = machine_model::load(&text).unwrap();
    let r = resolve(&model, &UnitCatalog::standard(), &text);
    let t = r.tag("plc1.D_Cyl1_ExtTime").unwrap();
    assert_eq!((t.min, t.max), (Some(100.0), Some(9000.0)));
    assert_eq!(t.unit.as_deref(), Some("s"));
}

#[test]
fn class_and_binding_details() {
    let r = resolved();
    assert!(r.tag("plc1.X_Cyl1_Ext_LS").unwrap().class_read_only);
    assert!(!r.tag("plc1.M_Cyl1_ManExt").unwrap().class_read_only);
    assert!(r.tag("plc1.M_Estop").unwrap().safety_monitor);
    let b = r.tag("plc1.M_Cyl1_ManExt").unwrap().binding().unwrap();
    assert_eq!(
        (
            b.unit_id.as_str(),
            b.unit_path.as_str(),
            b.pin.as_str(),
            b.prefix
        ),
        ("cyl1", "machine/st1/cyl1", "man_ext", Some(Prefix::Man))
    );
    assert_eq!(r.tag("plc1.M_Cyl1_ManExt").unwrap().bindings.len(), 1);
    let f = r.tag("plc1.Y_Cyl1_Ext").unwrap().binding().unwrap();
    assert_eq!(f.prefix, None);
    assert!(r.tag("plc1.M_Spare").unwrap().bindings.is_empty());
    assert!(r.tag("plc1.M_Spare").unwrap().binding().is_none());
    assert!(!r.tag("plc1.M_Spare").unwrap().spare);
    assert_eq!(r.tag("plc1.M_Spare").unwrap().polarity, None);
    assert!(r.tag("plc1.M_Spare").unwrap().ext.is_empty());
}

#[test]
fn unit_tree_and_paths() {
    let r = resolved();
    let u = |id: &str| r.units.iter().find(|u| u.id == id).unwrap();
    assert_eq!(u("machine").parent, None);
    assert_eq!(u("machine").path, "machine");
    assert_eq!(u("cyl1").parent.as_deref(), Some("st1"));
    assert_eq!(u("cyl1").path, "machine/st1/cyl1");
    assert_eq!(u("cyl1").type_version, 2);
}

#[test]
fn pin_lists_carry_defaults_and_labels() {
    let r = resolved();
    let op = r
        .operations()
        .find(|p| p.unit_id == "cyl1" && p.pin == "man_ext")
        .unwrap();
    assert_eq!(op.label, "伸出");
    assert_eq!(op.tag.as_deref(), Some("plc1.M_Cyl1_ManExt"));

    // 順序：依 units[] 的宣告順序（machine、st1、cyl1），單元內依接腳名字母序
    let alarms: Vec<_> = r
        .alarms()
        .map(|p| (p.unit_id.as_str(), p.pin.as_str()))
        .collect();
    assert_eq!(
        alarms,
        [
            ("machine", "error_estop"),
            ("cyl1", "error_ext"),
            ("cyl1", "error_ret")
        ]
    );
    let ext = r.alarms().find(|p| p.pin == "error_ext").unwrap();
    assert_eq!(ext.message.as_deref(), Some("伸出逾時"));

    assert_eq!(
        r.parameters().map(|p| p.pin.as_str()).collect::<Vec<_>>(),
        ["par_cycle_time", "par_err_time", "par_ext_time"]
    );
    assert!(r.values().any(|p| p.pin == "count_done"));
    assert_eq!(r.messages().count(), 0);
}

#[test]
fn label_falls_back_to_the_function_name() {
    // station_load 的 at_running 沒有 label；詞典有 running → 運轉
    let r = resolved();
    let p = r
        .pins
        .iter()
        .find(|p| p.unit_id == "st1" && p.pin == "at_running")
        .unwrap();
    assert_eq!(p.label, "運轉");
    let p = r
        .pins
        .iter()
        .find(|p| p.unit_id == "st1" && p.pin == "count_done")
        .unwrap();
    assert_eq!(p.label, "done");
}

#[test]
fn coverage_gaps_list_unbound_optional_pins_but_not_wiring_pins() {
    let r = resolved();
    let gaps: Vec<_> = r
        .coverage_gaps()
        .iter()
        .map(|p| (p.unit_id.clone(), p.pin.clone()))
        .collect();
    assert!(gaps.contains(&("cyl1".to_owned(), "par_err_time".to_owned())));
    assert!(gaps.contains(&("st1".to_owned(), "man_start".to_owned())));
    // 已綁定的不在清單內；cmd_／ena_ 純接線不算
    assert!(!gaps.contains(&("cyl1".to_owned(), "man_ext".to_owned())));
    assert!(
        !gaps
            .iter()
            .any(|(_, pin)| pin.starts_with("cmd_") || pin.starts_with("ena_"))
    );
}

#[test]
fn fingerprint_pins_source_and_type_versions() {
    let r = resolved();
    assert_eq!(r.fingerprint.source_hash.len(), 16);
    let crlf = FIXTURE.replace('\n', "\r\n");
    let model = machine_model::load(&crlf).unwrap();
    let r2 = resolve(&model, &UnitCatalog::standard(), &crlf);
    assert_eq!(r.fingerprint.source_hash, r2.fingerprint.source_hash);
    let v: Vec<_> = r
        .fingerprint
        .type_versions
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(
        v,
        [
            ("cylinder_double", 2),
            ("machine_ctrl", 3),
            ("station_load", 1)
        ]
    );
}

#[test]
fn resolve_does_not_panic_on_an_unvalidated_model() {
    // 先決條件被違反（未知類型、不存在的 Tag）時也不得 panic
    let text = "schema_version: 2\nmachine: {id: m, plcs: [{id: plc1, family: inovance_easy}]}\n\
units:\n  - {id: machine, type: ghost, type_version: 9, bind: {x: plc1.NOPE, y: other}}\n";
    let model = machine_model::parse(text).unwrap();
    let r = resolve(&model, &UnitCatalog::standard(), text);
    assert!(r.tags.is_empty());
}

#[test]
fn write_reason_names_the_binding_pin() {
    let r = resolved();
    let reason = r
        .tag("plc1.M_Cyl1_ManExt")
        .unwrap()
        .write_candidate_reason();
    assert!(reason.contains("cyl1.man_ext"), "{reason}");
    assert!(reason.contains("man_*"), "{reason}");

    let reason = r
        .tag("plc1.X_Cyl1_Ext_LS")
        .unwrap()
        .write_candidate_reason();
    assert!(reason.contains("cyl1.lim_ext"), "{reason}");
    assert!(reason.contains("不是可寫候選"), "{reason}");
}

#[test]
fn write_candidate_is_fail_closed_without_bindings() {
    let r = resolved();
    let t = r.tag("plc1.M_Spare").unwrap();
    assert!(!t.write_candidate);
    assert!(t.write_candidate_reason().contains("沒有綁定"));
}

#[test]
fn resolved_pin_carries_values_and_omits_when_absent() {
    // 舊類型檔（無 values）的 ResolvedPin 不帶 values，序列化也不多出 values 欄位
    let r_old = resolved();
    let old_mode = r_old
        .pins
        .iter()
        .find(|p| p.unit_id == "machine" && p.pin == "at_mode")
        .unwrap();
    assert_eq!(old_mode.values, None);
    let old_mode_yaml = serde_yaml_ng::to_string(old_mode).unwrap();
    assert!(!old_mode_yaml.contains("values:"), "{old_mode_yaml}");

    // 標準類型 machine_ctrl v3 的 at_state 帶出狀態值對照表
    let std_state = r_old
        .pins
        .iter()
        .find(|p| p.unit_id == "machine" && p.pin == "at_state")
        .unwrap();
    let std_state_vals = std_state.values.as_ref().unwrap();
    assert_eq!(std_state_vals.get(&0).map(String::as_str), Some("停止"));
    assert_eq!(std_state_vals.get(&1).map(String::as_str), Some("原點復歸"));
    assert_eq!(std_state_vals.get(&5).map(String::as_str), Some("手動"));

    // 有宣告 values 的本地類型：ResolvedPin 與序列化皆帶出對照表
    let local_type = "\
id: mode_ctrl
version: 1
title: 模式控制
ctrl:
  man_mode:
    type: int16
    values:
      0: 停止
      2: 自動
      5: 手動
  at_state:
    type: int16
    values:
      0: 停止
      1: 原點復歸
      2: 自動
";
    let (catalog, _) = UnitCatalog::standard()
        .with_local(&[("mode_ctrl.yaml", local_type)])
        .unwrap();
    let yaml = "\
schema_version: 2
machine:
  id: demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: mode_ctrl
    type_version: 1
    bind:
      man_mode: plc1.D_ModeCmd
      at_state: plc1.D_StateAct
tags:
  - { id: plc1.D_ModeCmd, address: D200, type: int16 }
  - { id: plc1.D_StateAct, address: D201, type: int16 }
";
    let checked = machine_model::load_checked(yaml, &catalog).unwrap();
    let man_mode = checked
        .resolved
        .operations()
        .find(|p| p.pin == "man_mode")
        .unwrap();
    let at_state = checked
        .resolved
        .pins
        .iter()
        .find(|p| p.pin == "at_state")
        .unwrap();
    assert_eq!(
        man_mode
            .values
            .as_ref()
            .unwrap()
            .get(&5)
            .map(String::as_str),
        Some("手動")
    );
    assert_eq!(
        at_state
            .values
            .as_ref()
            .unwrap()
            .get(&1)
            .map(String::as_str),
        Some("原點復歸")
    );
    let dumped = serde_yaml_ng::to_string(&checked.resolved).unwrap();
    assert!(dumped.contains("原點復歸"), "{dumped}");
}

#[test]
fn resolved_pin_carries_error_priority_and_defaults_to_50() {
    // 舊類型檔（省略 priority）：error_* 預設得 50，非 error_* 不帶 priority
    let r_old = resolved();
    let old_ext = r_old.alarms().find(|p| p.pin == "error_ext").unwrap();
    assert_eq!(old_ext.priority, Some(50));
    let std_estop = r_old.alarms().find(|p| p.pin == "error_estop").unwrap();
    assert_eq!(std_estop.priority, Some(90));
    let old_man = r_old
        .pins
        .iter()
        .find(|p| p.unit_id == "cyl1" && p.pin == "man_ext")
        .unwrap();
    assert_eq!(old_man.priority, None);

    // 宣告 1、50、90、100 與省略時的 ResolvedPin
    let local_type = "\
id: alarm_ctrl
version: 1
title: 警報優先級測試
ctrl:
  man_reset: { type: bool }
  error_min: { message: 最低, priority: 1 }
  error_mid: { message: 一般, priority: 50 }
  error_estop: { message: 急停, priority: 90 }
  error_max: { message: 最高, priority: 100 }
  error_default: { message: 省略預設 }
";
    let (catalog, _) = UnitCatalog::standard()
        .with_local(&[("alarm_ctrl.yaml", local_type)])
        .unwrap();
    let yaml = "\
schema_version: 2
machine:
  id: demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: alarm_ctrl
    type_version: 1
    bind:
      man_reset: plc1.M_Reset
      error_min: plc1.M_ErrMin
      error_mid: plc1.M_ErrMid
      error_estop: plc1.M_ErrEstop
      error_max: plc1.M_ErrMax
      error_default: plc1.M_ErrDefault
tags:
  - { id: plc1.M_Reset, address: M100, type: bool }
  - { id: plc1.M_ErrMin, address: M101, type: bool }
  - { id: plc1.M_ErrMid, address: M102, type: bool }
  - { id: plc1.M_ErrEstop, address: M103, type: bool }
  - { id: plc1.M_ErrMax, address: M104, type: bool }
  - { id: plc1.M_ErrDefault, address: M105, type: bool }
";
    let checked = machine_model::load_checked(yaml, &catalog).unwrap();
    let prio_of = |pin: &str| {
        checked
            .resolved
            .alarms()
            .find(|p| p.pin == pin)
            .unwrap()
            .priority
    };
    assert_eq!(prio_of("error_min"), Some(1));
    assert_eq!(prio_of("error_mid"), Some(50));
    assert_eq!(prio_of("error_estop"), Some(90));
    assert_eq!(prio_of("error_max"), Some(100));
    assert_eq!(prio_of("error_default"), Some(50));

    let non_error = checked
        .resolved
        .pins
        .iter()
        .find(|p| p.pin == "man_reset")
        .unwrap();
    assert_eq!(non_error.priority, None);
    let dumped_yaml = serde_yaml_ng::to_string(&checked.resolved).unwrap();
    let dumped: serde_yaml_ng::Value = serde_yaml_ng::from_str(&dumped_yaml).unwrap();
    let pins = dumped["pins"].as_sequence().unwrap();
    let man_yaml = pins.iter().find(|p| p["pin"] == "man_reset").unwrap();
    assert!(man_yaml.get("priority").is_none());
    let estop_yaml = pins.iter().find(|p| p["pin"] == "error_estop").unwrap();
    assert_eq!(estop_yaml["priority"], 90);
    let default_yaml = pins.iter().find(|p| p["pin"] == "error_default").unwrap();
    assert_eq!(default_yaml["priority"], 50);
}

#[test]
fn resolved_pin_message_follows_override_priority_and_legacy_fallback() {
    let root_type = "\
id: cyl_root
version: 1
title: 根單元
parts:
  cyl: single_cyl
";
    let local_type = "\
id: single_cyl
version: 1
title: 單動氣缸
ctrl:
  error_on: { message: ON 端逾時 }
  error_off: { message: OFF 端逾時 }
  error_blank_tag: { message: 空白標籤後備 }
  error_fallback: { message: 類型預設文字 }
";
    let (catalog, _) = UnitCatalog::standard()
        .with_local(&[
            ("cyl_root.yaml", root_type),
            ("single_cyl.yaml", local_type),
        ])
        .unwrap();
    let yaml = "\
schema_version: 2
machine:
  id: demo
  plcs:
    - { id: plc1, family: inovance_easy }
units:
  - id: machine
    type: cyl_root
    type_version: 1
    bind:
      cyl: cyl_clamp
  - id: cyl_clamp
    type: single_cyl
    type_version: 1
    bind:
      error_on: plc1.M_ErrOn
      error_off: plc1.M_ErrOff
      error_blank_tag: plc1.M_ErrBlankTag
      error_fallback: plc1.M_ErrFallback
    messages:
      error_on: 夾緊逾時
tags:
  - { id: plc1.M_ErrOn, address: M100, type: bool, label: 標籤不可覆寫實例 }
  - { id: plc1.M_ErrOff, address: M101, type: bool, label: 鬆開逾時 }
  - { id: plc1.M_ErrBlankTag, address: M102, type: bool, label: '   ' }
  - { id: plc1.M_ErrFallback, address: M103, type: bool }
";
    let checked = machine_model::load_checked(yaml, &catalog).unwrap();
    let msg_of = |pin: &str| {
        checked
            .resolved
            .alarms()
            .find(|p| p.pin == pin)
            .unwrap()
            .message
            .as_deref()
    };
    // 1. units[].messages > tags[].label > type.ctrl.<pin>.message
    assert_eq!(msg_of("error_on"), Some("夾緊逾時"));
    // 2. 未設 units[].messages 時，非空 tags[].label 覆寫類型預設
    assert_eq!(msg_of("error_off"), Some("鬆開逾時"));
    // 3. 空白 tags[].label 與皆未設時，退回類型檔預設 message
    assert_eq!(msg_of("error_blank_tag"), Some("空白標籤後備"));
    assert_eq!(msg_of("error_fallback"), Some("類型預設文字"));

    let unit = checked
        .resolved
        .units
        .iter()
        .find(|u| u.id == "cyl_clamp")
        .unwrap();
    assert_eq!(
        unit.messages.get("error_on").map(String::as_str),
        Some("夾緊逾時")
    );

    // 舊機台檔（無 messages 欄位）在 ResolvedUnit 序列化時也不多出 messages 欄位
    let legacy = resolved();
    let legacy_cyl = legacy.units.iter().find(|u| u.id == "cyl1").unwrap();
    assert!(legacy_cyl.messages.is_empty());
    let legacy_yaml = serde_yaml_ng::to_string(legacy_cyl).unwrap();
    assert!(!legacy_yaml.contains("messages:"), "{legacy_yaml}");
}
