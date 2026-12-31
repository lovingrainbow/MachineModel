//! 匯川 H5U／Easy（`AutoShop`）的備用匯出路徑。**全部輸出未經實機驗證。**
//!
//! `AutoShop` 的 `LiteST` 只有程式本體；FB 介面、區域變數、結構、全域變數都在 IDE 表格宣告
//! （編程手冊 V4.12.0.0 §7.3、§7.11、§8.1）。匯入格式未知（規格 §11 #21），因此這裡輸出的
//! 表格是**供人手動輸入**的對照表，不是匯入檔。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::family::Family;
use machine_model::resolve::{ResolvedModel, ResolvedTag};
use machine_model::types::{DataType, ScalarType};

use crate::dialect::{Arg, Dialect, OpenPlcSt};
use crate::plan::{self, EXPORT, ExportPlan, Section, Statement};
use crate::writers::{self, csv_field};

/// 單一 `LiteST` 程式的行數上限（手冊 §8.1.1）。
const MAX_LINES: usize = 1000;
/// FB／FC 巢狀上限（手冊 §8.1.5）。
const MAX_DEPTH: usize = 8;
/// `STRING` 變數最長 256 位元組，含結尾字元（手冊 §7.3.7）。
const MAX_STRING: u16 = 255;

/// `LiteST` 方言。
#[derive(Debug, Clone, Copy, Default)]
pub struct InovanceLiteSt;

impl Dialect for InovanceLiteSt {
    fn identifier(&self, tag_id: &str) -> String {
        OpenPlcSt.identifier(tag_id)
    }

    fn type_name(&self, ty: DataType) -> Option<String> {
        match ty.scalar {
            // 表格要填長度，所以名稱帶 `[n]`。
            ScalarType::Text(len) if !ty.array => {
                (len <= MAX_STRING).then(|| format!("STRING[{len}]"))
            }
            _ => OpenPlcSt.type_name(ty),
        }
    }

    fn assign(&self, target: &str, source: &str) -> String {
        OpenPlcSt.assign(target, source)
    }

    fn call(&self, instance: &str, args: &[Arg]) -> String {
        OpenPlcSt.call(instance, args)
    }

    fn max_body_lines(&self) -> usize {
        MAX_LINES
    }

    fn max_fb_depth(&self) -> usize {
        MAX_DEPTH
    }
}

/// 匯出結果：`(路徑, 內容)` 與不擋匯出的警示。
#[derive(Debug, Clone)]
pub struct Export {
    pub files: Vec<(String, String)>,
    pub warnings: Vec<Diagnostic>,
}

// ---- 旁檔 ----

/// 一個詞在原文中的位元組範圍；略過註解，字串字面值算一個詞。
fn words(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let is_word = |c: char| c == '_' || c.is_alphanumeric() || c == '#';
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        if rest.starts_with("(*") {
            let mut depth = 0;
            while i < text.len() {
                if bytes[i..].starts_with(b"(*") {
                    depth += 1;
                    i += 2;
                } else if bytes[i..].starts_with(b"*)") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
        } else if c.is_whitespace() {
            i += c.len_utf8();
        } else {
            let len = if c == '\'' {
                // `$'` 是跳脫的引號。
                let mut end = 1;
                while end < rest.len() && rest.as_bytes()[end] != b'\'' {
                    end += if rest.as_bytes()[end] == b'$' { 2 } else { 1 };
                }
                (end + 1).min(rest.len())
            } else if is_word(c) {
                rest.find(|c| !is_word(c)).unwrap_or(rest.len())
            } else if rest.starts_with(":=") {
                2
            } else {
                c.len_utf8()
            };
            out.push((i, i + len));
            i += len;
        }
    }
    out
}

struct Local {
    /// `VAR`、`VAR_INPUT`、`VAR_OUTPUT`、`VAR_IN_OUT`。
    section: String,
    retain: bool,
    constant: bool,
    name: String,
    ty: String,
    initial: String,
}

/// 旁檔拆成宣告與本體。前提：已通過 U21～U24。
struct Sidecar {
    decls: Vec<Local>,
    body: String,
}

fn split_sidecar(source: &str) -> Sidecar {
    let w = words(source);
    let text = |i: usize| w.get(i).map_or("", |&(a, b)| &source[a..b]);
    let is = |i: usize, kw: &str| text(i).eq_ignore_ascii_case(kw);

    let mut i = 0;
    while i < w.len() && !is(i, "FUNCTION_BLOCK") {
        i += 1;
    }
    // 本體起點：FB 名稱之後，或最後一個 `END_VAR` 之後。
    let mut start = w.get(i + 1).map_or(0, |&(_, b)| b);
    i += 2;
    let mut decls = Vec::new();
    while ["VAR", "VAR_INPUT", "VAR_OUTPUT", "VAR_IN_OUT"]
        .iter()
        .any(|kw| is(i, kw))
    {
        let section = text(i).to_ascii_uppercase();
        i += 1;
        let (mut retain, mut constant) = (false, false);
        loop {
            if is(i, "RETAIN") || is(i, "PERSISTENT") {
                retain = true;
            } else if is(i, "CONSTANT") {
                constant = true;
            } else {
                break;
            }
            i += 1;
        }
        while i < w.len() && !is(i, "END_VAR") {
            let first = i;
            let (mut colon, mut assign, mut depth) = (None, None, 0_i32);
            while i < w.len() && !(depth == 0 && (is(i, ";") || is(i, "END_VAR"))) {
                match text(i) {
                    "[" | "(" => depth += 1,
                    "]" | ")" => depth -= 1,
                    ":" if colon.is_none() => colon = Some(i),
                    ":=" if assign.is_none() => assign = Some(i),
                    _ => {}
                }
                i += 1;
            }
            let end = i;
            if is(i, ";") {
                i += 1;
            }
            let Some(colon) = colon else { continue };
            let slice = |from: usize, to: usize| {
                if from >= to {
                    return String::new();
                }
                let raw = &source[w[from].0..w[to - 1].1];
                raw.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            let ty = slice(colon + 1, assign.unwrap_or(end));
            let initial = assign.map_or_else(String::new, |a| {
                // 初始值原文照抄（字串內的空白不可併掉）。
                if a + 1 < end {
                    source[w[a + 1].0..w[end - 1].1].to_owned()
                } else {
                    String::new()
                }
            });
            for n in (first..colon).filter(|&n| !is(n, ",")) {
                decls.push(Local {
                    section: section.clone(),
                    retain,
                    constant,
                    name: text(n).to_owned(),
                    ty: ty.clone(),
                    initial: initial.clone(),
                });
            }
        }
        start = w.get(i).map_or(source.len(), |&(_, b)| b);
        i += 1;
    }
    let end = (i..w.len())
        .find(|&n| is(n, "END_FUNCTION_BLOCK"))
        .map_or(source.len(), |n| w[n].0);

    // 只去掉宣告區留下的空行；其餘原文照抄。
    let mut body = &source[start..end.max(start)];
    while let Some((line, rest)) = body.split_once('\n') {
        if !line.trim().is_empty() {
            break;
        }
        body = rest;
    }
    let body = body.trim_end();
    let body = if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n")
    };
    Sidecar { decls, body }
}

// ---- 檢查 ----

/// 手冊 §7.3 的變數型別。
const BASIC_TYPES: [&str; 7] = ["BOOL", "INT", "DINT", "REAL", "BYTE", "IP", "STRING"];
/// 指令表列出的定時器與邊緣偵測。
const LISTED_INSTANCES: [&str; 6] = ["TPR", "TONR", "TOFR", "TACR", "R_TRIG", "F_TRIG"];
/// IEC 定時器：`.st` 旁檔（與 `OpenPLC`）使用，手冊沒有列出。
const UNLISTED_TIMERS: [&str; 3] = ["TON", "TOF", "TP"];

fn is_any(list: &[&str], name: &str) -> bool {
    list.iter().any(|x| x.eq_ignore_ascii_case(name))
}

/// `STRING` 或 `STRING[n]`（n 在上限內）與其他基本型別。
fn is_basic(ty: &str) -> bool {
    let compact: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
    let upper = compact.to_ascii_uppercase();
    if let Some(len) = upper
        .strip_prefix("STRING")
        .and_then(|r| r.strip_prefix(['[', '(']))
    {
        return len
            .trim_end_matches([']', ')'])
            .parse::<u16>()
            .is_ok_and(|n| n <= MAX_STRING);
    }
    is_any(&BASIC_TYPES, &upper)
}

/// `ARRAY[..] OF T` 的元素型別；不是陣列就原樣回傳。
fn element_type(ty: &str) -> &str {
    let upper = ty.to_ascii_uppercase();
    match (upper.starts_with("ARRAY"), upper.rfind(" OF ")) {
        (true, Some(at)) => ty[at + 4..].trim(),
        _ => ty,
    }
}

/// 變數命名規則（手冊 §7.3.2）。
fn name_problem(name: &str) -> Option<&'static str> {
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Some("只能用英文字母、數字、底線，且以字母開頭");
    }
    let upper = name.to_ascii_uppercase();
    let letters = upper.trim_end_matches(|c: char| c.is_ascii_digit());
    if letters.len() < upper.len()
        && [
            "X", "Y", "M", "S", "B", "D", "R", "W", "SM", "SD", "K", "H", "E", "L",
        ]
        .contains(&letters)
    {
        return Some("與軟元件或常數同名");
    }
    let reserved = ["ARRAY", "TRUE", "FALSE", "ON", "OFF", "NULL"];
    (is_any(&reserved, name) || is_any(&BASIC_TYPES, name)).then_some("是保留字")
}

fn check_names(
    plan: &ExportPlan,
    sidecars: &BTreeMap<&str, Sidecar>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    names.extend(plan.globals.iter().map(|g| g.symbol.as_str()));
    names.extend(plan.instances.iter().map(|i| i.name.as_str()));
    names.extend(plan.struct_vars.iter().map(|v| v.name.as_str()));
    for s in &plan.structs {
        names.insert(&s.name);
        names.extend(s.members.iter().map(|m| m.name.as_str()));
    }
    names.extend(plan.blocks.iter().map(|b| b.type_id.as_str()));
    for s in sidecars.values() {
        names.extend(s.decls.iter().map(|d| d.name.as_str()));
    }
    for name in names {
        if let Some(problem) = name_problem(name) {
            errors.push(Diagnostic::error(
                EXPORT,
                name,
                format!("識別字不符合 AutoShop 命名規則：{problem}"),
            ));
        }
    }
}

/// 區域變數型別（U25）與它引用的專案 FB。
fn check_locals(
    plan: &ExportPlan,
    sidecars: &BTreeMap<&str, Sidecar>,
    errors: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) {
    for (id, sidecar) in sidecars {
        let location = format!("types[{id}].st");
        for d in &sidecar.decls {
            if d.constant {
                errors.push(Diagnostic::error(
                    EXPORT,
                    location.as_str(),
                    format!(
                        "`{}` 宣告為 CONSTANT，AutoShop 的 FB 變數表沒有對應",
                        d.name
                    ),
                ));
            }
            if d.section != "VAR" {
                continue;
            }
            let ty = element_type(&d.ty);
            if is_basic(ty)
                || is_any(&LISTED_INSTANCES, ty)
                || plan.blocks.iter().any(|b| b.type_id == ty)
                || plan.structs.iter().any(|s| s.name == ty)
            {
                continue;
            }
            if is_any(&UNLISTED_TIMERS, ty) {
                warnings.push(Diagnostic::warning(
                    EXPORT,
                    location.as_str(),
                    format!(
                        "`{}` 是 {ty}；手冊只列出 TPR／TONR／TOFR／TACR，{ty} 能否編譯與語意未確認",
                        d.name
                    ),
                ));
            } else {
                errors.push(Diagnostic::error(
                    "U25",
                    location.as_str(),
                    format!(
                        "區域變數 `{}` 的型別 `{}` 沒有對應的 LiteST 型別，也不是本次匯出的 FB",
                        d.name, d.ty
                    ),
                ));
            }
        }
    }
}

/// `id` 這個 FB 以下（含自己）的巢狀層數；超過上限就停止往下走。
fn depth(id: &str, sidecars: &BTreeMap<&str, Sidecar>, level: usize) -> usize {
    let Some(sidecar) = sidecars.get(id) else {
        return level;
    };
    if level > MAX_DEPTH {
        return level;
    }
    sidecar
        .decls
        .iter()
        .filter(|d| d.section == "VAR")
        .map(|d| element_type(&d.ty))
        .filter(|ty| sidecars.contains_key(ty))
        .map(|ty| depth(ty, sidecars, level + 1))
        .max()
        .unwrap_or(level)
}

fn check_body(id: &str, body: &str, warnings: &mut Vec<Diagnostic>) {
    let mut found = BTreeSet::new();
    for (a, b) in words(body) {
        let word = body[a..b].to_ascii_uppercase();
        if word.ends_with("_TO_TIME") || word.starts_with("T#") {
            found.insert(word);
        }
    }
    for word in found {
        warnings.push(Diagnostic::warning(
            EXPORT,
            format!("types[{id}].st"),
            format!(
                "本體使用 `{word}`；手冊未列出（手冊定時器的 PT 是 ms 數值），需人工改寫或確認"
            ),
        ));
    }
}

/// 單一 `LiteST` 程式的行數上限，含檔頭註解。
fn check_lines(path: &str, body: &str, errors: &mut Vec<Diagnostic>) {
    let lines = body.lines().count();
    if lines > MAX_LINES {
        errors.push(Diagnostic::error(
            EXPORT,
            path,
            format!("{lines} 行，超過單一 LiteST 程式上限 {MAX_LINES}"),
        ));
    }
}

/// 只支援單一 H5U／Easy PLC：一個 `AutoShop` 專案只對應一台。
fn check_plc(resolved: &ResolvedModel, plan: &ExportPlan, errors: &mut Vec<Diagnostic>) {
    let used: BTreeSet<&str> = plan
        .globals
        .iter()
        .filter_map(|g| Some(g.tag_id.split_once('.')?.0))
        .collect();
    let mut count = 0;
    for plc in &resolved.plcs {
        if !used.is_empty() && !used.contains(plc.id.as_str()) {
            continue;
        }
        count += 1;
        if !matches!(
            plc.family,
            Family::InovanceEasyTcp | Family::InovanceEasySerial | Family::InovanceH5uTcp
        ) {
            let family = plc.family;
            errors.push(Diagnostic::error(
                EXPORT,
                format!("plcs[{}]", plc.id),
                format!(
                    "家族 `{family:?}`（{}）不是 H5U／Easy，無法匯出",
                    family_name(family)
                ),
            ));
        }
    }
    if count > 1 {
        errors.push(Diagnostic::error(
            EXPORT,
            "plcs",
            "綁定的 Tag 分屬多台 PLC；一個 AutoShop 專案只能對應一台",
        ));
    }
}

fn family_name(family: Family) -> String {
    serde_yaml_ng::to_string(&family)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// 位址所在區域是否掉電保持（手冊 §7.2；綁定位址的變數隨元件決定，§7.4.2）。
fn retentive(address: &str) -> Option<bool> {
    let digits = address.find(|c: char| c.is_ascii_digit())?;
    let index: u32 = address[digits..].parse().ok()?;
    match address[..digits].to_ascii_uppercase().as_str() {
        "M" | "S" | "B" | "D" | "R" | "W" => Some(index >= 1000),
        "X" | "Y" => Some(false),
        _ => None,
    }
}

fn check_addresses(plan: &ExportPlan, resolved: &ResolvedModel, warnings: &mut Vec<Diagnostic>) {
    for g in &plan.globals {
        let location = format!("tags[{}]", g.tag_id);
        let tag = resolved.tags.iter().find(|t| t.id == g.tag_id);
        if let (Some(want), Some(area)) = (tag.and_then(|t| t.retain), retentive(&g.address)) {
            if want != area {
                let yes = |v| if v { "掉電保持" } else { "掉電不保持" };
                warnings.push(Diagnostic::warning(
                    EXPORT,
                    location.as_str(),
                    format!(
                        "模型要求{}，但位址 {} 屬{}區；AutoShop 依位址決定，請修改位址",
                        yes(want),
                        g.address,
                        yes(area)
                    ),
                ));
            }
        }
        if g.address.eq_ignore_ascii_case("M0") {
            warnings.push(Diagnostic::warning(
                EXPORT,
                location,
                "位址 M0：手冊 §7.2.1 寫一般程式只可使用 M1～M7999，請確認",
            ));
        }
    }
}

// ---- 表格 ----

struct Table {
    file: &'static str,
    title: &'static str,
    columns: &'static [&'static str],
    rows: Vec<Vec<String>>,
}

const CSV_NOTE: &str = "# 未經實機驗證。供人工對照輸入，不是 AutoShop 匯入格式。";

impl Table {
    fn csv(&self) -> (String, String) {
        // BOM：讓試算表軟體以 UTF-8 開啟中文。
        let mut out = format!("\u{feff}{CSV_NOTE}\n{}\n", self.columns.join(","));
        for row in &self.rows {
            let row: Vec<String> = row.iter().map(|v| csv_field(v)).collect();
            let _ = writeln!(out, "{}", row.join(","));
        }
        (format!("tables/{}", self.file), out)
    }

    fn markdown(&self, out: &mut String) {
        let cell = |v: &str| v.replace('|', "\\|").replace('\n', " ");
        let _ = writeln!(out, "\n## {}\n", self.title);
        if self.rows.is_empty() {
            out.push_str("（無）\n");
            return;
        }
        let _ = writeln!(out, "| {} |", self.columns.join(" | "));
        let _ = writeln!(out, "|{}", "---|".repeat(self.columns.len()));
        for row in &self.rows {
            let row: Vec<String> = row.iter().map(|v| cell(v)).collect();
            let _ = writeln!(out, "| {} |", row.join(" | "));
        }
    }
}

fn yes_no(value: bool) -> String {
    if value { "是" } else { "否" }.to_owned()
}

fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.map(str::to_owned).to_vec()
}

fn tables(
    plan: &ExportPlan,
    resolved: &ResolvedModel,
    sidecars: &BTreeMap<&str, Sidecar>,
) -> [Table; 5] {
    let structs = plan
        .structs
        .iter()
        .flat_map(|s| s.members.iter().map(|m| row([&s.name, &m.name, &m.ty])))
        .collect();

    let tags: BTreeMap<&str, &ResolvedTag> =
        resolved.tags.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut globals: Vec<Vec<String>> = plan
        .globals
        .iter()
        .map(|g| {
            let label = tags.get(g.tag_id.as_str()).and_then(|t| t.label.as_deref());
            let retain = retentive(&g.address).unwrap_or(g.retain);
            let comment = match label {
                Some(label) => format!("{label}（{}）", g.tag_id),
                None => g.tag_id.clone(),
            };
            row([
                &g.symbol,
                &g.ty,
                &g.address,
                g.initial.as_deref().unwrap_or_default(),
                &yes_no(retain),
                &comment,
            ])
        })
        .collect();
    globals.extend(
        plan.struct_vars
            .iter()
            .map(|v| row([&v.name, &v.struct_name, "", "", "否", ""])),
    );

    let mut initials = Vec::new();
    for v in &plan.struct_vars {
        for s in plan.structs.iter().filter(|s| s.name == v.struct_name) {
            for m in &s.members {
                if let Some(initial) = &m.initial {
                    initials.push(row([&v.name, &m.name, initial]));
                }
            }
        }
    }

    let instances = plan
        .instances
        .iter()
        .map(|i| row([&i.name, &i.type_id]))
        .collect();

    let mut interfaces = Vec::new();
    for block in &plan.blocks {
        let decls = &sidecars[block.type_id.as_str()].decls;
        for pin in &block.interface {
            let section = match pin.section {
                Section::Input => "IN",
                Section::Output => "OUT",
                Section::InOut => "INOUT",
            };
            let decl = decls.iter().find(|d| d.name == pin.name);
            interfaces.push(row([
                &block.type_id,
                section,
                &pin.name,
                &pin.ty,
                decl.map_or("", |d| &d.initial),
                &yes_no(decl.is_some_and(|d| d.retain)),
            ]));
        }
        for d in decls.iter().filter(|d| d.section == "VAR") {
            interfaces.push(row([
                &block.type_id,
                "VAR",
                &d.name,
                &d.ty,
                &d.initial,
                &yes_no(d.retain),
            ]));
        }
    }

    [
        Table {
            file: "structs.csv",
            title: "結構（全域變數 > 結構）",
            columns: &["結構名稱", "成員名稱", "資料型別"],
            rows: structs,
        },
        Table {
            file: "global_variables.csv",
            title: "全域變數表",
            columns: &["變數名稱", "資料型別", "位址", "初始值", "掉電保持", "註解"],
            rows: globals,
        },
        Table {
            file: "struct_initial_values.csv",
            title: "結構變數的成員初始值",
            columns: &["變數名稱", "成員名稱", "初始值"],
            rows: initials,
        },
        Table {
            file: "fb_instances.csv",
            title: "功能塊實例表",
            columns: &["實例名稱", "功能塊"],
            rows: instances,
        },
        Table {
            file: "fb_interfaces.csv",
            title: "功能塊的介面與區域變數",
            columns: &["功能塊", "類別", "名稱", "資料型別", "初始值", "掉電保持"],
            rows: interfaces,
        },
    ]
}

// ---- 文件 ----

fn summary(plan: &ExportPlan) -> String {
    let versions: Vec<String> = plan
        .type_versions
        .iter()
        .map(|(id, v)| format!("{id} {v}"))
        .collect();
    format!(
        "來源指紋：{}\n類型版本：{}\n實機驗證：未做（未經實機驗證）",
        plan.source_hash,
        versions.join("、")
    )
}

fn main_body(plan: &ExportPlan, dialect: &dyn Dialect) -> String {
    let mut out = dialect.comment(&format!(
        "由 machinemodel export-st 產生（MAIN 本體）。\n{}",
        summary(plan)
    ));
    out.push('\n');
    for s in &plan.statements {
        let line = match s {
            Statement::Assign { target, source } => dialect.assign(target, source),
            Statement::Call { instance, args } => dialect.call(instance, args),
        };
        let _ = writeln!(out, "{line}");
    }
    out
}

fn readme(plan: &ExportPlan, warnings: &[Diagnostic]) -> String {
    let mut out = format!(
        "# Inovance H5U／Easy 匯出（備用路徑，未經實機驗證）\n\n```\n{}\n```\n\n\
         本資料夾**不能匯入 AutoShop**；請依表格在 IDE 內手動建立，再貼上程式本體。\n\n\
         ## 檔案\n\n\
         - `對照表.md`：以下表格的合併版，照章節順序輸入。\n\
         - `tables/*.csv`：同一內容的 CSV（第一行是說明，不是欄位列）。\n\
         - `fb/<類型>.body.st`：FB 的程式本體（旁檔去掉宣告區）。\n\
         - `main.st`：MAIN 程式本體。\n\
         - `symbols.csv`：IDE 變數名與 Tag id 的對照。\n\n\
         ## 建議輸入順序\n\n\
         1. 結構。\n\
         2. 建立各功能塊（語言選 LiteST），輸入介面與區域變數，貼上本體；\
         有巢狀時先建內層。\n\
         3. 全域變數表（含位址），再填結構變數的成員初始值。\n\
         4. 功能塊實例表。\n\
         5. 貼上 MAIN 本體，編譯。\n\n\
         ## 未驗證事項\n\n\
         - 表格欄位：依編程手冊 V4.12.0.0 的畫面說明整理，未對照實際 AutoShop；\
         「公開」欄未列出（結構變數須為 Private）。\n\
         - 匯入方式：AutoShop 的 CSV 匯入匯出格式未知（規格 §11 #21）。\n\
         - 定時器：旁檔使用的 `TON`、`INT_TO_TIME`、`TIME` 未見於手冊；手冊列的是 \
         `TONR`／`TOFR`／`TPR`／`TACR`，`PT` 以 ms 表示。`.body.st` 沒有改寫。\n\
         - 掉電保持：由綁定位址決定（M／S／B／D／R／W 的 1000 起為保持區）；\
         手冊另註明初始值只在不保持時有效。\n\
         - `STRING` 長度與中文編碼、字串初始值的跳脫寫法。\n\
         - 識別字長度上限：手冊 §7.3.2 命名規則未載明，未檢查。\n\
         - `INOUT` 是複製進出（小型 PLC）：HMI 在掃描週期中改結構變數，下次呼叫才進入 FB。\n\
         - 版本需求：LiteST 需 H5U 韌體 V5.14.0.0／Easy V5.67.0.0、AutoShop V4.8.1.0 以上。\n\
         - 程式行為：沒有在任何匯川 PLC 或模擬器上執行過。\n\n\
         ## 本次匯出的警示\n\n",
        summary(plan)
    );
    if warnings.is_empty() {
        out.push_str("（無）\n");
    }
    for w in warnings {
        let _ = writeln!(out, "- {w}");
    }
    out
}

/// 降階並寫出 Inovance 的本體、表格與說明。
///
/// `resolved` 必須來自通過 `machine_model::load_checked` 的模型，且使用同一份 `catalog`。
pub fn export(resolved: &ResolvedModel, catalog: &UnitCatalog) -> Result<Export, Vec<Diagnostic>> {
    let dialect = InovanceLiteSt;
    let plan = plan::build(resolved, catalog, &dialect)?;
    let sidecars: BTreeMap<&str, Sidecar> = plan
        .blocks
        .iter()
        .map(|b| (b.type_id.as_str(), split_sidecar(&b.source)))
        .collect();

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    check_plc(resolved, &plan, &mut errors);
    check_names(&plan, &sidecars, &mut errors);
    check_locals(&plan, &sidecars, &mut errors, &mut warnings);
    check_addresses(&plan, resolved, &mut warnings);

    let main = main_body(&plan, &dialect);
    let mut bodies = vec![("main.st".to_owned(), main)];
    for (id, sidecar) in &sidecars {
        check_body(id, &sidecar.body, &mut warnings);
        // MAIN 呼叫 FB 是第 1 層。
        let levels = depth(id, &sidecars, 1);
        if levels > MAX_DEPTH {
            errors.push(Diagnostic::error(
                EXPORT,
                format!("types[{id}].st"),
                format!("FB 巢狀超過上限 {MAX_DEPTH} 層"),
            ));
        }
        bodies.push((format!("fb/{id}.body.st"), sidecar.body.clone()));
    }
    for (path, body) in &bodies {
        check_lines(path, body, &mut errors);
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let tables = tables(&plan, resolved, &sidecars);
    let mut guide = format!(
        "# 變數與表格對照表（未經實機驗證）\n\n供在 AutoShop 手動輸入，不是匯入檔。\n\n```\n{}\n```\n",
        summary(&plan)
    );
    for table in &tables {
        table.markdown(&mut guide);
    }

    let mut files = vec![("README.md".to_owned(), readme(&plan, &warnings))];
    files.append(&mut bodies);
    files.extend(tables.iter().map(Table::csv));
    files.push(("對照表.md".to_owned(), guide));
    files.push(("symbols.csv".to_owned(), writers::symbols(&plan)));
    Ok(Export { files, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_than_1000_lines_is_an_error() {
        let mut errors = Vec::new();
        check_lines("main.st", &"a := a;\n".repeat(MAX_LINES), &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        check_lines("main.st", &"a := a;\n".repeat(MAX_LINES + 1), &mut errors);
        assert!(errors[0].to_string().contains("1001 行"), "{errors:?}");
    }
}
