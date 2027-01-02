#![cfg(feature = "schema")]
#![allow(clippy::assert_is_empty)]

use machine_model::unit_type::{parse_unit_type, validate_unit_type, validate_unit_type_schema};

fn is_sc(code: &str) -> bool {
    code == "SC2" || code == "SC3"
}

fn both_fail(text: &str) {
    let code_err = parse_unit_type("t.yaml", text).unwrap_err();
    assert!(
        !code_err.is_empty() && code_err.iter().all(|d| is_sc(d.code)),
        "程式碼版應報 SC2/SC3：{text} -> {code_err:?}"
    );
    // 只跑 Schema（不經 parse），讓一致性測試能獨立判定 Schema
    let schema_err = validate_unit_type_schema(text);
    assert!(
        !schema_err.is_empty() && schema_err.iter().all(|d| is_sc(d.code)),
        "Schema 版應報 SC2/SC3：{text} -> {schema_err:?}"
    );
}

fn both_pass(text: &str) {
    assert!(
        parse_unit_type("t.yaml", text).is_ok(),
        "程式碼版應通過：{text}"
    );
    let errs = validate_unit_type_schema(text);
    assert!(errs.is_empty(), "Schema 版應通過：{text} -> {errs:?}");
}

fn with(ctrl: &str) -> String {
    format!("id: t\nversion: 1\ntitle: T\nctrl:\n{ctrl}")
}

#[test]
fn standard_types_pass_schema_validation() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../standards/unit-types");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).expect("找不到 standards/unit-types") {
        let path = entry.expect("目錄項").path();
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("yaml"))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("讀取類型檔");
        let errs = validate_unit_type(&text);
        assert!(errs.is_empty(), "{}: {errs:?}", path.display());
        count += 1;
    }
    assert!(count >= 3, "標準類型太少：{count}");
}

#[test]
fn consistency_sc2_structure_errors() {
    for text in [
        "id: t\nversion: 1\n".to_owned(),
        "id: t\nversion: 1\ntitle: T\nbogus: 1\n".to_owned(),
        with("  man_a: { writable: true }\n"),
        with("  man_a: { write_permission: P01 }\n"),
        "id: t\nversion: 1\ntitle: [\n".to_owned(),
        "id: 'bad id'\nversion: 1\ntitle: T\n".to_owned(),
        "id: t\nversion: 0\ntitle: T\n".to_owned(),
        "id: t\nversion: 1\ntitle: ''\n".to_owned(),
    ] {
        both_fail(&text);
    }
}

/// 重複鍵只能由 `StrictMap` 在解析階段擋下；YAML→JSON 會靜默保留最後一個，
/// 所以 Schema-only 路徑判定不了，這個案例只驗程式碼版與完整入口。
#[test]
fn duplicate_keys_are_rejected_by_parser_not_schema_only() {
    let text = with("  man_a: {}\n  man_a: {}\n");
    let code_err = parse_unit_type("t.yaml", &text).unwrap_err();
    assert!(code_err.iter().all(|d| d.code == "SC2"), "{code_err:?}");
    let full = validate_unit_type(&text);
    assert!(
        !full.is_empty() && full.iter().all(|d| d.code == "SC2"),
        "{full:?}"
    );
}

#[test]
fn consistency_sc3_prefix_rules() {
    for text in [
        with("  lim_ext: { type: bool }\n"),
        with("  par: {}\n"),
        with("  pv_t: {}\n"),
        with("  msg_m: {}\n"),
        with("  par_x: { type: int16 }\n"),
        with("  par_x: { type: int16, min: 0, max: 5 }\n"),
        with("  error_x: {}\n"),
        with("  error_x: { message: '' }\n"),
        with("  msg_m: { type: int16 }\n"),
        with("  man_a: { type: integer }\n"),
        with("  pv_t: { type: 'string:0' }\n"),
        with("  par_x: { type: 'int16[0]' }\n"),
        with("  par_x: { type: 'int16[501]' }\n"),
        with("  par_x: { type: 'string:4[2]' }\n"),
    ] {
        both_fail(&text);
    }
    both_pass(&with("  msg_m: { type: 'string:16' }\n"));
}

#[test]
fn consistency_field_and_part_rules() {
    both_fail("id: t\nversion: 1\ntitle: T\nfield:\n  in:\n    man_x: { type: bool }\n");
    both_fail("id: t\nversion: 1\ntitle: T\nfield:\n  out:\n    v: { type: other_unit }\n");
    both_fail("id: t\nversion: 1\ntitle: T\nparts:\n  p: bool\n");
    both_fail("id: t\nversion: 1\ntitle: T\nparts:\n  'p-1': other\n");
}

#[test]
fn schema_diagnostics_are_traditional_chinese_with_location() {
    let errs = validate_unit_type(&with("  lim_ext: {}\n"));
    assert!(!errs.is_empty());
    let text = errs[0].to_string();
    assert!(text.starts_with("[SC"), "{text}");
    assert!(text.contains("types[t].ctrl[lim_ext]"), "{text}");
}

#[test]
fn action_is_only_for_bool_man_pins() {
    for action in ["pulse", "jog", "latch", "heartbeat"] {
        both_pass(&with(&format!("  man_start: {{ action: {action} }}\n")));
    }
    both_pass(&with("  man_start: { type: bool, action: pulse }\n"));
    both_fail(&with("  man_start: { action: toggle }\n"));
    both_fail(&with("  man_mode: { type: int16, action: latch }\n"));
    both_fail(&with("  at_start: { action: pulse }\n"));
}

#[test]
fn values_is_only_for_integer_at_and_man_pins() {
    for ty in ["int16", "uint16", "int32", "uint32", "int64", "uint64"] {
        both_pass(&with(&format!(
            "  at_state: {{ type: {ty}, values: {{ 0: 停止, 2: 自動 }} }}\n"
        )));
        both_pass(&with(&format!(
            "  man_mode: {{ type: {ty}, values: {{ 0: 停止, 5: 手動 }} }}\n"
        )));
    }
    both_pass(&with(
        "  at_state: { type: int16, values: { -1: 異常, 0: 正常 } }\n",
    ));

    for bad in [
        with("  at_state: { values: { 0: 停止 } }\n"),
        with("  man_mode: { values: { 0: 停止 } }\n"),
        with("  at_state: { type: bool, values: { 0: 停止 } }\n"),
        with("  man_speed: { type: float32, values: { 0: 低速 } }\n"),
        with("  at_str: { type: 'string:8', values: { 0: A } }\n"),
        with("  at_arr: { type: 'int16[2]', values: { 0: A } }\n"),
        with("  par_mode: { type: int16, min: 0, max: 2, default: 0, values: { 0: A } }\n"),
        with("  sts_mode: { type: int16, values: { 0: A } }\n"),
        with("  error_e: { message: 異常, values: { 0: A } }\n"),
        with("  at_state: { type: int16, values: {} }\n"),
        with("  at_state: { type: int16, values: { 0: '' } }\n"),
        with("  at_state: { type: int16, values: { abc: 停止 } }\n"),
        with("  man_mode: { type: int16, action: pulse, values: { 0: 停止 } }\n"),
        with("  man_mode: { type: bool, action: pulse, values: { 0: 停止 } }\n"),
        with("  man_mode: { action: pulse, values: { 0: 停止 } }\n"),
    ] {
        both_fail(&bad);
    }
}

#[test]
fn error_priority_rules() {
    both_pass(&with("  error_ext: { message: 伸出逾時 }\n"));
    for prio in [1, 50, 90, 100] {
        both_pass(&with(&format!(
            "  error_ext: {{ message: 伸出逾時, priority: {prio} }}\n"
        )));
    }

    for bad in [
        with("  error_ext: { message: 逾時, priority: 0 }\n"),
        with("  error_ext: { message: 逾時, priority: 101 }\n"),
        with("  error_ext: { message: 逾時, priority: -1 }\n"),
        with("  error_ext: { message: 逾時, priority: \"high\" }\n"),
        with("  error_ext: { message: 逾時, priority: 1.5 }\n"),
        with("  man_ext: { type: bool, priority: 80 }\n"),
        with("  at_ext: { priority: 50 }\n"),
        with("  sts_ok: { priority: 50 }\n"),
        with("  cmd_run: { priority: 50 }\n"),
        with("  ena_run: { priority: 50 }\n"),
        with("  count_n: { priority: 50 }\n"),
        with("  pv_temp: { type: int16, priority: 50 }\n"),
        with("  msg_info: { type: 'string:16', priority: 50 }\n"),
        with("  par_t: { type: int16, min: 0, max: 10, default: 5, priority: 50 }\n"),
    ] {
        both_fail(&bad);
    }
}
