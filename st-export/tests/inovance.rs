//! Inovance H5U／Easy 備用路徑的寫出器測試（夾具機台 `cyl_station`）。

use std::fmt::Write;
use std::path::{Path, PathBuf};

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use st_export::inovance::{Export, export};

const MACHINE: &str = include_str!("fixtures/cyl_station/machine.yaml");
const IDS: [&str; 3] = ["fx_cylinder", "fx_machine", "fx_station"];

fn dir(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(rel)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace('\r', "")
}

/// `edit` 改寫夾具的類型檔與旁檔（檔名、內容）。
fn catalog(edit: &dyn Fn(&str, String) -> String) -> UnitCatalog {
    let load = |name: String| {
        let text = read(&dir("fixtures/cyl_station/types").join(&name));
        edit(&name, text)
    };
    let yaml: Vec<(&str, String)> = IDS
        .iter()
        .map(|id| (*id, load(format!("{id}.yaml"))))
        .collect();
    let st: Vec<(&str, String)> = IDS
        .iter()
        .map(|id| (*id, load(format!("{id}.st"))))
        .collect();
    let yaml: Vec<_> = yaml.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let st: Vec<_> = st.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let (catalog, _) = UnitCatalog::from_sources(&yaml).expect("類型檔");
    catalog.with_st(&st).expect("旁檔").0
}

fn unchanged(_: &str, text: String) -> String {
    text
}

fn run(machine: &str, catalog: &UnitCatalog) -> Result<Export, Vec<Diagnostic>> {
    let resolved = machine_model::load_checked(machine, catalog)
        .expect("模型")
        .resolved;
    export(&resolved, catalog)
}

fn ok() -> Export {
    run(MACHINE, &catalog(&unchanged)).expect("匯出")
}

fn file<'a>(out: &'a Export, name: &str) -> &'a str {
    &out.files.iter().find(|(p, _)| p == name).expect(name).1
}

fn joined(diags: &[Diagnostic]) -> String {
    let mut out = String::new();
    for d in diags {
        let _ = writeln!(out, "{d}");
    }
    out
}

fn errors(machine: &str, catalog: &UnitCatalog) -> String {
    joined(&run(machine, catalog).expect_err("應失敗"))
}

#[test]
fn output_matches_golden_files() {
    let out = ok();
    let golden = dir("golden/inovance");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        for (name, content) in &out.files {
            let path = golden.join(name);
            std::fs::create_dir_all(path.parent().expect("資料夾")).expect("建立資料夾");
            std::fs::write(path, content).expect("寫入黃金檔");
        }
    }
    let names: Vec<&str> = out.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        names,
        [
            "README.md",
            "main.st",
            "fb/fx_cylinder.body.st",
            "fb/fx_machine.body.st",
            "fb/fx_station.body.st",
            "tables/structs.csv",
            "tables/global_variables.csv",
            "tables/struct_initial_values.csv",
            "tables/fb_instances.csv",
            "tables/fb_interfaces.csv",
            "對照表.md",
            "symbols.csv",
        ]
    );
    for (name, content) in &out.files {
        assert_eq!(content, &read(&golden.join(name)), "{name}");
    }
}

#[test]
fn main_body_holds_the_lowered_statements_without_wrapper() {
    let out = ok();
    let main = file(&out, "main.st");
    assert!(main.contains("未經實機驗證"), "{main}");
    assert!(
        main.contains("fb_cyl1(lim_ext := plc1_X_CylExtLs"),
        "{main}"
    );
    for absent in ["machine_logic", "VAR", "FUNCTION_BLOCK", "PROGRAM", " AT "] {
        assert!(!main.contains(absent), "{absent}: {main}");
    }
}

#[test]
fn fb_body_is_the_sidecar_minus_declarations() {
    let out = ok();
    let source = read(&dir("fixtures/cyl_station/types/fx_cylinder.st"));
    let start = source.find("END_VAR\n\n//").expect("最後的宣告區") + "END_VAR\n\n".len();
    let end = source.find("END_FUNCTION_BLOCK").expect("結尾");
    assert_eq!(file(&out, "fb/fx_cylinder.body.st"), &source[start..end]);
}

#[test]
fn every_local_variable_is_listed_in_the_tables() {
    let out = ok();
    let csv = file(&out, "tables/fb_interfaces.csv");
    for row in [
        "fx_cylinder,VAR,req_ext,BOOL,,否",
        "fx_cylinder,VAR,req_ret,BOOL,,否",
        "fx_cylinder,VAR,tmr_ext,TON,,否",
        "fx_cylinder,VAR,tmr_ret,TON,,否",
        "fx_station,VAR,step,INT,,否",
        "fx_machine,VAR,start_prev,BOOL,,否",
    ] {
        assert!(csv.contains(row), "{row}\n{csv}");
        let cells = row.split(',').collect::<Vec<_>>().join(" | ");
        assert!(file(&out, "對照表.md").contains(&cells), "{cells}");
    }
}

#[test]
fn local_initial_values_arrays_and_retain_are_carried() {
    let catalog = catalog(&|name, t| {
        if name == "fx_station.st" {
            t.replace(
                "原點復歸中\nEND_VAR",
                "原點復歸中\n    start_prev : BOOL := TRUE;\n    buf : ARRAY[0..3] OF INT;\n    \
                 note : STRING[20] := 'a;b';\nEND_VAR\nVAR RETAIN\n    total : DINT := 5;\nEND_VAR",
            )
        } else {
            t
        }
    });
    let out = run(MACHINE, &catalog).expect("匯出");
    let csv = file(&out, "tables/fb_interfaces.csv");
    for row in [
        "fx_station,VAR,start_prev,BOOL,TRUE,否",
        "fx_station,VAR,buf,ARRAY[0..3] OF INT,,否",
        "fx_station,VAR,note,STRING[20],'a;b',否",
        "fx_station,VAR,total,DINT,5,是",
    ] {
        assert!(csv.contains(row), "{row}\n{csv}");
    }
    assert!(!file(&out, "fb/fx_station.body.st").contains("total : DINT"));
}

#[test]
fn unsupported_local_type_is_u25() {
    let catalog = catalog(&|name, t| {
        if name == "fx_station.st" {
            t.replace("step : INT;", "step : INT;\n    odd : NoSuchFb;")
        } else {
            t
        }
    });
    let e = errors(MACHINE, &catalog);
    assert!(
        e.contains("[U25]") && e.contains("odd") && e.contains("NoSuchFb"),
        "{e}"
    );
}

#[test]
fn unsupported_tag_type_is_u25() {
    let catalog = catalog(&|name, t| {
        if matches!(name, "fx_cylinder.yaml" | "fx_machine.yaml") {
            t.replace("type: int16", "type: uint16")
        } else {
            t
        }
    });
    let machine = MACHINE.replace("type: int16", "type: uint16");
    let e = errors(&machine, &catalog);
    assert!(
        e.contains("[U25]") && e.contains("tags[plc1.D_CylExtTime]"),
        "{e}"
    );
}

#[test]
fn nested_fb_deeper_than_8_fails() {
    let catalog = catalog(&|name, t| {
        if name == "fx_station.st" {
            // 自我巢狀：層數沒有上限。
            t.replace("step : INT;", "step : INT;\n    me : fx_station;")
        } else {
            t
        }
    });
    let e = errors(MACHINE, &catalog);
    assert!(e.contains("巢狀") && e.contains("上限 8"), "{e}");
}

#[test]
fn other_families_are_rejected() {
    let machine = MACHINE.replace("inovance_easy_tcp", "inovance_am_tcp");
    let catalog = catalog(&unchanged);
    if let Ok(model) = machine_model::load_checked(&machine, &catalog) {
        let e = joined(&export(&model.resolved, &catalog).expect_err("家族不支援"));
        assert!(e.contains("inovance_am_tcp"), "{e}");
    } else {
        // AM 家族不接受 D／M 位址時改用另一個家族。
        let e = errors(
            &MACHINE.replace("inovance_easy_tcp", "inovance_h3u_tcp"),
            &catalog,
        );
        assert!(e.contains("inovance_h3u_tcp"), "{e}");
    }
}

#[test]
fn element_like_local_name_is_an_error() {
    let catalog = catalog(&|name, t| {
        if name == "fx_station.st" {
            t.replace(
                "step : INT;",
                "step : INT;\n    D100 : INT;\n    _tmp : INT;",
            )
        } else {
            t
        }
    });
    let e = errors(MACHINE, &catalog);
    assert!(e.contains("D100") && e.contains("_tmp"), "{e}");
}

#[test]
fn warnings_cover_unlisted_timer_retain_mismatch_and_m0() {
    let machine = MACHINE.replace(
        "{ id: plc1.D_DoneCount, address: D0, type: int32,",
        "{ id: plc1.D_DoneCount, address: D0, type: int32, retain: true,",
    );
    let out = run(&machine, &catalog(&unchanged)).expect("匯出");
    let warnings = joined(&out.warnings);
    for needle in ["TON", "INT_TO_TIME", "plc1.D_DoneCount", "M0"] {
        assert!(warnings.contains(needle), "{needle}\n{warnings}");
        assert!(file(&out, "README.md").contains(needle), "{needle}");
    }
}

#[test]
fn every_table_and_document_says_unverified() {
    let out = ok();
    for (name, content) in &out.files {
        if name != "symbols.csv" && !name.starts_with("fb/") {
            assert!(content.contains("未經實機驗證"), "{name}");
        }
    }
}
