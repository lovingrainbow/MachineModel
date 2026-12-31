//! `scaffold-st` 子命令測試。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use machine_model::catalog::UnitCatalog;
use machine_model::st_check::check_unit_st;
use machine_model::unit_type::parse_unit_type;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "machinemodel-scaffold-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建立暫存資料夾");
    dir
}

fn scaffold(args: &[&str], out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("scaffold-st")
        .args(args)
        .arg("--out")
        .arg(out)
        .output()
        .expect("無法執行 machinemodel")
}

fn assert_exit(output: &Output, code: i32) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    stderr
}

/// 本體（最後一個 `END_VAR` 之後）只能有註解與 `END_FUNCTION_BLOCK`。
fn assert_body_has_no_logic(st: &str) {
    let body = st.rsplit("END_VAR").next().expect("有本體");
    for line in body.lines().map(str::trim) {
        assert!(
            line.is_empty() || line.starts_with("//") || line == "END_FUNCTION_BLOCK",
            "本體出現非註解內容：{line}"
        );
    }
    assert!(body.contains("TODO"), "{st}");
}

#[test]
fn every_standard_type_gets_a_clean_skeleton() {
    let dir = temp_dir("standard");
    for ty in UnitCatalog::standard().iter() {
        assert_exit(&scaffold(&[&ty.id], &dir), 0);
        let st = std::fs::read_to_string(dir.join(format!("{}.st", ty.id))).expect("旁檔");
        let diags = check_unit_st(ty, &st);
        assert!(diags.is_empty(), "{}：{diags:?}", ty.id);
        assert_body_has_no_logic(&st);
    }
}

const LOCAL: &str = "\
id: fx_press
version: 3
title: \"測試夾具 *) IF\"
field:
  in:
    ready: { type: bool, label: \"就緒\\nEND_VAR\" }
    level: { type: int16 }
    note: { type: 'string:16' }
  out:
    total: { type: int32 }
    ratio: { type: float32 }
ctrl:
  cmd_go: { type: bool }
parts:
  cyl: cylinder_double
";

#[test]
fn local_type_with_parts_passes_and_is_loadable() {
    let dir = temp_dir("local");
    let types = dir.join("types");
    std::fs::create_dir(&types).unwrap();
    std::fs::write(types.join("fx_press.yaml"), LOCAL).unwrap();
    let out = types.join("fx_press.st");
    assert_exit(
        &scaffold(&["fx_press", "--types", types.to_str().unwrap()], &out),
        0,
    );
    let st = std::fs::read_to_string(&out).expect("旁檔");
    let ty = parse_unit_type("fx_press.yaml", LOCAL).unwrap();
    let diags = check_unit_st(&ty, &st);
    assert!(diags.is_empty(), "{diags:?}\n{st}");
    assert!(st.contains("cyl : ST_cylinder_double;"), "{st}");
    assert!(st.contains("note : STRING;"), "{st}");
    assert_body_has_no_logic(&st);
    // 產出的旁檔能被 check-types 載入
    let check = Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("check-types")
        .arg(&types)
        .output()
        .unwrap();
    assert_exit(&check, 0);
}

#[test]
fn existing_file_is_never_overwritten() {
    let dir = temp_dir("exists");
    let out = dir.join("cylinder_double.st");
    std::fs::write(&out, "keep").unwrap();
    for target in [&out, &dir] {
        let stderr = assert_exit(&scaffold(&["cylinder_double"], target), 2);
        assert!(stderr.contains("不覆蓋"), "{stderr}");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "keep");
    }
}

#[test]
fn missing_parent_directory_is_created() {
    let dir = temp_dir("parent");
    let out = dir.join("a/b/x.st");
    assert_exit(&scaffold(&["cylinder_double"], &out), 0);
    assert!(out.is_file());
    let trailing = format!("{}/new/", dir.display());
    assert_exit(&scaffold(&["cylinder_double"], Path::new(&trailing)), 0);
    assert!(dir.join("new/cylinder_double.st").is_file());
}

#[test]
fn unknown_type_or_missing_types_dir_exits_2() {
    let dir = temp_dir("unknown");
    let stderr = assert_exit(&scaffold(&["nope"], &dir), 2);
    assert!(stderr.contains("nope"), "{stderr}");
    let missing = dir.join("no-such");
    assert_exit(
        &scaffold(
            &["cylinder_double", "--types", missing.to_str().unwrap()],
            &dir,
        ),
        2,
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn field_pin_without_litest_type_exits_1_with_u25() {
    let dir = temp_dir("u25");
    let types = dir.join("types");
    std::fs::create_dir(&types).unwrap();
    let yaml = "id: fx_u\nversion: 1\ntitle: T\nfield:\n  in:\n    raw: { type: uint16 }\n";
    std::fs::write(types.join("fx_u.yaml"), yaml).unwrap();
    let out = dir.join("fx_u.st");
    let stderr = assert_exit(
        &scaffold(&["fx_u", "--types", types.to_str().unwrap()], &out),
        1,
    );
    assert!(stderr.contains("[U25]"), "{stderr}");
    assert!(!out.exists());
}
