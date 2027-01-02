//! `st-export` 的降階與 `OpenPLC` 寫出器測試。

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::resolve::ResolvedModel;
use machine_model::types::DataType;
use st_export::dialect::{Arg, Dialect, OpenPlcSt};
use st_export::{export, plan};

const MACHINE: &str = include_str!("data/machine.yaml");
const TYPES: [(&str, &str, &str); 4] = [
    (
        "cell_root",
        include_str!("data/root.yaml"),
        include_str!("data/root.st"),
    ),
    (
        "clamp_station",
        include_str!("data/station.yaml"),
        include_str!("data/station.st"),
    ),
    (
        "clamp",
        include_str!("data/clamp.yaml"),
        include_str!("data/clamp.st"),
    ),
    ("lamp", include_str!("data/lamp.yaml"), ""),
];

/// `edit` 改寫類型檔內容；`without_st` 列出不掛旁檔的類型。
fn catalog_with(edit: &dyn Fn(&str) -> String, without_st: &[&str]) -> UnitCatalog {
    let yaml: Vec<(&str, String)> = TYPES.iter().map(|(id, y, _)| (*id, edit(y))).collect();
    let yaml: Vec<(&str, &str)> = yaml.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let st: Vec<(&str, &str)> = TYPES
        .iter()
        .filter(|(id, _, st)| !st.is_empty() && !without_st.contains(id))
        .map(|(id, _, st)| (*id, *st))
        .collect();
    let (catalog, _) = UnitCatalog::from_sources(&yaml).expect("類型檔");
    catalog.with_st(&st).expect("旁檔").0
}

fn catalog() -> UnitCatalog {
    catalog_with(&str::to_owned, &[])
}

fn resolved(machine: &str, catalog: &UnitCatalog) -> ResolvedModel {
    machine_model::load_checked(machine, catalog)
        .expect("模型")
        .resolved
}

fn run(machine: &str, catalog: &UnitCatalog) -> Result<Vec<(String, String)>, Vec<Diagnostic>> {
    export(&resolved(machine, catalog), catalog, &OpenPlcSt)
}

fn file<'a>(files: &'a [(String, String)], name: &str) -> &'a str {
    &files.iter().find(|(p, _)| p == name).expect("檔案").1
}

fn st() -> String {
    file(&run(MACHINE, &catalog()).expect("匯出"), "machine.st").to_owned()
}

fn errors(machine: &str, catalog: &UnitCatalog) -> String {
    run(machine, catalog)
        .expect_err("應失敗")
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn position(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("缺少 `{needle}`：\n{text}"))
}

#[test]
fn output_matches_golden_files() {
    let files = run(MACHINE, &catalog()).expect("匯出");
    let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, ["machine.st", "symbols.csv"]);
    for (name, want) in [
        ("machine.st", include_str!("golden/machine.st")),
        ("symbols.csv", include_str!("golden/symbols.csv")),
    ] {
        assert_eq!(file(&files, name), want.replace('\r', ""), "{name}");
    }
}

#[test]
fn header_states_fingerprint_versions_and_verification() {
    let st = st();
    let head = &st[..position(&st, "TYPE")];
    let catalog = catalog();
    let hash = resolved(MACHINE, &catalog).fingerprint.source_hash;
    for needle in [
        hash.as_str(),
        "clamp 2",
        "cell_root 3",
        "行為驗證：未執行",
        "實機驗證：未做",
    ] {
        assert!(head.contains(needle), "{head}");
    }
}

#[test]
fn bound_tags_are_inputs_or_outputs_and_never_in_out() {
    let st = st();
    let logic = &st[position(&st, "FUNCTION_BLOCK machine_logic")..];
    let logic = &logic[..position(logic, "END_FUNCTION_BLOCK")];
    assert!(!logic.contains("VAR_IN_OUT"), "{logic}");
    let inputs = &logic[position(logic, "VAR_INPUT")..position(logic, "VAR_OUTPUT")];
    for name in ["plc1_X_Ext", "plc1_M_Start", "plc1_M_Man", "plc1_D_Time"] {
        assert!(inputs.contains(name), "{inputs}");
    }
    let outputs = &logic[position(logic, "VAR_OUTPUT")..position(logic, "\nVAR\n")];
    for name in [
        "plc1_Y_Ext",
        "plc1_M_AtExt",
        "plc1_M_Running",
        "plc1_D_Note",
    ] {
        assert!(outputs.contains(name), "{outputs}");
    }
    assert!(!st.contains("plc1_M_Unused"), "未綁定的 Tag 不匯出");
    assert!(!st.contains(" AT "), "不帶實體位址");
}

#[test]
fn writes_then_calls_parents_first_then_reads() {
    let st = st();
    let write = position(&st, "ctl_cyl1.man_ext := plc1_M_Man;");
    let root = position(&st, "fb_machine(ctrl := ctl_machine, stn := ctl_st1);");
    let station = position(
        &st,
        "fb_st1(ctrl := ctl_st1, cyl := ctl_cyl1, spare := nc_st1_spare);",
    );
    let cyl = position(
        &st,
        "fb_cyl1(lim_ext := plc1_X_Ext, ctrl := ctl_cyl1, valve_ext => plc1_Y_Ext);",
    );
    let read = position(&st, "plc1_M_AtExt := ctl_cyl1.at_ext;");
    assert!(write < root && root < station && station < cyl && cyl < read);
}

#[test]
fn unbound_par_keeps_type_default() {
    let machine = MACHINE
        .replace('\r', "")
        .replace("      par_time: plc1.D_Time\n", "");
    let files = run(&machine, &catalog()).expect("匯出");
    let st = file(&files, "machine.st");
    assert!(st.contains("par_time : INT := 3000;"), "{st}");
}

#[test]
fn missing_sidecar_is_u20_and_lists_every_type() {
    let e = errors(
        MACHINE,
        &catalog_with(&str::to_owned, &["clamp", "cell_root"]),
    );
    assert!(e.contains("[U20] types[clamp]"), "{e}");
    assert!(e.contains("[U20] types[cell_root]"), "{e}");
    assert!(!e.contains("types[lamp]"), "沒有實例的類型不需要旁檔：{e}");
}

#[test]
fn type_without_st_equivalent_is_u25_for_pin_and_tag() {
    let catalog = catalog_with(&|y| y.replace("type: int16", "type: uint16"), &["clamp"]);
    let catalog = catalog.with_st(&[("clamp", TYPES[2].2)]).expect("旁檔").0;
    let machine = MACHINE.replace("address: D100, type: int16", "address: D100, type: uint16");
    let e = errors(&machine, &catalog);
    assert!(e.contains("U25") && e.contains("par_time"), "{e}");
    assert!(e.contains("tags[plc1.D_Time]"), "{e}");
}

#[test]
fn tag_used_as_input_and_output_is_an_error() {
    let machine = MACHINE.replace('\r', "").replace(
        "      man_ext: plc1.M_Man\n",
        "      cmd_ext: plc1.M_AtExt\n",
    );
    let e = errors(&machine, &catalog());
    assert!(e.contains("U11") && e.contains("plc1.M_AtExt"), "{e}");
    assert!(e.contains("輸入") && e.contains("輸出"), "{e}");
}

#[test]
fn tag_written_by_two_outputs_is_an_error() {
    let machine = MACHINE.replace("at_running: plc1.M_Running", "at_running: plc1.M_AtExt");
    let e = errors(&machine, &catalog());
    assert!(e.contains("U11") && e.contains("plc1.M_AtExt"), "{e}");
}

#[test]
fn symbol_collision_is_an_error() {
    // ST 識別字不分大小寫。
    let machine = MACHINE.replace("plc1.M_Man", "plc1.m_start");
    let e = errors(&machine, &catalog());
    assert!(
        e.contains("plc1.M_Start") && e.contains("plc1.m_start"),
        "{e}"
    );
}

/// 換方言不用改產生器。
struct Fake {
    max_lines: usize,
    max_depth: usize,
}

impl Dialect for Fake {
    fn identifier(&self, tag_id: &str) -> String {
        format!("g{}", tag_id.replace('.', "__"))
    }
    fn type_name(&self, ty: DataType) -> Option<String> {
        OpenPlcSt.type_name(ty).map(|t| t.to_lowercase())
    }
    fn assign(&self, target: &str, source: &str) -> String {
        format!("MOVE {source} -> {target}")
    }
    fn call(&self, instance: &str, args: &[Arg]) -> String {
        format!("CALL {instance} {}", args.len())
    }
    fn max_body_lines(&self) -> usize {
        self.max_lines
    }
    fn max_fb_depth(&self) -> usize {
        self.max_depth
    }
}

#[test]
fn dialect_controls_names_types_and_syntax() {
    let catalog = catalog();
    let fake = Fake {
        max_lines: 1000,
        max_depth: 8,
    };
    let files = export(&resolved(MACHINE, &catalog), &catalog, &fake).expect("匯出");
    let st = file(&files, "machine.st");
    assert!(st.contains("MOVE gplc1__M_Man -> ctl_cyl1.man_ext"), "{st}");
    assert!(st.contains("CALL fb_cyl1 3"), "{st}");
    assert!(st.contains("gplc1__D_Note : string;"), "{st}");
}

#[test]
fn resource_limits_report_the_numbers() {
    let catalog = catalog();
    let resolved = resolved(MACHINE, &catalog);
    let body = plan::build(&resolved, &catalog, &OpenPlcSt)
        .expect("計畫")
        .statements
        .len();
    let fake = Fake {
        max_lines: body - 1,
        max_depth: 1,
    };
    let e: Vec<String> = plan::build(&resolved, &catalog, &fake)
        .expect_err("超過上限")
        .iter()
        .map(ToString::to_string)
        .collect();
    let e = e.join("\n");
    assert!(e.contains(&format!("{body} 行")), "{e}");
    assert!(e.contains(&format!("上限 {}", body - 1)), "{e}");
    assert!(e.contains("巢狀 2 層") && e.contains("上限 1"), "{e}");
}

#[test]
fn strings_carry_no_length_and_overlong_is_u25() {
    // STruC++ v1.0.0 的 VAR_EXTERNAL 會丟掉 STRING[n] 的長度，產出的 C++ 無法編譯。
    let st = st();
    assert!(!st.contains("STRING["), "{st}");
    let ty = |t| OpenPlcSt.type_name(DataType::parse(t).unwrap());
    assert_eq!(ty("string:254").as_deref(), Some("STRING"));
    assert_eq!(ty("string:255"), None);
}
