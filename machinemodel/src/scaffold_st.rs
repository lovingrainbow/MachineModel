//! `scaffold-st` 子命令：由類型檔產生空本體的 `.st` 旁檔骨架（規格 §4.3）。
//!
//! 只產生介面與 TODO 註解，不替任何類型寫邏輯（邏輯須由人撰寫或確認）。

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::st_check::{check_unit_st, lite_type};
use machine_model::types::DataType;
use machine_model::unit_type::{PinRef, UnitType};

/// `machinemodel scaffold-st <類型 id> [--types <資料夾>] --out <檔案或資料夾>` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// Unit 類型 id（標準目錄，或 `--types` 的本地類型）。
    pub type_id: String,
    /// 本地類型目錄（`*.yaml`，同 id 覆蓋標準類型）。
    #[arg(long)]
    pub types: Option<PathBuf>,
    /// 輸出檔案；若是既有資料夾（或以分隔符號結尾）則寫成 `<id>.st`。不覆蓋既有檔案。
    #[arg(long)]
    pub out: PathBuf,
}

/// 執行：0 成功、1 類型檔或 `LiteST` 型別錯誤、2 用法或 I/O 錯誤。
pub fn run(args: &Args) -> i32 {
    match scaffold(args) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(code) => code,
    }
}

fn scaffold(args: &Args) -> Result<PathBuf, i32> {
    let catalog = load_catalog(args.types.as_deref())?;
    let Some(ty) = catalog.get(&args.type_id) else {
        let known: Vec<&str> = catalog.iter().map(|t| t.id.as_str()).collect();
        eprintln!(
            "找不到 Unit 類型 `{}`（可用：{}）",
            args.type_id,
            known.join("、")
        );
        return Err(2);
    };
    let text = render(ty).map_err(|diags| report(&diags))?;
    // 產出前自我檢查（U21～U24），例如接腳名稱撞到 ST 關鍵字。
    let diags = check_unit_st(ty, &text);
    if !diags.is_empty() {
        return Err(report(&diags));
    }

    let path = target(&args.out, &ty.id);
    write_new(&path, &text)?;
    if path.file_name() != Some(std::ffi::OsStr::new(&format!("{}.st", ty.id))) {
        eprintln!("提示：旁檔要以 `{}.st` 命名才會被載入", ty.id);
    }
    Ok(path)
}

fn report(diags: &[Diagnostic]) -> i32 {
    for d in diags {
        eprintln!("{d}");
    }
    1
}

/// 只讀類型檔，不讀旁檔：既有旁檔有誤不應妨礙產生另一個類型的骨架。
fn load_catalog(types: Option<&Path>) -> Result<UnitCatalog, i32> {
    let standard = UnitCatalog::standard();
    let Some(dir) = types else {
        return Ok(standard);
    };
    let files = crate::check::read_type_files(dir)?;
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(n, t)| (n.as_str(), t.as_str()))
        .collect();
    match standard.with_local(&refs) {
        Ok((catalog, warnings)) => {
            for d in &warnings {
                eprintln!("{d}");
            }
            Ok(catalog)
        }
        Err(diags) => Err(report(&diags)),
    }
}

/// 註解內容不得換行，否則會跑出 `//` 之外。
fn one_line(text: &str) -> String {
    text.replace(|c: char| c.is_control(), " ")
}

fn comment(label: Option<&str>) -> String {
    label.map_or_else(String::new, |l| format!(" // {}", one_line(l)))
}

/// 產生骨架文字；field 腳型別沒有 `LiteST` 對應時回 `U25`。
fn render(ty: &UnitType) -> Result<String, Vec<Diagnostic>> {
    let mut out = format!(
        "// 由 machinemodel scaffold-st 產生的骨架：{} version {}（{}）\n\
         // 尚未實作：本體邏輯須由人撰寫並確認。\n\
         FUNCTION_BLOCK {}\n",
        ty.id,
        ty.version,
        one_line(&ty.title),
        ty.id
    );
    let mut errors = Vec::new();
    for (keyword, section, pins) in [
        ("VAR_INPUT", "in", &ty.field.input),
        ("VAR_OUTPUT", "out", &ty.field.output),
    ] {
        if pins.0.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{keyword}");
        for (name, pin) in &pins.0 {
            let Some(lite) = DataType::parse(&pin.ty).ok().and_then(lite_type) else {
                errors.push(Diagnostic::error(
                    "U25",
                    format!("types[{}].field.{section}[{name}]", ty.id),
                    format!("型別 `{}` 沒有 LiteST 對應型別", pin.ty),
                ));
                continue;
            };
            let _ = writeln!(out, "    {name} : {lite};{}", comment(pin.label.as_deref()));
        }
        out.push_str("END_VAR\n");
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    if !ty.ctrl.0.is_empty() || !ty.parts.0.is_empty() {
        out.push_str("VAR_IN_OUT\n");
        if !ty.ctrl.0.is_empty() {
            let _ = writeln!(out, "    ctrl : ST_{};", ty.id);
        }
        for (part, part_ty) in &ty.parts.0 {
            let _ = writeln!(out, "    {part} : ST_{part_ty};");
        }
        out.push_str("END_VAR\n");
    }

    out.push_str("\n// TODO: 撰寫本類型的控制邏輯。\n");
    if !ty.ctrl.0.is_empty() {
        out.push_str("// TODO: 處理下列 ctrl 腳（以 ctrl.<名稱> 存取）：\n");
        for name in ty.ctrl.0.keys() {
            if let Some(PinRef::Ctrl(prefix, pin)) = ty.lookup(name) {
                let label = pin.label.as_deref().or(pin.message.as_deref());
                let _ = writeln!(
                    out,
                    "//   {name} : {}{}",
                    pin.type_text(prefix).unwrap_or("?"),
                    label.map_or_else(String::new, |l| format!("（{}）", one_line(l)))
                );
            }
        }
    }
    if !ty.parts.0.is_empty() {
        out.push_str("// TODO: 協調下列 parts（父層只可寫子 ctrl 的 in 腳、讀 out 腳）：\n");
        for (part, part_ty) in &ty.parts.0 {
            let _ = writeln!(out, "//   {part} : {part_ty}");
        }
    }
    out.push_str("END_FUNCTION_BLOCK\n");
    Ok(out)
}

fn target(out: &Path, id: &str) -> PathBuf {
    let trailing = out
        .as_os_str()
        .to_string_lossy()
        .ends_with(std::path::is_separator);
    if trailing || out.is_dir() {
        out.join(format!("{id}.st"))
    } else {
        out.to_path_buf()
    }
}

/// 以 `create_new` 寫檔，既有檔案（含符號連結）一律不動。
fn write_new(path: &Path, text: &str) -> Result<(), i32> {
    let fail = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            eprintln!("{} 已存在，不覆蓋", path.display());
        } else {
            eprintln!("無法寫入 {}：{e}", path.display());
        }
        2
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| {
            eprintln!("無法建立資料夾 {}：{e}", parent.display());
            2
        })?;
    }
    std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(fail)
}
