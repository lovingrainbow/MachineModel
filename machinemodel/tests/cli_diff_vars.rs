//! `diff-vars` 子命令測試。CSV 全為合成資料。

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const HEADER: &str = "序號,變數名,資料類型,隱藏初始值,初始值,掉電保持,網路公開,注釋,軟元件位址";

const MODEL: &str = "\
schema_version: 2
machine:
  id: demo
  plcs:
    - { id: plc1, family: inovance_easy }
tags:
  - { id: plc1.X_Start, address: X010, type: bool }
  - { id: plc1.Y_Lamp, address: Y0, type: bool, symbol: Q_Lamp }
  - { id: plc1.D_Count, address: D100, type: int16, retain: true }
";

/// 與 `MODEL` 一致的資料列：`(名稱, 型別, 掉電保持, 位址)`。
const SAME: [(&str, &str, &str, &str); 3] = [
    ("啟動按鈕", "BOOL", "不保持", "X10"),
    ("Q_Lamp", "BOOL", "不保持", "Y000"),
    ("計數", "INT", "保持", "D100"),
];

fn csv(rows: &[(&str, &str, &str, &str)]) -> String {
    let mut out = format!("{HEADER}\r\n");
    for (i, (name, ty, retain, address)) in rows.iter().enumerate() {
        let _ = write!(
            out,
            "{},{name},{ty},,,{retain},私有,\"註解,含逗號\",{address}\r\n",
            i + 1
        );
    }
    out
}

fn big5(text: &str) -> Vec<u8> {
    let (bytes, _, unmappable) = encoding_rs::BIG5.encode(text);
    assert!(!unmappable);
    bytes.into_owned()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("machinemodel-diff-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建立暫存資料夾");
    dir
}

fn run_in(dir: &Path, model: &str, plc: &[u8], extra: &[&str]) -> Output {
    std::fs::write(dir.join("machine.yaml"), model).unwrap();
    std::fs::write(dir.join("vars.csv"), plc).unwrap();
    Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("diff-vars")
        .arg(dir.join("machine.yaml"))
        .arg("--plc")
        .arg(dir.join("vars.csv"))
        .args(extra)
        .output()
        .expect("無法執行 machinemodel")
}

fn run(name: &str, plc: &[u8]) -> Output {
    run_in(&temp_dir(name), MODEL, plc, &[])
}

fn assert_exit(output: &Output, code: i32) -> (String, String) {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(code), "{stdout}\n{stderr}");
    (stdout, stderr)
}

#[test]
fn identical_big5_and_utf8_exit_0() {
    let text = csv(&SAME);
    for (name, bytes) in [
        ("big5", big5(&text)),
        ("utf8", text.clone().into_bytes()),
        ("bom", format!("\u{feff}{text}").into_bytes()),
    ] {
        let (stdout, _) = assert_exit(&run(name, &bytes), 0);
        assert!(stdout.contains("沒有差異"), "{stdout}");
    }
}

#[test]
fn reports_every_kind_of_difference() {
    let rows = [
        ("啟動按鈕", "INT", "不保持", "X010"),
        ("Q_Other", "BOOL", "保持", "Y0"),
        ("多的", "BOOL", "不保持", "M5"),
    ];
    let (stdout, _) = assert_exit(&run("kinds", &big5(&csv(&rows))), 1);
    for expected in [
        "只在 PLC（1）",
        "M5 多的",
        "只在模型（1）",
        "D100 plc1.D_Count",
        "型別不同（1）",
        "變數名不同（1）",
        "Q_Other",
        "掉電保持不同（1）",
    ] {
        assert!(stdout.contains(expected), "缺少 {expected}：\n{stdout}");
    }
}

#[test]
fn x_is_octal_so_x8_is_unparseable_and_x10_is_not_x8() {
    let mut rows = SAME.to_vec();
    rows.push(("壞位址", "BOOL", "不保持", "X8"));
    let (stdout, _) = assert_exit(&run("octal", &big5(&csv(&rows))), 1);
    assert!(stdout.contains("無法解析的位址（1）"), "{stdout}");
    assert!(stdout.contains("X8"), "{stdout}");
}

#[test]
fn unknown_data_type_and_retain_value_are_reported_not_guessed() {
    let mut rows = SAME.to_vec();
    rows[0].1 = "TON";
    rows[1].2 = "？";
    let (stdout, _) = assert_exit(&run("unknown", csv(&rows).as_bytes()), 1);
    assert!(stdout.contains("未知的資料類型（1）"), "{stdout}");
    assert!(stdout.contains("TON"), "{stdout}");
    assert!(stdout.contains("無法辨識的掉電保持值（1）"), "{stdout}");
    assert!(!stdout.contains("型別不同"), "{stdout}");
}

#[test]
fn variables_without_address_are_listed_but_not_differences() {
    let mut rows = SAME.to_vec();
    rows.push(("內部變數", "TON", "不保持", ""));
    let (stdout, _) = assert_exit(&run("noaddr", &big5(&csv(&rows))), 0);
    assert!(stdout.contains("沒有軟元件位址"), "{stdout}");
    assert!(stdout.contains("內部變數"), "{stdout}");
}

#[test]
fn duplicate_plc_address_pairs_by_name() {
    let mut rows = vec![("別名", "BOOL", "不保持", "Y0")];
    rows.extend(SAME);
    let (stdout, _) = assert_exit(&run("alias", &big5(&csv(&rows))), 1);
    assert!(stdout.contains("只在 PLC（1）"), "{stdout}");
    assert!(stdout.contains("Y0 別名"), "{stdout}");
    assert!(!stdout.contains("變數名不同"), "{stdout}");
}

#[test]
fn plc_id_selects_among_several_plcs() {
    let model = MODEL.replace(
        "family: inovance_easy }\n",
        "family: inovance_easy }\n    - { id: plc2, family: inovance_easy }\n",
    );
    let dir = temp_dir("plcid");
    let bytes = big5(&csv(&SAME));
    let (_, stderr) = assert_exit(&run_in(&dir, &model, &bytes, &[]), 2);
    assert!(stderr.contains("--plc-id"), "{stderr}");
    assert_exit(&run_in(&dir, &model, &bytes, &["--plc-id", "plc1"]), 0);
    assert_exit(&run_in(&dir, &model, &bytes, &["--plc-id", "plc2"]), 1);
    assert_exit(&run_in(&dir, &model, &bytes, &["--plc-id", "plc9"]), 2);
}

#[test]
fn usage_and_read_errors_exit_2() {
    let good = csv(&SAME);
    for (name, bytes) in [
        ("empty", Vec::new()),
        ("header", b"a,b,c\r\n".to_vec()),
        ("columns", format!("{HEADER}\r\n1,a,BOOL\r\n").into_bytes()),
        ("quote", format!("{good}4,\"abc").into_bytes()),
        ("binary", vec![0xFF, 0xFE, 0x00, 0x81]),
    ] {
        assert_exit(&run(name, &bytes), 2);
    }
    let dir = temp_dir("model");
    assert_exit(
        &run_in(&dir, "schema_version: 1\n", good.as_bytes(), &[]),
        2,
    );
    let siemens =
        "schema_version: 2\nmachine: { id: d, plcs: [{ id: plc1, family: siemens_s7_1200 }] }\n";
    let (_, stderr) = assert_exit(&run_in(&dir, siemens, good.as_bytes(), &[]), 2);
    assert!(stderr.contains("Inovance"), "{stderr}");
    let missing = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .args(["diff-vars", "no.yaml", "--plc", "no.csv"])
        .output()
        .unwrap();
    assert_exit(&missing, 2);
}

#[test]
fn inputs_are_not_modified() {
    let dir = temp_dir("readonly");
    let bytes = big5(&csv(&[]));
    assert_exit(&run_in(&dir, MODEL, &bytes, &[]), 1);
    assert_eq!(std::fs::read(dir.join("vars.csv")).unwrap(), bytes);
    assert_eq!(
        std::fs::read_to_string(dir.join("machine.yaml")).unwrap(),
        MODEL
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
}
