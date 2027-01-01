//! `export-st` 子命令：依規格 §7 降階並寫出 ST（規格 §9.5）。產生邏輯在 `st-export`。

use std::path::{Path, PathBuf};

use st_export::dialect::OpenPlcSt;

/// `machinemodel export-st <machine.yaml> --target <目標> --out <資料夾>` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 機台設定檔（`machine.yaml` v2）。本地類型與旁檔讀自其旁邊的 `types/`。
    pub machine: PathBuf,
    /// 匯出目標。`openplc`（單一 ST 檔）與 `openplc-editor`（`OpenPLC` Editor 專案與
    /// `openplc_tcp` 模型副本）只是驗證目標；`inovance` 是匯川 H5U／Easy 的備用路徑
    /// （程式本體與供手動輸入的表格）。輸出都未經實機驗證。
    #[arg(long, value_enum)]
    pub target: Target,
    /// 輸出資料夾；必須不存在或是空的。
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Target {
    Openplc,
    OpenplcEditor,
    Inovance,
}

/// 執行匯出：0 成功、1 模型或匯出規則錯誤、2 用法或 I/O 錯誤。
pub fn run(args: &Args) -> i32 {
    match export(args) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn export(args: &Args) -> Result<(), i32> {
    check_out(&args.out)?;
    let text = std::fs::read_to_string(&args.machine).map_err(|e| {
        eprintln!("無法讀取 {}：{e}", args.machine.display());
        2
    })?;
    let catalog = crate::check::catalog_beside(&args.machine)?;
    let report = |diags: Vec<machine_model::diag::Diagnostic>| {
        for d in &diags {
            eprintln!("{d}");
        }
        1
    };
    let checked = machine_model::load_checked(&text, &catalog).map_err(report)?;
    for d in &checked.warnings {
        eprintln!("{d}");
    }
    let (files, local_types) = match args.target {
        Target::Openplc => (
            st_export::export(&checked.resolved, &catalog, &OpenPlcSt).map_err(report)?,
            Vec::new(),
        ),
        Target::OpenplcEditor => (
            st_export::openplc_editor::export(&text, &catalog, &OpenPlcSt)
                .map_err(report)?
                .files,
            local_types(&args.machine)?,
        ),
        Target::Inovance => {
            let out = st_export::inovance::export(&checked.resolved, &catalog).map_err(report)?;
            for d in &out.warnings {
                eprintln!("{d}");
            }
            (out.files, Vec::new())
        }
    };

    write_files(&args.out, files.into_iter().chain(local_types))
}

/// 寫出 `(相對路徑, 內容)`，並逐一列出檔名。
pub(crate) fn write_files(
    out: &Path,
    files: impl IntoIterator<Item = (String, String)>,
) -> Result<(), i32> {
    let write_error = |path: &Path, e: std::io::Error| {
        eprintln!("無法寫入 {}：{e}", path.display());
        2
    };
    std::fs::create_dir_all(out).map_err(|e| write_error(out, e))?;
    for (name, content) in files {
        let path = out.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| write_error(parent, e))?;
        }
        std::fs::write(&path, content).map_err(|e| write_error(&path, e))?;
        println!("{}", path.display());
    }
    Ok(())
}

/// 模型副本要在原資料夾以外載得起來，本地類型與旁檔一併複製到 `types/`。
fn local_types(machine: &Path) -> Result<Vec<(String, String)>, i32> {
    let dir = machine
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("types");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let yaml = crate::check::read_type_files(&dir)?
        .into_iter()
        .filter_map(|(path, text)| {
            let name = Path::new(&path).file_name()?.to_string_lossy().into_owned();
            Some((format!("types/{name}"), text))
        });
    let st = crate::check::read_st_files(&dir)?
        .into_iter()
        .map(|(id, text)| (format!("types/{id}.st"), text));
    Ok(yaml.chain(st).collect())
}

/// 不覆蓋既有內容：輸出路徑必須不存在或是空資料夾。
pub(crate) fn check_out(out: &Path) -> Result<(), i32> {
    let problem = match std::fs::read_dir(out) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => format!("無法使用輸出資料夾 {}：{e}", out.display()),
        Ok(mut entries) => {
            if entries.next().is_none() {
                return Ok(());
            }
            format!("輸出資料夾 {} 不是空的，不覆蓋", out.display())
        }
    };
    eprintln!("{problem}");
    Err(2)
}
