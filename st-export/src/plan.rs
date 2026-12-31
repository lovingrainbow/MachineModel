//! 降階（規格 §7）：解析後的模型 → 與檔案格式無關的 [`ExportPlan`]。
//!
//! 所有 Unit 的 FB 實例都放在 `machine_logic`（扁平），父子之間以 `ctrl` struct 傳遞。
//! 每個掃描週期依序：Tag 寫入 struct → 呼叫 FB（父層先於子層）→ struct 寫回 Tag。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::naming::{self, Direction};
use machine_model::resolve::{ResolvedModel, ResolvedUnit};
use machine_model::schema::{MACHINE_UNIT, Scalar};
use machine_model::types::{DataType, ScalarType};
use machine_model::unit_type::UnitType;

use crate::dialect::{Arg, Dialect};

/// 整包邏輯的 FB 名稱。
pub const LOGIC_BLOCK: &str = "machine_logic";
/// 接全域變數的程式名稱。
pub const MAIN_PROGRAM: &str = "MAIN";

/// 規格沒有對應規則編號的匯出錯誤。
pub(crate) const EXPORT: &str = "EXPORT";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportPlan {
    pub source_hash: String,
    pub type_versions: BTreeMap<String, u32>,
    pub structs: Vec<StructDef>,
    pub blocks: Vec<FunctionBlock>,
    /// 有綁定的 Tag，順序同 `machine.yaml`。
    pub globals: Vec<Global>,
    pub instances: Vec<Instance>,
    pub struct_vars: Vec<StructVar>,
    /// `machine_logic` 本體，一項一行。
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub ty: String,
    pub initial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionBlock {
    pub type_id: String,
    /// 旁檔全文（換行統一為 LF）。
    pub source: String,
    /// 由類型檔導出的介面列（不含旁檔的區域變數）。
    pub interface: Vec<InterfaceRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Input,
    Output,
    InOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceRow {
    pub section: Section,
    pub name: String,
    pub ty: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    pub symbol: String,
    pub tag_id: String,
    /// 模型內的位址，只供追查；是否寫進程式由寫出器決定。
    pub address: String,
    pub ty: String,
    pub direction: TagDirection,
    pub retain: bool,
    pub initial: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub type_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructVar {
    pub name: String,
    pub struct_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Assign { target: String, source: String },
    Call { instance: String, args: Vec<Arg> },
}

/// 一個 Tag 被哪些接腳讀、寫。
#[derive(Default)]
struct Usage {
    readers: Vec<String>,
    writers: Vec<String>,
}

fn struct_name(type_id: &str) -> String {
    format!("ST_{type_id}")
}

/// 單元與它的類型，父層排在子層之前。
fn call_order<'a>(
    resolved: &'a ResolvedModel,
    catalog: &'a UnitCatalog,
) -> Vec<(&'a ResolvedUnit, &'a UnitType)> {
    let by_id: BTreeMap<&str, &ResolvedUnit> =
        resolved.units.iter().map(|u| (u.id.as_str(), u)).collect();
    let mut queue = VecDeque::from([MACHINE_UNIT]);
    let mut out = Vec::new();
    while let Some(id) = queue.pop_front() {
        let Some(unit) = by_id.get(id) else { continue };
        let Some(ty) = catalog.get(&unit.ty) else {
            continue;
        };
        out.push((*unit, ty));
        for part in ty.parts.0.keys() {
            if let Some(Some(child)) = unit.bind.get(part) {
                queue.push_back(child);
            }
        }
    }
    out
}

pub(crate) fn literal(ty: DataType, value: &Scalar) -> Option<String> {
    let real = |v: f64| {
        let text = format!("{v:?}");
        match text.find('e') {
            Some(e) if !text.contains('.') => format!("{}.0{}", &text[..e], &text[e..]),
            _ => text,
        }
    };
    match (ty.scalar, value) {
        (ScalarType::Bool, Scalar::Bool(b)) => Some(if *b { "TRUE" } else { "FALSE" }.to_owned()),
        (ScalarType::Bool, Scalar::Int(0)) => Some("FALSE".to_owned()),
        (ScalarType::Bool, Scalar::Int(1)) => Some("TRUE".to_owned()),
        (ScalarType::Int16 | ScalarType::Int32, Scalar::Int(i)) => Some(i.to_string()),
        (ScalarType::Int16 | ScalarType::Int32, Scalar::Float(f)) if f.fract() == 0.0 => {
            Some(format!("{f:.0}"))
        }
        (ScalarType::Float32, Scalar::Int(i)) => Some(format!("{i}.0")),
        (ScalarType::Float32, Scalar::Float(f)) if f.is_finite() => Some(real(*f)),
        (ScalarType::Text(_), Scalar::Text(s)) => {
            let escaped = s
                .replace('$', "$$")
                .replace('\'', "$'")
                .replace('\r', "$R")
                .replace('\n', "$N");
            Some(format!("'{escaped}'"))
        }
        _ => None,
    }
}

struct Builder<'a> {
    dialect: &'a dyn Dialect,
    errors: Vec<Diagnostic>,
}

impl Builder<'_> {
    /// 型別文字與初始值 → 目標型別名稱與字面值。`what` 用於 U25 訊息。
    fn typed(
        &mut self,
        location: &str,
        what: &str,
        ty: &str,
        default: Option<&Scalar>,
    ) -> (String, Option<String>) {
        let parsed = DataType::parse(ty).ok();
        let Some(name) = parsed.and_then(|t| self.dialect.type_name(t)) else {
            self.errors.push(Diagnostic::error(
                "U25",
                location,
                format!("{what} 的型別 `{ty}` 沒有對應的 ST 型別，不做自動轉型"),
            ));
            return (String::new(), None);
        };
        let initial = match (parsed, default) {
            (Some(t), Some(value)) => {
                let text = literal(t, value);
                if text.is_none() {
                    self.errors.push(Diagnostic::error(
                        EXPORT,
                        location,
                        format!("{what} 的 default 與型別 `{ty}` 不符"),
                    ));
                }
                text
            }
            _ => None,
        };
        (name, initial)
    }

    fn struct_def(&mut self, ty: &UnitType) -> StructDef {
        let mut members = Vec::new();
        for (name, pin) in &ty.ctrl.0 {
            let Some((prefix, _)) = naming::split(name) else {
                continue;
            };
            let (type_name, initial) = self.typed(
                &format!("types[{}].ctrl[{name}]", ty.id),
                &format!("接腳 `{name}`"),
                pin.type_text(prefix).unwrap_or_default(),
                pin.default.as_ref(),
            );
            members.push(Member {
                name: name.clone(),
                ty: type_name,
                initial,
            });
        }
        if members.is_empty() {
            // 沒有 ctrl 腳的類型仍可能被當 part 傳遞，而結構不得為空。
            members.push(Member {
                name: "unused".to_owned(),
                ty: self.typed("", "佔位成員", "bool", None).0,
                initial: None,
            });
        }
        StructDef {
            name: struct_name(&ty.id),
            members,
        }
    }

    fn block(&mut self, ty: &UnitType, source: &str) -> FunctionBlock {
        let mut interface = Vec::new();
        for (section, dir, pins) in [
            (Section::Input, "in", &ty.field.input.0),
            (Section::Output, "out", &ty.field.output.0),
        ] {
            for (name, pin) in pins {
                let (type_name, _) = self.typed(
                    &format!("types[{}].field.{dir}[{name}]", ty.id),
                    &format!("接腳 `{name}`"),
                    &pin.ty,
                    None,
                );
                interface.push(InterfaceRow {
                    section,
                    name: name.clone(),
                    ty: type_name,
                });
            }
        }
        let ctrl = (!ty.ctrl.0.is_empty()).then_some(("ctrl", ty.id.as_str()));
        let parts = ty.parts.0.iter().map(|(n, t)| (n.as_str(), t.as_str()));
        for (name, type_id) in ctrl.into_iter().chain(parts) {
            interface.push(InterfaceRow {
                section: Section::InOut,
                name: name.to_owned(),
                ty: struct_name(type_id),
            });
        }
        let source = source.trim_start_matches('\u{feff}').replace('\r', "");
        FunctionBlock {
            type_id: ty.id.clone(),
            source: format!("{}\n", source.trim_end()),
            interface,
        }
    }
}

/// 符號不得衝突（ST 識別字不分大小寫），也就能反查回唯一的來源。
fn check_names(plan: &ExportPlan, errors: &mut Vec<Diagnostic>) {
    let fixed = [LOGIC_BLOCK, MAIN_PROGRAM]
        .into_iter()
        .map(|n| (n.to_owned(), "匯出保留名稱".to_owned()));
    let names = fixed
        .chain(
            plan.blocks
                .iter()
                .map(|b| (b.type_id.clone(), format!("類型 {}", b.type_id))),
        )
        .chain(
            plan.structs
                .iter()
                .map(|s| (s.name.clone(), format!("結構 {}", s.name))),
        )
        .chain(
            plan.globals
                .iter()
                .map(|g| (g.symbol.clone(), format!("Tag {}", g.tag_id))),
        )
        .chain(
            plan.instances
                .iter()
                .map(|i| (i.name.clone(), format!("FB 實例 {}", i.name))),
        )
        .chain(
            plan.struct_vars
                .iter()
                .map(|v| (v.name.clone(), format!("結構變數 {}", v.name))),
        );
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (name, origin) in names {
        let key = name.to_ascii_lowercase();
        if let Some(first) = seen.get(&key) {
            errors.push(Diagnostic::error(
                EXPORT,
                name.as_str(),
                format!("識別字衝突（不分大小寫）：{first} 與 {origin}；不會自動改名"),
            ));
        } else {
            seen.insert(key, origin);
        }
    }
}

fn check_limits(statements: usize, dialect: &dyn Dialect, errors: &mut Vec<Diagnostic>) {
    // machine_logic → 各 Unit 的 FB。
    let depth = 2;
    if depth > dialect.max_fb_depth() {
        errors.push(Diagnostic::error(
            EXPORT,
            LOGIC_BLOCK,
            format!("FB 巢狀 {depth} 層，超過上限 {}", dialect.max_fb_depth()),
        ));
    }
    if statements > dialect.max_body_lines() {
        errors.push(Diagnostic::error(
            EXPORT,
            LOGIC_BLOCK,
            format!(
                "本體 {statements} 行，超過上限 {}",
                dialect.max_body_lines()
            ),
        ));
    }
}

/// 建立降階計畫。任何錯誤都回全部診斷，不產生部分結果。
pub fn build(
    resolved: &ResolvedModel,
    catalog: &UnitCatalog,
    dialect: &dyn Dialect,
) -> Result<ExportPlan, Vec<Diagnostic>> {
    let mut b = Builder {
        dialect,
        errors: Vec::new(),
    };
    let units = call_order(resolved, catalog);
    let children: BTreeSet<&str> = units
        .iter()
        .flat_map(|(u, ty)| ty.parts.0.keys().filter_map(|p| u.bind.get(p)?.as_deref()))
        .collect();

    let mut used: BTreeMap<&str, &UnitType> = BTreeMap::new();
    let mut struct_types: BTreeSet<&str> = BTreeSet::new();
    let mut usage: BTreeMap<&str, Usage> = BTreeMap::new();
    let mut instances = Vec::new();
    let mut struct_vars = Vec::new();
    let (mut writes, mut calls, mut reads) = (Vec::new(), Vec::new(), Vec::new());

    for &(unit, ty) in &units {
        used.insert(&ty.id, ty);
        let ctl = format!("ctl_{}", unit.id);
        if !ty.ctrl.0.is_empty() || children.contains(unit.id.as_str()) {
            struct_vars.push(StructVar {
                name: ctl.clone(),
                struct_name: struct_name(&ty.id),
            });
            struct_types.insert(&ty.id);
        }
        let instance = format!("fb_{}", unit.id);
        instances.push(Instance {
            name: instance.clone(),
            type_id: ty.id.clone(),
        });

        let bound = |pin: &str| unit.bind.get(pin).and_then(Option::as_deref);
        let at = |pin: &str| format!("{}.{pin}", unit.id);
        let mut args = Vec::new();
        for name in ty.field.input.0.keys() {
            if let Some(tag) = bound(name) {
                usage.entry(tag).or_default().readers.push(at(name));
                args.push(Arg {
                    pin: name.clone(),
                    value: dialect.identifier(tag),
                    output: false,
                });
            }
        }
        for name in ty.ctrl.0.keys() {
            let (Some(tag), Some((prefix, _))) = (bound(name), naming::split(name)) else {
                continue;
            };
            let symbol = dialect.identifier(tag);
            let member = format!("{ctl}.{name}");
            let usage = usage.entry(tag).or_default();
            match prefix.info().direction {
                Direction::In => {
                    usage.readers.push(at(name));
                    writes.push(Statement::Assign {
                        target: member,
                        source: symbol,
                    });
                }
                Direction::Out => {
                    usage.writers.push(at(name));
                    reads.push(Statement::Assign {
                        target: symbol,
                        source: member,
                    });
                }
            }
        }
        if !ty.ctrl.0.is_empty() {
            args.push(Arg {
                pin: "ctrl".to_owned(),
                value: ctl,
                output: false,
            });
        }
        for (part, part_ty) in &ty.parts.0 {
            let value = if let Some(child) = bound(part) {
                format!("ctl_{child}")
            } else {
                // 沒接的 part 仍須傳入 VAR_IN_OUT：給一個不接任何東西的結構。
                let name = format!("nc_{}_{part}", unit.id);
                struct_vars.push(StructVar {
                    name: name.clone(),
                    struct_name: struct_name(part_ty),
                });
                struct_types.insert(part_ty);
                name
            };
            args.push(Arg {
                pin: part.clone(),
                value,
                output: false,
            });
        }
        for name in ty.field.output.0.keys() {
            if let Some(tag) = bound(name) {
                usage.entry(tag).or_default().writers.push(at(name));
                args.push(Arg {
                    pin: name.clone(),
                    value: dialect.identifier(tag),
                    output: true,
                });
            }
        }
        calls.push(Statement::Call { instance, args });
    }

    for (tag, u) in &usage {
        let location = format!("tags[{tag}]");
        if !u.readers.is_empty() && !u.writers.is_empty() {
            b.errors.push(Diagnostic::error(
                "U11",
                location,
                format!(
                    "同一個 Tag 同時需要當輸入（{}）與輸出（{}），無法匯出",
                    u.readers.join("、"),
                    u.writers.join("、")
                ),
            ));
        } else if u.writers.len() > 1 {
            b.errors.push(Diagnostic::error(
                "U11",
                location,
                format!(
                    "同一個 Tag 被多個接腳寫入（{}），後寫者會蓋掉前者，無法匯出",
                    u.writers.join("、")
                ),
            ));
        }
    }

    let mut blocks = Vec::new();
    for (id, ty) in &used {
        match catalog.st_source(id) {
            Some(source) => blocks.push(b.block(ty, source)),
            None => b.errors.push(Diagnostic::error(
                "U20",
                format!("types[{id}]"),
                format!("匯出 ST 需要旁檔 `{id}.st`，但沒有找到"),
            )),
        }
    }
    let structs = struct_types
        .iter()
        .filter_map(|id| catalog.get(id))
        .map(|ty| b.struct_def(ty))
        .collect();

    let mut globals = Vec::new();
    for tag in &resolved.tags {
        let Some(u) = usage.get(tag.id.as_str()) else {
            continue;
        };
        let direction = if u.writers.is_empty() {
            TagDirection::Input
        } else {
            TagDirection::Output
        };
        // 只有輸入需要初始值：例如參數在 HMI 寫入前就要有預設值。
        let default = tag
            .default
            .as_ref()
            .filter(|_| direction == TagDirection::Input);
        let (ty, initial) = b.typed(
            &format!("tags[{}]", tag.id),
            &format!("Tag `{}`", tag.id),
            &tag.ty,
            default,
        );
        globals.push(Global {
            symbol: dialect.identifier(&tag.id),
            tag_id: tag.id.clone(),
            address: tag.address.clone(),
            ty,
            direction,
            retain: tag.retain.unwrap_or(false),
            initial,
        });
    }

    let mut statements = writes;
    statements.append(&mut calls);
    statements.append(&mut reads);

    let plan = ExportPlan {
        source_hash: resolved.fingerprint.source_hash.clone(),
        type_versions: resolved.fingerprint.type_versions.clone(),
        structs,
        blocks,
        globals,
        instances,
        struct_vars,
        statements,
    };
    let mut errors = b.errors;
    check_names(&plan, &mut errors);
    check_limits(plan.statements.len(), dialect, &mut errors);
    if errors.is_empty() {
        Ok(plan)
    } else {
        Err(errors)
    }
}
