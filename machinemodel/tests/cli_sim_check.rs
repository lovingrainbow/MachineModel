//! `sim-check` 子命令測試。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DATA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../st-export/tests/fixtures/cyl_station"
);

/// 複製夾具機台資料夾；`edit` 改寫或略過（`None`）每個檔案。
fn machine_dir(name: &str, edit: &dyn Fn(&str, String) -> Option<String>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("machinemodel-sim-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for file in [
        "machine.yaml",
        "types/fx_cylinder.yaml",
        "types/fx_machine.yaml",
        "types/fx_station.yaml",
        "sim/fx_cylinder.yaml",
        "scenarios/cyl_station.yaml",
    ] {
        let text = std::fs::read_to_string(Path::new(DATA).join(file)).expect("夾具");
        if let Some(text) = edit(file, text) {
            let to = dir.join(file);
            std::fs::create_dir_all(to.parent().expect("父目錄")).expect("建立資料夾");
            std::fs::write(to, text).expect("寫入");
        }
    }
    dir
}

fn sim_check(machine: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_machinemodel"))
        .arg("sim-check")
        .arg(machine)
        .output()
        .expect("執行")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn fixture_passes() {
    let out = sim_check(&Path::new(DATA).join("machine.yaml"));
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stderr(&out).is_empty(), "{}", stderr(&out));
}

#[test]
fn rule_violation_exits_1() {
    let dir = machine_dir("rule", &|file, text| {
        Some(if file == "sim/fx_cylinder.yaml" {
            text.replace("type_version: 1", "type_version: 9")
        } else {
            text
        })
    });
    let out = sim_check(&dir.join("machine.yaml"));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("SIM1"), "{}", stderr(&out));
}

#[test]
fn missing_sim_is_only_a_warning() {
    let dir = machine_dir("nosim", &|file, text| {
        (!file.starts_with("sim/") && !file.starts_with("scenarios/")).then_some(text)
    });
    let out = sim_check(&dir.join("machine.yaml"));
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stderr(&out).contains("SIM6"), "{}", stderr(&out));
}

#[test]
fn unreadable_machine_exits_2() {
    let out = sim_check(Path::new("/nonexistent/machine.yaml"));
    assert_eq!(out.status.code(), Some(2));
}
