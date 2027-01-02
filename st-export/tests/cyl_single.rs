//! 四種單動氣缸標準類型與夾具機台（`st-export/tests/fixtures/cyl_single/`）的型別、旁檔與 ST 匯出測試。

use std::path::{Path, PathBuf};

use machine_model::catalog::UnitCatalog;
use machine_model::unit_type::{PinRef, WriteAction};
use st_export::dialect::OpenPlcSt;

const MACHINE: &str = include_str!("fixtures/cyl_single/machine.yaml");
const IDS: [&str; 6] = [
    "cylinder_single_2lim",
    "cylinder_single_lim_on",
    "cylinder_single_lim_off",
    "cylinder_single_0lim",
    "fx_single_station",
    "fx_single_machine",
];
const LOCAL_IDS: [&str; 2] = ["fx_single_station", "fx_single_machine"];

fn types_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cyl_single/types")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace('\r', "")
}

fn catalog() -> UnitCatalog {
    let yaml: Vec<(&str, String)> = LOCAL_IDS
        .iter()
        .map(|id| (*id, read(&types_dir().join(format!("{id}.yaml")))))
        .collect();
    let st: Vec<(&str, String)> = LOCAL_IDS
        .iter()
        .map(|id| (*id, read(&types_dir().join(format!("{id}.st")))))
        .collect();
    let yaml_refs: Vec<_> = yaml.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let st_refs: Vec<_> = st.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let (catalog, diags) = UnitCatalog::standard()
        .with_local(&yaml_refs)
        .expect("單動氣缸夾具類型檔應通過檢查");
    assert!(diags.is_empty(), "{diags:?}");
    let (catalog, st_diags) = catalog
        .with_st(&st_refs)
        .expect("單動氣缸夾具旁檔應通過 U21～U24");
    assert!(st_diags.is_empty(), "{st_diags:?}");
    catalog
}

#[test]
fn all_four_single_acting_cylinder_types_match_spec() {
    let cat = catalog();
    let c2 = cat.get("cylinder_single_2lim").expect("2lim");
    assert!(c2.field.input.get("lim_on").is_some());
    assert!(c2.field.input.get("lim_off").is_some());
    assert!(c2.field.output.get("valve").is_some());
    assert_eq!(c2.field.output.0.len(), 1);
    assert!(c2.ctrl.get("error_on").is_some());
    assert!(c2.ctrl.get("error_off").is_some());

    let con = cat.get("cylinder_single_lim_on").expect("lim_on");
    assert!(con.field.input.get("lim_on").is_some());
    assert!(con.field.input.get("lim_off").is_none());
    assert!(con.ctrl.get("error_on").is_some());
    assert!(con.ctrl.get("error_off").is_none());

    let coff = cat.get("cylinder_single_lim_off").expect("lim_off");
    assert!(coff.field.input.get("lim_on").is_none());
    assert!(coff.field.input.get("lim_off").is_some());
    assert!(coff.ctrl.get("error_on").is_none());
    assert!(coff.ctrl.get("error_off").is_some());

    let c0 = cat.get("cylinder_single_0lim").expect("0lim");
    assert!(c0.field.input.is_empty());
    assert!(c0.field.output.get("valve").is_some());
    assert!(c0.ctrl.get("error_on").is_none());
    assert!(c0.ctrl.get("error_off").is_none());
    assert!(c0.title.contains("無法偵測卡住"), "{}", c0.title);

    for id in [
        "cylinder_single_2lim",
        "cylinder_single_lim_on",
        "cylinder_single_lim_off",
        "cylinder_single_0lim",
    ] {
        let ty = cat.get(id).expect(id);
        for pin in ["man_on", "man_off"] {
            match ty.lookup(pin) {
                Some(PinRef::Ctrl(_, ctrl)) => {
                    assert_eq!(ctrl.action, Some(WriteAction::Pulse), "{id}.{pin}");
                }
                other => panic!("{id}.{pin} 應為 ctrl 接腳：{other:?}"),
            }
        }
        assert!(ty.ctrl.get("par_on_time").is_some(), "{id} 缺 par_on_time");
        assert!(
            ty.ctrl.get("par_off_time").is_some(),
            "{id} 缺 par_off_time"
        );
    }
}

#[test]
fn machine_exports_openplc_editor_and_inovance_without_errors() {
    let cat = catalog();
    let checked = machine_model::load_checked(MACHINE, &cat).expect("單動氣缸夾具機台應通過檢查");
    assert!(checked.warnings.is_empty(), "{:?}", checked.warnings);
    for tag in &checked.resolved.tags {
        if tag.id.ends_with("Valve") {
            assert_eq!(tag.polarity, None, "{} 不可用 polarity 反相輸出", tag.id);
        }
    }

    let openplc = st_export::export(&checked.resolved, &cat, &OpenPlcSt)
        .expect("OpenPLC ST 匯出應通過 U20 與 U25");
    let st = &openplc.iter().find(|(p, _)| p == "machine.st").unwrap().1;
    for id in IDS {
        assert!(st.contains(&format!("FUNCTION_BLOCK {id}")), "{id}");
    }

    let editor = st_export::openplc_editor::export(MACHINE, &cat, &OpenPlcSt)
        .expect("OpenPLC Editor 專案匯出應通過");
    assert!(
        editor
            .files
            .iter()
            .any(|(p, _)| p == "project/pous/function-blocks/cylinder_single_2lim.st")
    );

    let inovance = st_export::inovance::export(&checked.resolved, &cat)
        .expect("Inovance 匯出應通過 U20 與 U25");
    for id in IDS {
        assert!(
            inovance
                .files
                .iter()
                .any(|(p, _)| p == &format!("fb/{id}.body.st")),
            "{id}"
        );
    }
}
