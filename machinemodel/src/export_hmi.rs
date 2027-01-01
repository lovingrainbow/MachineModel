//! `export-hmi` 子命令：產生 HMI 設定檔。產生邏輯在 `hmi-export`。

use std::path::{Path, PathBuf};

use hmi_export::Signoff;
use machine_model::diag::Diagnostic;

/// `machinemodel export-hmi <machine.yaml> --out <資料夾>` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 機台設定檔（`machine.yaml` v2）。簽核檔讀自其旁邊的 `hmi/signoff.yaml`。
    pub machine: PathBuf,
    /// 輸出資料夾；必須不存在或是空的。
    #[arg(long)]
    pub out: PathBuf,
    /// 未簽核的按鈕也產生，只供預覽。
    #[arg(long)]
    pub draft: bool,
}

/// 執行匯出：0 成功、1 模型或簽核錯誤、2 用法或 I/O 錯誤。
pub fn run(args: &Args) -> i32 {
    match export(args) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn export(args: &Args) -> Result<(), i32> {
    crate::export_st::check_out(&args.out)?;
    let read_error = |path: &Path, e: std::io::Error| {
        eprintln!("無法讀取 {}：{e}", path.display());
        2
    };
    let report = |diags: Vec<Diagnostic>| {
        for d in &diags {
            eprintln!("{d}");
        }
        1
    };
    let text = std::fs::read_to_string(&args.machine).map_err(|e| read_error(&args.machine, e))?;
    let catalog = crate::check::catalog_beside(&args.machine)?;
    let checked = machine_model::load_checked(&text, &catalog).map_err(report)?;
    let path = args
        .machine
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("hmi/signoff.yaml");
    // 沒有簽核檔等於沒有簽核任何按鈕。
    let signoff = match std::fs::read_to_string(&path) {
        Ok(t) => Signoff::parse(&path.display().to_string(), &t).map_err(|d| report(vec![d]))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Signoff::default(),
        Err(e) => return Err(read_error(&path, e)),
    };
    let out =
        hmi_export::export(&checked.resolved, &catalog, &signoff, args.draft).map_err(report)?;
    for d in checked.warnings.iter().chain(&out.warnings) {
        eprintln!("{d}");
    }
    crate::export_st::write_files(&args.out, out.files)
}
