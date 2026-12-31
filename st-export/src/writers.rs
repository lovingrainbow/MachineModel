//! 寫出器：只讀 [`ExportPlan`]，語法與名稱經由 [`Dialect`]。
//!
//! 輸出是單一文字 ST（不帶實體位址）加 `symbols.csv`，換行一律 LF。

use std::fmt::Write;

use crate::dialect::Dialect;
use crate::plan::{ExportPlan, Global, LOGIC_BLOCK, MAIN_PROGRAM, Statement, TagDirection};

/// `(路徑, 內容)`。
pub fn write(plan: &ExportPlan, dialect: &dyn Dialect) -> Vec<(String, String)> {
    vec![
        ("machine.st".to_owned(), program(plan, dialect)),
        ("symbols.csv".to_owned(), symbols(plan)),
    ]
}

pub(crate) fn header(plan: &ExportPlan, dialect: &dyn Dialect) -> String {
    let versions: Vec<String> = plan
        .type_versions
        .iter()
        .map(|(id, v)| format!("{id} {v}"))
        .collect();
    dialect.comment(&format!(
        "  由 machinemodel export-st 產生，請勿手改。\n  \
         來源指紋：{}\n  類型版本：{}\n  行為驗證：未執行\n  實機驗證：未做",
        plan.source_hash,
        versions.join("、")
    ))
}

/// 一個變數宣告區；沒有變數時不輸出。
fn var_block(
    out: &mut String,
    indent: &str,
    keyword: &str,
    lines: impl IntoIterator<Item = String>,
) {
    let mut lines = lines.into_iter().peekable();
    if lines.peek().is_none() {
        return;
    }
    let _ = writeln!(out, "{indent}{keyword}");
    for line in lines {
        let _ = writeln!(out, "{indent}  {line};");
    }
    let _ = writeln!(out, "{indent}END_VAR");
}

pub(crate) fn declaration(name: &str, ty: &str, initial: Option<&str>) -> String {
    match initial {
        Some(v) => format!("{name} : {ty} := {v}"),
        None => format!("{name} : {ty}"),
    }
}

fn program(plan: &ExportPlan, dialect: &dyn Dialect) -> String {
    let mut out = header(plan, dialect);
    out.push('\n');

    if !plan.structs.is_empty() {
        out.push_str("\nTYPE\n");
        for s in &plan.structs {
            let _ = writeln!(out, "  {} : STRUCT", s.name);
            for m in &s.members {
                let line = declaration(&m.name, &m.ty, m.initial.as_deref());
                let _ = writeln!(out, "    {line};");
            }
            out.push_str("  END_STRUCT;\n");
        }
        out.push_str("END_TYPE\n");
    }

    for block in &plan.blocks {
        out.push('\n');
        out.push_str(&block.source);
    }

    out.push('\n');
    out.push_str(&logic_block(plan, dialect));
    out.push('\n');
    out.push_str(&main_program(plan, dialect, MAIN_PROGRAM));

    out.push_str("\nCONFIGURATION config0\n");
    for (keyword, retain) in [("VAR_GLOBAL", false), ("VAR_GLOBAL RETAIN", true)] {
        let lines = plan
            .globals
            .iter()
            .filter(|g| g.retain == retain)
            .map(|g| declaration(&g.symbol, &g.ty, g.initial.as_deref()));
        var_block(&mut out, "  ", keyword, lines);
    }
    let _ = write!(
        out,
        "  RESOURCE res0 ON PLC\n    \
         TASK task0(INTERVAL := T#20ms, PRIORITY := 0);\n    \
         PROGRAM instance0 WITH task0 : {MAIN_PROGRAM};\n  \
         END_RESOURCE\nEND_CONFIGURATION\n"
    );
    out
}

fn without_initial(g: &Global) -> String {
    declaration(&g.symbol, &g.ty, None)
}

/// 整包邏輯 `FUNCTION_BLOCK`。
pub(crate) fn logic_block(plan: &ExportPlan, dialect: &dyn Dialect) -> String {
    let mut out = String::new();
    let of = |direction| {
        plan.globals
            .iter()
            .filter(move |g| g.direction == direction)
            .map(without_initial)
    };

    let _ = writeln!(out, "FUNCTION_BLOCK {LOGIC_BLOCK}");
    var_block(&mut out, "", "VAR_INPUT", of(TagDirection::Input));
    var_block(&mut out, "", "VAR_OUTPUT", of(TagDirection::Output));
    let locals = plan
        .instances
        .iter()
        .map(|i| declaration(&i.name, &i.type_id, None))
        .chain(
            plan.struct_vars
                .iter()
                .map(|v| declaration(&v.name, &v.struct_name, None)),
        );
    var_block(&mut out, "", "VAR", locals);
    for s in &plan.statements {
        let line = match s {
            Statement::Assign { target, source } => dialect.assign(target, source),
            Statement::Call { instance, args } => dialect.call(instance, args),
        };
        let _ = writeln!(out, "{line}");
    }
    out.push_str("END_FUNCTION_BLOCK\n");
    out
}

/// 把全域變數接到整包邏輯的 `PROGRAM`。
pub(crate) fn main_program(plan: &ExportPlan, dialect: &dyn Dialect, name: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "PROGRAM {name}");
    var_block(
        &mut out,
        "",
        "VAR_EXTERNAL",
        plan.globals.iter().map(without_initial),
    );
    var_block(&mut out, "", "VAR", [format!("logic : {LOGIC_BLOCK}")]);
    let args: Vec<_> = plan
        .globals
        .iter()
        .map(|g| crate::dialect::Arg {
            pin: g.symbol.clone(),
            value: g.symbol.clone(),
            output: g.direction == TagDirection::Output,
        })
        .collect();
    let _ = writeln!(out, "{}", dialect.call("logic", &args));
    out.push_str("END_PROGRAM\n");
    out
}

pub(crate) fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

pub(crate) fn symbols(plan: &ExportPlan) -> String {
    let mut out = "Symbol,Type,Address,TagId\n".to_owned();
    for g in &plan.globals {
        let row = [&g.symbol, &g.ty, &g.address, &g.tag_id].map(|v| csv_field(v));
        let _ = writeln!(out, "{}", row.join(","));
    }
    out
}
