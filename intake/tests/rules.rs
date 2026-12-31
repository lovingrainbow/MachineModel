//! INT1～INT7 與起草輸出的測試。

use intake::{check, draft_request, parse_devices, parse_draft, parse_requirements};
use machine_model::catalog::UnitCatalog;
use machine_model::diag::{Diagnostic, Severity};

const OK: &str = r"
requirements:
  - { id: R-001, station: 供料站, text: 缺料時暫停取料, source: 會議／王工, status: 已確認 }
safety:
  none: false
  items:
    - { id: SR-001, station: 全機, text: 安全門開啟時停止, source: 會議, status: 已確認,
        handled_by: safety_circuit, component: 安全繼電器 K1 }
followups:
  - { id: F-001, question: 斷電復歸？, status: answered }
";

const DEVICES: &str = r"
devices:
  - { id: DEV-001, name: 推料氣缸, type: cylinder_double, covers: [R-001] }
";

fn run(req: &str, dev: Option<&str>, strict: bool) -> Vec<Diagnostic> {
    let req = parse_requirements(req).expect("需求表應可解析");
    let dev = dev.map(|d| parse_devices(d).expect("裝置清單應可解析"));
    check(&req, dev.as_ref(), &UnitCatalog::standard(), strict)
}

fn codes(diags: &[Diagnostic]) -> Vec<&'static str> {
    diags.iter().map(|d| d.code).collect()
}

#[test]
fn valid_files_have_no_diagnostics() {
    assert_eq!(run(OK, Some(DEVICES), true), vec![]);
}

#[test]
fn int1_bad_format_and_duplicates() {
    for bad in ["R-1", "R-0001", "SR-009", "r-001", "R-00A", "R001"] {
        let req = OK.replace("id: R-001,", &format!("id: {bad},"));
        assert_eq!(codes(&run(&req, None, false)), ["INT1"], "{bad}");
    }
    for (old, new) in [("id: SR-001", "id: R-002"), ("id: F-001", "id: F-1")] {
        assert_eq!(codes(&run(&OK.replace(old, new), None, false)), ["INT1"]);
    }
    let dup = DEVICES.replace(
        "devices:",
        "devices:\n  - { id: DEV-001, name: a, type: cylinder_double }",
    );
    assert_eq!(codes(&run(OK, Some(&dup), false)), ["INT1"]);
    let bad = DEVICES.replace("DEV-001", "D-001");
    assert_eq!(codes(&run(OK, Some(&bad), false)), ["INT1"]);
}

#[test]
fn int2_blank_text_or_source() {
    for (old, new) in [
        ("text: 缺料時暫停取料", "text: '  '"),
        ("source: 會議／王工", "source: ''"),
        ("text: 安全門開啟時停止", "text: ''"),
        ("source: 會議,", "source: ' ',"),
    ] {
        assert_eq!(
            codes(&run(&OK.replace(old, new), None, false)),
            ["INT2"],
            "{old}"
        );
    }
}

#[test]
fn int3_open_followup_is_warning_unless_strict() {
    let req = OK.replace("status: answered", "status: open");
    let normal = run(&req, None, false);
    assert_eq!(codes(&normal), ["INT3"]);
    assert_eq!(normal[0].severity, Severity::Warning);
    assert_eq!(run(&req, None, true)[0].severity, Severity::Error);
    let dropped = OK.replace("status: answered", "status: 不做");
    assert_eq!(run(&dropped, None, true), vec![]);
}

#[test]
fn int4_none_flag_must_match_list() {
    let contradiction = OK.replace("none: false", "none: true");
    assert_eq!(codes(&run(&contradiction, None, false)), ["INT4"]);
    let empty = "requirements: []\nsafety: { none: false, items: [] }\n";
    assert_eq!(codes(&run(empty, None, false)), ["INT4"]);
    let none = "requirements: []\nsafety: { none: true, items: [] }\n";
    assert_eq!(run(none, None, true), vec![]);
}

#[test]
fn int5_confirmed_safety_needs_handler_and_component() {
    let no_handler = OK.replace(
        ",\n        handled_by: safety_circuit, component: 安全繼電器 K1",
        "",
    );
    assert_eq!(codes(&run(&no_handler, None, false)), ["INT5"]);
    let no_component = OK.replace(", component: 安全繼電器 K1", "");
    assert_eq!(codes(&run(&no_component, None, false)), ["INT5"]);
    let blank = OK.replace("component: 安全繼電器 K1", "component: ' '");
    assert_eq!(codes(&run(&blank, None, false)), ["INT5"]);
    let plc = no_component.replace("safety_circuit", "plc_non_safety");
    assert_eq!(run(&plc, None, false), vec![]);
    let pending = no_handler.replace(
        "source: 會議, status: 已確認",
        "source: 會議, status: 待確認",
    );
    assert_eq!(run(&pending, None, false), vec![]);
}

#[test]
fn int6_unknown_device_type() {
    let dev = DEVICES.replace("cylinder_double", "magic_arm");
    let diags = run(OK, Some(&dev), false);
    assert_eq!(codes(&diags), ["INT6"]);
    assert!(diags[0].message.contains("magic_arm"));
}

#[test]
fn int7_coverage_and_references() {
    let uncovered = DEVICES.replace("covers: [R-001]", "covers: []");
    assert_eq!(codes(&run(OK, Some(&uncovered), false)), ["INT7"]);
    assert_eq!(run(OK, None, false), vec![], "沒有裝置清單時略過");
    let dangling = DEVICES.replace("[R-001]", "[R-001, R-999]");
    assert_eq!(codes(&run(OK, Some(&dangling), false)), ["INT7"]);
    let safety_ref = DEVICES.replace("[R-001]", "[R-001, SR-001]");
    assert_eq!(run(OK, Some(&safety_ref), false), vec![]);
    let pending = OK.replacen("status: 已確認", "status: 待確認", 1);
    assert_eq!(run(&pending, Some(&uncovered), false), vec![]);
}

#[test]
fn unknown_fields_and_values_are_rejected() {
    for req in [
        format!("{OK}extra: 1\n"),
        OK.replace("station: 供料站", "station: 供料站, owner: x"),
        OK.replace("none: false", "none: false\n  note: x"),
        OK.replace("status: answered", "status: closed"),
        OK.replace("safety_circuit", "plc_safety"),
        "requirements: []\n".to_owned(),
    ] {
        let errs = parse_requirements(&req).expect_err(&req);
        assert_eq!(codes(&errs), ["PARSE"]);
    }
    assert!(parse_devices(&DEVICES.replace("name:", "model: x, name:")).is_err());
}

#[test]
fn draft_request_is_json_with_instructions() {
    let value: serde_json::Value =
        serde_json::from_str(&draft_request("逐字稿 \"內容\"\n第二行")).unwrap();
    assert_eq!(value["task"], "requirements");
    assert_eq!(value["input"], "逐字稿 \"內容\"\n第二行");
    let instructions = value["instructions"].as_str().unwrap();
    for word in [
        "requirements",
        "safety",
        "followups",
        "handled_by",
        "待確認",
        "不得",
    ] {
        assert!(instructions.contains(word), "{word}");
    }
}

#[test]
fn draft_forces_every_status() {
    let out = r#"{
      "requirements": [
        {"id":"R-001","station":"s","text":"t","source":"x","status":"已確認"},
        {"id":"R-002","station":"s","text":"t","source":"x"}],
      "safety": {"none": false, "items": [
        {"id":"SR-001","station":"s","text":"t","source":"x","status":"不做"}]},
      "followups": [{"id":"F-001","question":"q","status":"answered"}]
    }"#;
    let yaml = parse_draft(out).expect("應可解析");
    assert_eq!(yaml.matches("status: 待確認").count(), 3, "{yaml}");
    assert_eq!(yaml.matches("status: open").count(), 1, "{yaml}");
    assert!(
        !yaml.contains("已確認") && !yaml.contains("answered"),
        "{yaml}"
    );
    parse_requirements(&yaml).expect("草稿可再讀回");
}

#[test]
fn draft_rejects_invalid_output() {
    for (out, code) in [
        ("not json", "PARSE"),
        ("[]", "PARSE"),
        (
            r#"{"requirements":[],"safety":{"none":true,"items":[]},"x":1}"#,
            "PARSE",
        ),
        (
            r#"{"requirements":["a"],"safety":{"none":true,"items":[]}}"#,
            "PARSE",
        ),
        (
            r#"{"requirements":[{"id":"R-1","station":"s","text":"t","source":"x"}],"safety":{"none":true,"items":[]}}"#,
            "INT1",
        ),
        (
            r#"{"requirements":[{"id":"R-001","station":"s","text":"t","source":""}],"safety":{"none":true,"items":[]}}"#,
            "INT2",
        ),
    ] {
        let errs = parse_draft(out).expect_err(out);
        assert_eq!(codes(&errs), [code], "{out}");
    }
}

#[test]
fn draft_leaves_safety_decisions_to_the_engineer() {
    let out = r#"{"requirements":[],"safety":{"none":true,"items":[
        {"id":"SR-001","station":"s","text":"t","source":"x",
         "handled_by":"safety_circuit","component":"K1"}]}}"#;
    let yaml = parse_draft(out).expect("應可解析");
    assert!(yaml.contains("none: false"), "{yaml}");
    assert!(
        !yaml.contains("handled_by") && !yaml.contains("component"),
        "{yaml}"
    );

    let empty = parse_draft(r#"{"requirements":[],"safety":{"none":true,"items":[]}}"#)
        .expect("空清單仍可起草");
    assert!(empty.contains("none: false"), "{empty}");
}
