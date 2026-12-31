//! `diff-vars` 子命令：比對 Inovance 全域變數匯出檔與機台模型。只讀檔，不寫任何檔案。
//!
//! 以位址配對，位址依 `machine-model` 的家族文法解析（匯川 `X`／`Y` 為八進位）。
//! 只需要載入安全規則（R 規則），不需要類型目錄。沒有使用 `diff_scope`。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use machine_model::address;
use machine_model::family::Family;
use machine_model::schema::{MachineModel, Plc, Tag};
use machine_model::types::DataType;

mod inovance_csv;

use inovance_csv::Row;

/// `machinemodel diff-vars <machine.yaml> --plc <csv> [--plc-id <id>]` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {
    /// 機台設定檔（`machine.yaml` v2）。
    pub machine: PathBuf,
    /// Inovance `AutoShop` 全域變數匯出檔（CSV，Big5 或 UTF-8）。
    #[arg(long)]
    pub plc: PathBuf,
    /// 要比對的 PLC id；模型只有一個 PLC 時可省略。
    #[arg(long)]
    pub plc_id: Option<String>,
}

/// 執行比對：0 沒有差異、1 有差異、2 用法或讀檔錯誤。
pub fn run(args: &Args) -> i32 {
    match compare(args) {
        Ok(true) => 1,
        Ok(false) => 0,
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("無法讀取 {}：{e}", path.display()))
}

fn load_model(path: &Path) -> Result<MachineModel, String> {
    let text = String::from_utf8(read_file(path)?)
        .map_err(|_| format!("{} 不是 UTF-8 文字", path.display()))?;
    machine_model::load(&text).map_err(|diags| {
        let lines: Vec<String> = diags.iter().map(ToString::to_string).collect();
        format!("{}\n無法載入模型 {}", lines.join("\n"), path.display())
    })
}

fn select_plc<'a>(model: &'a MachineModel, id: Option<&str>) -> Result<&'a Plc, String> {
    let plcs = &model.machine.plcs;
    let ids: Vec<&str> = plcs.iter().map(|p| p.id.as_str()).collect();
    let plc = match (id, plcs.as_slice()) {
        (Some(id), _) => plcs
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("模型沒有 PLC `{id}`（有：{}）", ids.join("、")))?,
        (None, [only]) => only,
        (None, _) => {
            return Err(format!(
                "模型有 {} 個 PLC（{}），請用 --plc-id 指定",
                plcs.len(),
                ids.join("、")
            ));
        }
    };
    if matches!(
        plc.family,
        Family::InovanceEasyTcp
            | Family::InovanceEasySerial
            | Family::InovanceH3uTcp
            | Family::InovanceH5uTcp
            | Family::InovanceAmTcp
    ) {
        Ok(plc)
    } else {
        Err(format!(
            "PLC `{}` 的家族是 `{}`；diff-vars 只支援 Inovance 的全域變數匯出檔",
            plc.id,
            plc.family.as_str()
        ))
    }
}

/// 位址配對鍵：`(類別, 編號, 位元)`。
type Key = (&'static str, u32, Option<u8>);

fn key(family: Family, text: &str) -> Result<Key, address::AddressError> {
    address::parse(family, text).map(|a| (a.class.name, a.number, a.bit))
}

/// 輸出的各段；前面都算差異。
#[derive(Default)]
struct Report {
    only_plc: Vec<String>,
    only_model: Vec<String>,
    bad_address: Vec<String>,
    unknown_type: Vec<String>,
    type_diff: Vec<String>,
    symbol_diff: Vec<String>,
    unknown_retain: Vec<String>,
    retain_diff: Vec<String>,
}

impl Report {
    fn sections(&self) -> [(&'static str, &[String]); 8] {
        [
            ("只在 PLC", &self.only_plc),
            ("只在模型", &self.only_model),
            ("無法解析的位址", &self.bad_address),
            ("未知的資料類型", &self.unknown_type),
            ("型別不同", &self.type_diff),
            ("變數名不同", &self.symbol_diff),
            ("無法辨識的掉電保持值", &self.unknown_retain),
            ("掉電保持不同", &self.retain_diff),
        ]
    }
}

fn describe_row(row: &Row) -> String {
    format!(
        "{} {} {}（第 {} 行）",
        row.address, row.name, row.ty, row.line
    )
}

fn describe_tag(tag: &Tag) -> String {
    let spare = if tag.spare == Some(true) {
        "（spare）"
    } else {
        ""
    };
    format!("{} {} {}{spare}", tag.address, tag.id, tag.ty)
}

/// 比對一組已配對的 Tag 與匯出列。模型省略 `retain` 視為不保持。
fn compare_pair(tag: &Tag, row: &Row, report: &mut Report) {
    let at = format!("{} {}", tag.address, tag.id);
    if let Some(scalar) = inovance_csv::scalar_of(&row.ty) {
        if DataType::parse(&tag.ty).ok() != DataType::parse(scalar).ok() {
            report
                .type_diff
                .push(format!("{at}：模型 {}，PLC {}（{scalar}）", tag.ty, row.ty));
        }
    }
    if let Some(symbol) = tag.symbol.as_deref() {
        if symbol != row.name {
            report
                .symbol_diff
                .push(format!("{at}：模型 {symbol}，PLC {}", row.name));
        }
    }
    if let Some(retain) = inovance_csv::retain_of(&row.retain) {
        if tag.retain.unwrap_or(false) != retain {
            let model = match tag.retain {
                Some(true) => "保持",
                Some(false) => "不保持",
                None => "未指定（視為不保持）",
            };
            report
                .retain_diff
                .push(format!("{at}：模型 {model}，PLC {}", row.retain));
        }
    }
}

/// 同一位址上的 Tag 與匯出列：先依名稱配對，其餘依順序，剩下的是單邊。
fn pair<'a>(
    tags: &[&'a Tag],
    mut rows: Vec<&'a Row>,
    report: &mut Report,
) -> Vec<(&'a Tag, &'a Row)> {
    let mut pairs = Vec::new();
    let mut unnamed = Vec::new();
    for &tag in tags {
        match rows.iter().position(|r| tag.symbol() == Some(&r.name)) {
            Some(i) => pairs.push((tag, rows.remove(i))),
            None => unnamed.push(tag),
        }
    }
    let mut rows = rows.into_iter();
    for tag in unnamed {
        match rows.next() {
            Some(row) => pairs.push((tag, row)),
            None => report.only_model.push(describe_tag(tag)),
        }
    }
    report.only_plc.extend(rows.map(describe_row));
    pairs
}

/// 回傳是否有差異。
fn compare(args: &Args) -> Result<bool, String> {
    let model = load_model(&args.machine)?;
    let plc = select_plc(&model, args.plc_id.as_deref())?;
    let rows = inovance_csv::read(&read_file(&args.plc)?)
        .map_err(|e| format!("{}：{e}", args.plc.display()))?;

    let mut report = Report::default();
    let mut unaddressed = Vec::new();
    let mut by_row: BTreeMap<Key, Vec<&Row>> = BTreeMap::new();
    for row in &rows {
        if row.address.is_empty() {
            unaddressed.push(format!("{} {}（第 {} 行）", row.name, row.ty, row.line));
            continue;
        }
        if inovance_csv::scalar_of(&row.ty).is_none() {
            report.unknown_type.push(describe_row(row));
        }
        if inovance_csv::retain_of(&row.retain).is_none() {
            report
                .unknown_retain
                .push(format!("{}：`{}`", describe_row(row), row.retain));
        }
        match key(plc.family, &row.address) {
            Ok(k) => by_row.entry(k).or_default().push(row),
            Err(e) => report
                .bad_address
                .push(format!("{}：{e}", describe_row(row))),
        }
    }

    let prefix = format!("{}.", plc.id);
    let mut by_tag: BTreeMap<Key, Vec<&Tag>> = BTreeMap::new();
    let mut tag_count = 0;
    for tag in model.tags.iter().filter(|t| t.id.starts_with(&prefix)) {
        tag_count += 1;
        // 載入安全規則（R18）已保證模型位址可解析。
        let k = key(plc.family, &tag.address).map_err(|e| format!("tags[{}]：{e}", tag.id))?;
        by_tag.entry(k).or_default().push(tag);
    }

    let keys: BTreeSet<Key> = by_tag.keys().chain(by_row.keys()).copied().collect();
    for k in keys {
        let tags = by_tag.remove(&k).unwrap_or_default();
        let rows = by_row.remove(&k).unwrap_or_default();
        for (tag, row) in pair(&tags, rows, &mut report) {
            compare_pair(tag, row, &mut report);
        }
    }

    println!(
        "比對 {}（{}）：PLC 匯出 {} 列，模型 {tag_count} 個 Tag",
        plc.id,
        plc.family.as_str(),
        rows.len()
    );
    let mut total = 0;
    for (title, items) in report.sections() {
        total += items.len();
        print_section(title, items);
    }
    print_section(
        "沒有軟元件位址的 PLC 變數（未比對，不計差異）",
        &unaddressed,
    );
    if total == 0 {
        println!("沒有差異");
    } else {
        println!("共 {total} 項差異");
    }
    Ok(total > 0)
}

fn print_section(title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    println!("{title}（{}）：", items.len());
    for item in items {
        println!("  {item}");
    }
}
