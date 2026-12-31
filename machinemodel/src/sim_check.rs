//! `sim-check` 子命令：檢查 `sim/*.yaml` 與 `scenarios/*.yaml`（規則 SIM1～SIM6）。

use std::path::{Path, PathBuf};

use machine_model::diag::Diagnostic;

/// `machinemodel sim-check <machine.yaml>` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 機台設定檔（`machine.yaml` v2）。模擬行為與情境讀自其旁邊的 `sim/`、`scenarios/`。
    pub machine: PathBuf,
}

/// 執行檢查：0 通過（可有警告）、1 模型或規則錯誤、2 I/O 錯誤。
pub fn run(args: &Args) -> i32 {
    match check(args) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn report(diags: &[Diagnostic]) {
    for d in diags {
        eprintln!("{d}");
    }
}

fn check(args: &Args) -> Result<(), i32> {
    let text = std::fs::read_to_string(&args.machine).map_err(|e| {
        eprintln!("無法讀取 {}：{e}", args.machine.display());
        2
    })?;
    let catalog = crate::check::catalog_beside(&args.machine)?;
    let checked = machine_model::load_checked(&text, &catalog).map_err(|d| {
        report(&d);
        1
    })?;
    report(&checked.warnings);

    let dir = args.machine.parent().unwrap_or_else(|| Path::new("."));
    let sim_files = yaml_files(&dir.join("sim"))?;
    let scenario_files = yaml_files(&dir.join("scenarios"))?;
    let specs = io_sim::load_sim_specs(&borrowed(&sim_files));
    let scenarios = io_sim::load_scenarios(&borrowed(&scenario_files));
    let (specs, scenarios) = match (specs, scenarios) {
        (Ok(specs), Ok(scenarios)) => (specs, scenarios),
        (specs, scenarios) => {
            report(&specs.err().unwrap_or_default());
            report(&scenarios.err().unwrap_or_default());
            return Err(1);
        }
    };
    let found = io_sim::check(&checked.resolved, &catalog, &specs, &scenarios);
    report(&found);
    if found.iter().any(Diagnostic::is_error) {
        return Err(1);
    }
    println!("模擬行為 {} 份、情境 {} 個", specs.len(), scenarios.len());
    Ok(())
}

fn borrowed(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect()
}

/// 目錄下的 `*.yaml`（依路徑排序）；目錄不存在視為沒有檔案，讀不到回 `Err(2)`。
fn yaml_files(dir: &Path) -> Result<Vec<(String, String)>, i32> {
    let failed = |path: &Path, e: std::io::Error| {
        eprintln!("無法讀取 {}：{e}", path.display());
        2
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failed(dir, e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| failed(dir, e))?.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("yaml"))
        {
            let text = std::fs::read_to_string(&path).map_err(|e| failed(&path, e))?;
            files.push((path.display().to_string(), text));
        }
    }
    files.sort();
    Ok(files)
}
