//! `OpenPLC` Editor v4 專案寫出器（Plan 4 階段 B2）。
//!
//! 由原模型產生 `openplc_tcp` 副本（配置 `%` 位址），再對副本降階，輸出 Editor 專案。
//! 專案格式依 Editor v4.4.1 原始碼推得，**未經 Editor 或 Runtime 實際開啟驗證**。
//!
//! 位址配置（決定性，依 `tags` 順序，所有 PLC 共用同一組游標，因為只有一台 runtime）：
//! bool 的實體輸出放 `%QX`，其餘 bool（含模擬的現場輸入）放 `%MX`，因為 `%IX`／`%IW` 經
//! Modbus 唯讀；16 位元整數的實體輸出放 `%QW`，否則 `%MW`；字串是 `%MW` 字組陣列；
//! 32／64 位元放 `%MD`／`%ML`。
//!
//! 每個 Tag 都宣告定位全域變數（沒有定位變數的位址在 runtime 沒有儲存區）。陣列與字串
//! 逐元素宣告；**綁到 ST 接腳的字串無法放進字組位址，匯出失敗**。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::family::Family;
use machine_model::resolve::{ResolvedModel, ResolvedTag};
use machine_model::schema::{MachineModel, Scalar};
use machine_model::types::{DataType, ScalarType};
use plc_common::{
    OPENPLC_MD_COUNT, OPENPLC_ML_COUNT, OPENPLC_MW_COUNT, OPENPLC_MX_BITS, OPENPLC_QW_COUNT,
    OPENPLC_QX_BITS,
};

use crate::dialect::Dialect;
use crate::plan::{self, EXPORT, ExportPlan, StructDef};
use crate::writers;

/// Editor 專案裡的程式名稱。
const PROGRAM: &str = "main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorExport {
    /// `(相對路徑, 內容)`：`machine.openplc.yaml`、`project/…`、`symbols.csv`。
    pub files: Vec<(String, String)>,
    /// 原模型的非錯誤診斷。
    pub warnings: Vec<Diagnostic>,
}

/// 一個定位全域變數。
struct Located {
    name: String,
    ty: String,
    location: String,
    tag_id: String,
    initial: Option<String>,
    retain: bool,
}

/// 匯出 Editor 專案。`machine` 是原始 `machine.yaml` 文字（不會被修改）。
///
/// 呼叫端還須把本地 `types/` 複製到副本旁邊，副本才載得起來。
pub fn export(
    machine: &str,
    catalog: &UnitCatalog,
    dialect: &dyn Dialect,
) -> Result<EditorExport, Vec<Diagnostic>> {
    let original = machine_model::load_checked(machine, catalog)?;
    let model = machine_model::parse(machine).map_err(|d| vec![d])?;
    let copy = allocate(model, &original.resolved, catalog)?;
    let yaml = serde_yaml_ng::to_string(&copy).map_err(|e| {
        vec![Diagnostic::error(
            EXPORT,
            "machine.openplc.yaml",
            e.to_string(),
        )]
    })?;
    let yaml = format!(
        "# 由 machinemodel export-st 產生，請勿手改。僅供 OpenPLC 驗證；位址是自動配置的。\n\
         # 來源指紋：{}\n{yaml}",
        original.resolved.fingerprint.source_hash
    );
    let resolved = machine_model::load_checked(&yaml, catalog)?.resolved;
    let mut plan = plan::build(&resolved, catalog, dialect)?;
    plan.source_hash = original.resolved.fingerprint.source_hash;
    let globals = located(&plan, &resolved, dialect)?;

    let mut files = vec![
        ("machine.openplc.yaml".to_owned(), yaml),
        ("symbols.csv".to_owned(), symbols(&globals)),
    ];
    files.extend(
        project(&copy.machine.id, &plan, &globals, dialect)
            .into_iter()
            .map(|(path, content)| (format!("project/{path}"), content)),
    );
    Ok(EditorExport {
        files,
        warnings: original.warnings,
    })
}

/// 一段 `%` 位址的配置游標。
struct Area {
    prefix: &'static str,
    capacity: u32,
    used: u32,
    bits: bool,
}

impl Area {
    fn take(&mut self, count: u32) -> Option<String> {
        let start = self.used;
        let end = start.checked_add(count).filter(|e| *e <= self.capacity)?;
        self.used = end;
        Some(address(self.prefix, self.bits, start))
    }
}

fn address(prefix: &str, bits: bool, index: u32) -> String {
    if bits {
        format!("{prefix}{}.{}", index / 8, index % 8)
    } else {
        format!("{prefix}{index}")
    }
}

/// Tag 是否綁在某個 `field.out` 腳上（實體輸出）。
fn is_field_output(tag: &ResolvedTag, resolved: &ResolvedModel, catalog: &UnitCatalog) -> bool {
    tag.bindings.iter().any(|b| {
        resolved
            .units
            .iter()
            .find(|u| u.id == b.unit_id)
            .and_then(|u| catalog.get(&u.ty))
            .is_some_and(|t| t.field.output.0.contains_key(&b.pin))
    })
}

/// 模型副本：家族改 `openplc_tcp`，位址重新配置。
fn allocate(
    mut model: MachineModel,
    resolved: &ResolvedModel,
    catalog: &UnitCatalog,
) -> Result<MachineModel, Vec<Diagnostic>> {
    let area = |prefix, capacity, bits| Area {
        prefix,
        capacity,
        used: 0,
        bits,
    };
    let mut qx = area("%QX", OPENPLC_QX_BITS, true);
    let mut mx = area("%MX", OPENPLC_MX_BITS, true);
    let mut qw = area("%QW", OPENPLC_QW_COUNT, false);
    let mut mw = area("%MW", OPENPLC_MW_COUNT, false);
    let mut md = area("%MD", OPENPLC_MD_COUNT, false);
    let mut ml = area("%ML", OPENPLC_ML_COUNT, false);
    let outputs: BTreeSet<&str> = resolved
        .tags
        .iter()
        .filter(|t| is_field_output(t, resolved, catalog))
        .map(|t| t.id.as_str())
        .collect();

    let mut errors = Vec::new();
    for plc in &mut model.machine.plcs {
        plc.family = Family::OpenplcTcp;
        // 兩者都描述原 PLC 的位址與匯出檔，對副本不成立
        plc.diff_scope.clear();
        plc.sources = None;
    }
    for tag in &mut model.tags {
        let location = format!("tags[{}]", tag.id);
        let Ok(ty) = DataType::parse(&tag.ty) else {
            continue; // R2 已在原模型檢查
        };
        let output = outputs.contains(tag.id.as_str());
        let area = match ty.scalar {
            ScalarType::Bool if output => &mut qx,
            ScalarType::Bool => &mut mx,
            ScalarType::Int16 | ScalarType::Uint16 if output => &mut qw,
            ScalarType::Int16 | ScalarType::Uint16 | ScalarType::Text(_) => &mut mw,
            ScalarType::Int32 | ScalarType::Uint32 | ScalarType::Float32 => &mut md,
            ScalarType::Int64 | ScalarType::Uint64 | ScalarType::Float64 => &mut ml,
        };
        let count = match ty.scalar {
            ScalarType::Text(_) => ty.words(),
            _ => ty.len,
        };
        match area.take(u32::try_from(count).unwrap_or(u32::MAX)) {
            Some(a) => tag.address = a,
            None => errors.push(Diagnostic::error(
                EXPORT,
                location,
                format!("{} 位址不足（上限 {}）", area.prefix, area.capacity),
            )),
        }
    }
    if errors.is_empty() {
        Ok(model)
    } else {
        Err(errors)
    }
}

/// 沒有接腳使用的 Tag 只需要儲存區，型別直接取 IEC 對應（字串為字組）。
fn storage_type(scalar: ScalarType) -> &'static str {
    match scalar {
        ScalarType::Bool => "BOOL",
        ScalarType::Int16 => "INT",
        ScalarType::Uint16 => "UINT",
        ScalarType::Int32 => "DINT",
        ScalarType::Uint32 => "UDINT",
        ScalarType::Int64 => "LINT",
        ScalarType::Uint64 => "ULINT",
        ScalarType::Float32 => "REAL",
        ScalarType::Float64 => "LREAL",
        ScalarType::Text(_) => "WORD",
    }
}

/// `default` → 初始值字面值。`plan::literal` 只涵蓋接腳型別，其餘借用同類型別。
fn storage_literal(ty: DataType, value: &Scalar) -> Option<String> {
    let scalar = match ty.scalar {
        ScalarType::Uint16 | ScalarType::Uint32 | ScalarType::Int64 | ScalarType::Uint64 => {
            ScalarType::Int32
        }
        ScalarType::Float64 => ScalarType::Float32,
        other => other,
    };
    plan::literal(DataType { scalar, ..ty }, value)
}

/// 下一個元素的位址：`first` 是副本中配置給整個 Tag 的起始位址。
fn element_address(first: &str, offset: usize) -> Option<String> {
    let parsed = plc_common::OpenplcAddress::parse(first).ok()?;
    let offset = u32::try_from(offset).ok()?;
    let bits = parsed.class.dotted_bit;
    let start = if bits {
        parsed.index * 8 + u32::from(parsed.bit)
    } else {
        parsed.index
    };
    Some(address(parsed.class.name, bits, start + offset))
}

/// 每個 Tag 的定位全域變數。
fn located(
    plan: &ExportPlan,
    resolved: &ResolvedModel,
    dialect: &dyn Dialect,
) -> Result<Vec<Located>, Vec<Diagnostic>> {
    let bound: BTreeMap<&str, &plan::Global> = plan
        .globals
        .iter()
        .map(|g| (g.tag_id.as_str(), g))
        .collect();
    let mut errors = Vec::new();
    let mut out = Vec::new();
    for tag in &resolved.tags {
        let location = format!("tags[{}]", tag.id);
        let Ok(ty) = DataType::parse(&tag.ty) else {
            continue;
        };
        let text = matches!(ty.scalar, ScalarType::Text(_));
        let retain = tag.retain.unwrap_or(false);
        if let Some(g) = bound.get(tag.id.as_str()) {
            if text {
                errors.push(Diagnostic::error(
                    EXPORT,
                    location,
                    format!(
                        "字串 Tag `{}` 綁到 ST 接腳：`%MW` 字組陣列無法直接當 `STRING` 使用，\
                         本匯出不支援（解除綁定後才能匯出）",
                        tag.id
                    ),
                ));
                continue;
            }
            out.push(Located {
                name: g.symbol.clone(),
                ty: g.ty.clone(),
                location: tag.address.clone(),
                tag_id: tag.id.clone(),
                initial: g.initial.clone(),
                retain: g.retain,
            });
            continue;
        }

        let initial = tag.default.as_ref().map(|v| storage_literal(ty, v));
        if (text || ty.array) && initial.is_some() || initial == Some(None) {
            errors.push(Diagnostic::error(
                EXPORT,
                location.as_str(),
                format!(
                    "Tag `{}` 的 default 無法寫成初始值（型別 `{}`）",
                    tag.id, tag.ty
                ),
            ));
            continue;
        }
        let symbol = dialect.identifier(&tag.id);
        let (count, suffix) = if text {
            (ty.words(), Some("_w"))
        } else {
            (ty.len, ty.array.then_some("_"))
        };
        for i in 0..count {
            let Some(element) = element_address(&tag.address, i) else {
                continue; // 副本位址剛由 `allocate` 產生
            };
            out.push(Located {
                name: suffix.map_or_else(|| symbol.clone(), |s| format!("{symbol}{s}{i}")),
                ty: storage_type(ty.scalar).to_owned(),
                location: element,
                tag_id: tag.id.clone(),
                initial: initial.clone().flatten(),
                retain,
            });
        }
    }

    // ST 識別字不分大小寫；展開出的元素名稱不得撞到其他名稱
    let mut seen: BTreeSet<String> = plan
        .blocks
        .iter()
        .map(|b| &b.type_id)
        .chain(plan.structs.iter().map(|s| &s.name))
        .chain(plan.instances.iter().map(|i| &i.name))
        .chain(plan.struct_vars.iter().map(|v| &v.name))
        .map(|n| n.to_ascii_lowercase())
        .chain([plan::LOGIC_BLOCK.to_owned(), PROGRAM.to_owned()])
        .collect();
    for g in &out {
        if !seen.insert(g.name.to_ascii_lowercase()) {
            errors.push(Diagnostic::error(
                EXPORT,
                g.name.as_str(),
                format!("識別字衝突（不分大小寫）：Tag {}；不會自動改名", g.tag_id),
            ));
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

fn symbols(globals: &[Located]) -> String {
    let mut out = "Symbol,Type,Address,TagId\n".to_owned();
    for g in globals {
        let row = [&g.name, &g.ty, &g.location, &g.tag_id].map(|v| writers::csv_field(v));
        let _ = writeln!(out, "{}", row.join(","));
    }
    out
}

/// JSON 字串字面值。
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn global_json(g: &Located) -> String {
    let mut out = format!(
        "{{\"name\": {}, \"type\": {{\"definition\": \"base-type\", \"value\": {}}}, \"location\": {}",
        quoted(&g.name),
        quoted(&g.ty),
        quoted(&g.location),
    );
    if let Some(initial) = &g.initial {
        let _ = write!(out, ", \"initialValue\": {}", quoted(initial));
    }
    if g.retain {
        out.push_str(", \"flag\": \"retain\"");
    }
    out.push_str(", \"documentation\": \"\"}");
    out
}

fn project_json(name: &str, globals: &[Located]) -> String {
    let rows: Vec<String> = globals.iter().map(global_json).collect();
    let variables = if rows.is_empty() {
        "[]".to_owned()
    } else {
        format!("[\n          {}\n        ]", rows.join(",\n          "))
    };
    format!(
        r#"{{
  "meta": {{"name": {name}, "type": "plc-project"}},
  "data": {{
    "dataTypes": [],
    "pous": [],
    "libraries": [],
    "configuration": {{
      "resource": {{
        "tasks": [{{"name": "task0", "triggering": "Cyclic", "interval": "T#20ms", "priority": 1}}],
        "instances": [{{"name": "instance0", "program": "{PROGRAM}", "task": "task0"}}],
        "globalVariables": {variables}
      }}
    }}
  }}
}}
"#,
        name = quoted(name),
    )
}

fn modbus_json() -> String {
    format!(
        r#"{{
  "name": "modbus",
  "protocol": "modbus-tcp",
  "modbusSlaveConfig": {{
    "enabled": true,
    "networkInterface": "0.0.0.0",
    "port": 502,
    "bufferMapping": {{
      "holdingRegisters": {{"qwCount": {OPENPLC_QW_COUNT}, "mwCount": {OPENPLC_MW_COUNT}, "mdCount": {OPENPLC_MD_COUNT}, "mlCount": {OPENPLC_ML_COUNT}}},
      "coils": {{"qxBits": {OPENPLC_QX_BITS}, "mxBits": {OPENPLC_MX_BITS}}},
      "discreteInputs": {{"ixBits": 0}},
      "inputRegisters": {{"iwCount": 0}}
    }}
  }}
}}
"#
    )
}

fn data_type(s: &StructDef) -> String {
    let mut out = format!("TYPE\n  {} : STRUCT\n", s.name);
    for m in &s.members {
        let line = writers::declaration(&m.name, &m.ty, m.initial.as_deref());
        let _ = writeln!(out, "    {line};");
    }
    out.push_str("  END_STRUCT;\nEND_TYPE\n");
    out
}

/// 去掉旁檔開頭的空白與註解：Editor 的 POU 檔只能以 POU 標頭（至多一個區塊註解）開頭。
fn without_leading_comments(source: &str) -> &str {
    let mut rest = source.trim_start();
    loop {
        if let Some(comment) = rest.strip_prefix("//") {
            rest = comment.split_once('\n').map_or("", |(_, r)| r);
        } else if rest.starts_with("(*") {
            let mut depth = 0_usize;
            let mut i = 0;
            let bytes = rest.as_bytes();
            while i < bytes.len() {
                match &bytes[i..(i + 2).min(bytes.len())] {
                    b"(*" => {
                        depth += 1;
                        i += 2;
                    }
                    b"*)" => {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => i += 1,
                }
            }
            rest = rest.get(i..).unwrap_or_default();
        } else {
            return rest;
        }
        rest = rest.trim_start();
    }
}

/// Editor 專案資料夾內的檔案。
fn project(
    name: &str,
    plan: &ExportPlan,
    globals: &[Located],
    dialect: &dyn Dialect,
) -> Vec<(String, String)> {
    let header = writers::header(plan, dialect);
    let mut files = vec![
        ("project.json".to_owned(), project_json(name, globals)),
        (
            "devices/configuration.json".to_owned(),
            "{\"deviceBoard\": \"OpenPLC Runtime v4\", \"communicationPort\": \"\", \
             \"selectedPlatformOptions\": {}}\n"
                .to_owned(),
        ),
        ("devices/pin-mapping.json".to_owned(), "{}\n".to_owned()),
        ("devices/servers/modbus.json".to_owned(), modbus_json()),
        (
            format!("pous/programs/{PROGRAM}.st"),
            format!(
                "{header}\n{}",
                writers::main_program(plan, dialect, PROGRAM)
            ),
        ),
        (
            format!("pous/function-blocks/{}.st", plan::LOGIC_BLOCK),
            writers::logic_block(plan, dialect),
        ),
    ];
    files.extend(plan.blocks.iter().map(|b| {
        (
            format!("pous/function-blocks/{}.st", b.type_id),
            without_leading_comments(&b.source).to_owned(),
        )
    }));
    files.extend(
        plan.structs
            .iter()
            .map(|s| (format!("datatypes/{}.dt", s.name), data_type(s))),
    );
    files
}
