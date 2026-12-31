//! `intake` 子命令：需求表與裝置清單的檢查（INT1～INT7）與起草（格式 §3）。
//!
//! 起草只呼叫使用者指定的外部程式（不經 shell），本工具沒有任何連網程式碼。

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use machine_model::diag::{Diagnostic, Severity};

use crate::check;

/// `machinemodel intake` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// 檢查 `<DIR>/intake/` 的需求表與裝置清單。
    Check {
        /// 機台資料夾（本地類型讀 `<DIR>/types/`）。
        dir: PathBuf,
        /// 出貨關卡：未回覆的追問（INT3）視為錯誤。
        #[arg(long)]
        strict: bool,
    },
    /// 呼叫外部程式起草需求表，寫到 `intake/requirements.draft.yaml`。
    Draft(DraftArgs),
}

#[derive(Debug, clap::Args)]
struct DraftArgs {
    /// 會議紀錄或逐字稿（UTF-8）。
    #[arg(long)]
    input: PathBuf,
    /// 起草程式：stdin 收請求 JSON，stdout 回需求表 JSON。
    #[arg(long)]
    executor: PathBuf,
    /// 傳給起草程式的引數，可重複。
    #[arg(long = "executor-arg", allow_hyphen_values = true)]
    executor_args: Vec<std::ffi::OsString>,
    /// 機台資料夾。
    #[arg(long)]
    out: PathBuf,
}

/// 執行：0 通過、1 規則錯誤、2 用法或 I/O 錯誤。
pub fn run(args: &Args) -> i32 {
    let result = match &args.action {
        Action::Check { dir, strict } => run_check(dir, *strict),
        Action::Draft(args) => run_draft(args),
    };
    result.err().unwrap_or(0)
}

fn run_check(dir: &Path, strict: bool) -> Result<(), i32> {
    let folder = dir.join("intake");
    let text = read(&folder.join("requirements.yaml"))?;
    let requirements = intake::parse_requirements(&text).map_err(|d| report(&d))?;
    let devices_path = folder.join("devices.yaml");
    let devices = match devices_path.try_exists() {
        Ok(false) => None,
        _ => Some(intake::parse_devices(&read(&devices_path)?).map_err(|d| report(&d))?),
    };
    let catalog = check::catalog_beside(&dir.join("machine.yaml"))?;
    let diags = intake::check(&requirements, devices.as_ref(), &catalog, strict);
    report(&diags);
    if diags.iter().any(|d| d.severity == Severity::Error) {
        return Err(1);
    }
    println!("通過：{}", folder.display());
    Ok(())
}

fn run_draft(args: &DraftArgs) -> Result<(), i32> {
    let folder = args.out.join("intake");
    let path = folder.join("requirements.draft.yaml");
    // 先擋掉，避免白跑起草程式；寫檔時的 `create_new` 才是最後保證。
    if path.symlink_metadata().is_ok() {
        eprintln!("{} 已存在，不覆蓋", path.display());
        return Err(2);
    }
    let input = read(&args.input)?;
    let request = intake::draft_request(input.trim_start_matches('\u{feff}'));
    let output = execute(args, request)?;
    let yaml = intake::parse_draft(&output).map_err(|d| report(&d))?;
    write_new(&folder, &path, &yaml).map_err(|e| {
        eprintln!("無法寫入 {}：{e}", path.display());
        2
    })?;
    println!("已寫入草稿 {}（請逐項確認）", path.display());
    Ok(())
}

/// 執行起草程式，回傳其 stdout；啟動失敗、非 0 結束或非 UTF-8 回 `Err(2)`。
fn execute(args: &DraftArgs, request: String) -> Result<String, i32> {
    let fail = |message: String| {
        eprintln!("起草程式 {}：{message}", args.executor.display());
        2
    };
    let mut child = Command::new(&args.executor)
        .args(&args.executor_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| fail(format!("無法執行：{e}")))?;
    let stdin = child.stdin.take();
    // 另開執行緒寫入，避免雙方都卡在已滿的管線。
    let writer = std::thread::spawn(move || {
        stdin.map_or(Ok(()), |mut pipe| pipe.write_all(request.as_bytes()))
    });
    let out = child
        .wait_with_output()
        .map_err(|e| fail(format!("執行失敗：{e}")))?;
    if !out.status.success() {
        return Err(fail(format!("執行失敗（{}）", out.status)));
    }
    match writer.join() {
        Ok(Ok(())) => {}
        // 程式沒讀完 stdin 就正常結束，以它的輸出為準。
        Ok(Err(e)) if e.kind() == ErrorKind::BrokenPipe => {}
        _ => return Err(fail("無法寫入 stdin".to_owned())),
    }
    String::from_utf8(out.stdout).map_err(|_| fail("輸出不是 UTF-8".to_owned()))
}

/// 只建立新檔；寫到一半失敗時移除。
fn write_new(folder: &Path, path: &Path, content: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(content.as_bytes()).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

fn read(path: &Path) -> Result<String, i32> {
    std::fs::read_to_string(path).map_err(|e| {
        eprintln!("無法讀取 {}：{e}", path.display());
        2
    })
}

/// 印出診斷，回傳規則錯誤的退出碼。
fn report(diags: &[Diagnostic]) -> i32 {
    for d in diags {
        eprintln!("{d}");
    }
    1
}
