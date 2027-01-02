//! `export-st` 子命令測試。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// 與 `st-export` 測試共用的機台與本地類型。
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../st-export/tests/data");

/// 建一個機台資料夾：`machine.yaml` 加 `types/`。`edit` 改寫每個檔案的內容。
fn machine_dir(name: &str, edit: &dyn Fn(&str, String) -> Option<String>) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("machinemodel-export-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("types")).expect("建立暫存資料夾");
    let files = [
        ("machine.yaml", "machine.yaml"),
        ("root.yaml", "types/cell_root.yaml"),
        ("root.st", "types/cell_root.st"),
        ("station.yaml", "types/clamp_station.yaml"),
        ("station.st", "types/clamp_station.st"),
        ("clamp.yaml", "types/clamp.yaml"),
        ("clamp.st", "types/clamp.st"),
        ("lamp.yaml", "types/lamp.yaml"),
    ];
    for (from, to) in files {
        let text = std::fs::read_to_string(Path::new(DATA).join(from))
            .expect("測試資料")
            .replace('\r', "");
        if let Some(text) = edit(from, text) {
            std::fs::write(dir.join(to), text).expect("寫入測試資料");
        }
    }
    dir
}

#[allow(clippy::unnecessary_wraps)] // 與 `machine_dir` 的回呼簽章一致
fn unchanged(_: &str, text: String) -> Option<String> {
    Some(text)
}

fn export(dir: &Path, extra: &[&str]) -> (Output, PathBuf) {
    let out = dir.join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("export-st")
        .arg(dir.join("machine.yaml"))
        .args(extra)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("無法執行 machinemodel");
    (output, out)
}

const OPENPLC: &[&str] = &["--target", "openplc"];

fn assert_exit(output: &Output, code: i32) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    stderr
}

#[test]
fn success_writes_both_files() {
    let dir = machine_dir("ok", &unchanged);
    let (output, out) = export(&dir, OPENPLC);
    assert_exit(&output, 0);
    let st = std::fs::read_to_string(out.join("machine.st")).expect("machine.st");
    assert!(st.contains("FUNCTION_BLOCK machine_logic"), "{st}");
    let csv = std::fs::read_to_string(out.join("symbols.csv")).expect("symbols.csv");
    assert!(csv.starts_with("Symbol,Type,Address,TagId\n"), "{csv}");
}

#[test]
fn existing_empty_out_dir_is_accepted() {
    let dir = machine_dir("empty", &unchanged);
    std::fs::create_dir(dir.join("out")).expect("建立輸出資料夾");
    assert_exit(&export(&dir, OPENPLC).0, 0);
}

#[test]
fn non_empty_out_dir_exits_2_without_overwriting() {
    let dir = machine_dir("nonempty", &unchanged);
    std::fs::create_dir(dir.join("out")).expect("建立輸出資料夾");
    std::fs::write(dir.join("out/machine.st"), "keep").expect("寫入");
    let (output, out) = export(&dir, OPENPLC);
    assert_exit(&output, 2);
    assert_eq!(
        std::fs::read_to_string(out.join("machine.st")).unwrap(),
        "keep"
    );
    assert!(!out.join("symbols.csv").exists());
}

#[test]
fn out_that_is_a_file_exits_2() {
    let dir = machine_dir("file", &unchanged);
    std::fs::write(dir.join("out"), "x").expect("寫入");
    assert_exit(&export(&dir, OPENPLC).0, 2);
}

#[test]
fn missing_or_unknown_target_exits_2() {
    let dir = machine_dir("target", &unchanged);
    assert_exit(&export(&dir, &[]).0, 2);
    assert_exit(&export(&dir, &["--target", "autoshop"]).0, 2);
}

#[test]
fn missing_sidecar_exits_1_with_u20() {
    let dir = machine_dir("u20", &|name, text| (name != "clamp.st").then_some(text));
    let (output, out) = export(&dir, OPENPLC);
    let stderr = assert_exit(&output, 1);
    assert!(stderr.contains("[U20] types[clamp]"), "{stderr}");
    assert!(!out.exists(), "失敗時不寫任何檔案");
}

#[test]
fn unsupported_type_exits_1_with_u25() {
    let dir = machine_dir("u25", &|name, text| {
        Some(match name {
            "clamp.yaml" => text.replace("type: int16", "type: uint16"),
            "machine.yaml" => text.replace("D100, type: int16", "D100, type: uint16"),
            _ => text,
        })
    });
    let (output, out) = export(&dir, OPENPLC);
    let stderr = assert_exit(&output, 1);
    assert!(stderr.contains("[U25]"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn type_version_mismatch_exits_1_with_u2() {
    let dir = machine_dir("u2", &|name, text| {
        Some(if name == "machine.yaml" {
            text.replace("type_version: 2", "type_version: 9")
        } else {
            text
        })
    });
    let (output, out) = export(&dir, OPENPLC);
    let stderr = assert_exit(&output, 1);
    assert!(stderr.contains("[U2]"), "{stderr}");
    assert!(!out.exists());
}

#[test]
fn openplc_editor_writes_the_project_and_a_loadable_copy() {
    let dir = machine_dir("editor", &|name, text| {
        Some(if name == "machine.yaml" {
            text.replace("      msg_note: plc1.D_Note\n", "")
        } else {
            text
        })
    });
    let original = std::fs::read_to_string(dir.join("machine.yaml")).expect("原檔");
    let (output, out) = export(&dir, &["--target", "openplc-editor"]);
    assert_exit(&output, 0);
    assert_eq!(
        std::fs::read_to_string(dir.join("machine.yaml")).expect("原檔"),
        original
    );
    for file in [
        "machine.openplc.yaml",
        "symbols.csv",
        "types/clamp.yaml",
        "types/clamp.st",
        "types/lamp.yaml",
        "project/project.json",
        "project/pous/programs/main.st",
        "project/datatypes/ST_clamp.dt",
        "project/devices/servers/modbus.json",
    ] {
        assert!(out.join(file).is_file(), "缺少 {file}");
    }
    let check = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("check")
        .arg(out.join("machine.openplc.yaml"))
        .output()
        .expect("無法執行 machinemodel");
    assert_exit(&check, 0);
}

#[test]
fn openplc_editor_rejects_a_bound_string() {
    let dir = machine_dir("editor-string", &unchanged);
    let (output, out) = export(&dir, &["--target", "openplc-editor"]);
    let stderr = assert_exit(&output, 1);
    assert!(stderr.contains("字串"), "{stderr}");
    assert!(!out.exists());
}

const INOVANCE: &[&str] = &["--target", "inovance"];

/// 夾具機台（`st-export` 測試共用），直接讀原資料夾。
const CYL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../st-export/tests/fixtures/cyl_station/machine.yaml"
);

#[test]
fn inovance_writes_bodies_and_tables_and_prints_warnings() {
    let out = std::env::temp_dir().join(format!("machinemodel-inovance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let output = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .args(["export-st", CYL, "--target", "inovance", "--out"])
        .arg(&out)
        .output()
        .expect("無法執行 machinemodel");
    let stderr = assert_exit(&output, 0);
    assert!(stderr.contains("INT_TO_TIME"), "{stderr}");
    for file in [
        "README.md",
        "main.st",
        "fb/fx_cylinder.body.st",
        "tables/global_variables.csv",
        "tables/fb_interfaces.csv",
        "對照表.md",
        "symbols.csv",
    ] {
        assert!(out.join(file).is_file(), "缺少 {file}");
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn inovance_missing_sidecar_exits_1_without_output() {
    let dir = machine_dir("inovance-u20", &|name, text| {
        (name != "clamp.st").then_some(text)
    });
    let (output, out) = export(&dir, INOVANCE);
    let stderr = assert_exit(&output, 1);
    assert!(stderr.contains("[U20]"), "{stderr}");
    assert!(!out.exists());
}
