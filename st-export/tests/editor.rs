//! `OpenPLC` Editor 專案匯出（Plan 4 階段 B2）。

use machine_model::catalog::UnitCatalog;
use machine_model::family::Family;
use machine_model::schema::MachineModel;
use st_export::dialect::OpenPlcSt;
use st_export::openplc_editor::export;

/// 與 `export.rs` 同一台機台，但字串 Tag 不綁 ST 接腳（綁定的字串無法放進 `%MW`）。
fn machine() -> String {
    include_str!("data/machine.yaml")
        .replace('\r', "")
        .replace("      msg_note: plc1.D_Note\n", "")
}

fn catalog() -> UnitCatalog {
    let types = [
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
    let yaml: Vec<(&str, &str)> = types.iter().map(|(id, y, _)| (*id, *y)).collect();
    // 旁檔前面的註解不得出現在 Editor 的 POU 檔開頭
    let st: Vec<(&str, String)> = types
        .iter()
        .filter(|(_, _, st)| !st.is_empty())
        .map(|(id, _, st)| (*id, format!("// 檔頭\n(* 說明 (* 巢狀 *) *)\n\n{st}")))
        .collect();
    let st: Vec<(&str, &str)> = st.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let (catalog, _) = UnitCatalog::from_sources(&yaml).expect("類型檔");
    catalog.with_st(&st).expect("旁檔").0
}

fn run(machine: &str) -> Vec<(String, String)> {
    export(machine, &catalog(), &OpenPlcSt).expect("匯出").files
}

fn errors(machine: &str) -> String {
    export(machine, &catalog(), &OpenPlcSt)
        .expect_err("應失敗")
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn file<'a>(files: &'a [(String, String)], name: &str) -> &'a str {
    &files
        .iter()
        .find(|(p, _)| p == name)
        .unwrap_or_else(|| panic!("缺少檔案 {name}"))
        .1
}

fn copy_of(files: &[(String, String)]) -> MachineModel {
    machine_model::load_checked(file(files, "machine.openplc.yaml"), &catalog())
        .expect("副本可載入");
    machine_model::parse(file(files, "machine.openplc.yaml")).expect("副本可解析")
}

fn addresses(model: &MachineModel) -> Vec<(&str, &str)> {
    model
        .tags
        .iter()
        .map(|t| (t.id.as_str(), t.address.as_str()))
        .collect()
}

#[test]
fn writes_the_project_layout() {
    let files = run(&machine());
    let mut names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "machine.openplc.yaml",
            "project/datatypes/ST_cell_root.dt",
            "project/datatypes/ST_clamp.dt",
            "project/datatypes/ST_clamp_station.dt",
            "project/datatypes/ST_lamp.dt",
            "project/devices/configuration.json",
            "project/devices/pin-mapping.json",
            "project/devices/servers/modbus.json",
            "project/pous/function-blocks/cell_root.st",
            "project/pous/function-blocks/clamp.st",
            "project/pous/function-blocks/clamp_station.st",
            "project/pous/function-blocks/machine_logic.st",
            "project/pous/programs/main.st",
            "project/project.json",
            "symbols.csv",
        ]
    );
    assert_eq!(files, run(&machine()), "輸出必須是決定性的");
}

#[test]
fn the_copy_uses_openplc_families_and_fresh_addresses() {
    let files = run(&machine());
    let copy = copy_of(&files);
    assert!(
        copy.machine
            .plcs
            .iter()
            .all(|p| p.family == Family::OpenplcTcp)
    );
    assert_eq!(
        addresses(&copy),
        [
            ("plc1.X_Ext", "%MX0.0"),
            ("plc1.Y_Ext", "%QX0.0"),
            ("plc1.M_Start", "%MX0.1"),
            ("plc1.M_Man", "%MX0.2"),
            ("plc1.M_AtExt", "%MX0.3"),
            ("plc1.M_Running", "%MX0.4"),
            ("plc1.D_Time", "%MW0"),
            ("plc1.D_Note", "%MW1"),
            ("plc1.M_Unused", "%MX0.5"),
        ]
    );
}

#[test]
fn addresses_are_shared_across_plcs_and_sized_by_type() {
    let text = machine()
        .replace(
            "    - { id: plc1, family: inovance_easy }\n",
            "    - { id: plc1, family: inovance_easy, diff_scope: [D] }\n    - { id: plc2, family: siemens_s7_1200 }\n",
        )
        .replace(
            "units:\n",
            "  - { id: plc2.Flags, address: DB1, type: 'bool[9]' }\n  - { id: plc2.Big, address: DB2, type: 'float32[2]' }\n  - { id: plc2.Wide, address: DB3, type: uint64 }\n  - { id: plc2.Next, address: DB4, type: int32 }\n  - { id: plc2.Bit, address: DB5, type: bool }\nunits:\n",
        );
    let files = run(&text);
    let copy = copy_of(&files);
    assert_eq!(
        addresses(&copy)[9..],
        [
            ("plc2.Flags", "%MX0.6"),
            ("plc2.Big", "%MD0"),
            ("plc2.Wide", "%ML0"),
            ("plc2.Next", "%MD2"),
            ("plc2.Bit", "%MX1.7"),
        ]
    );
    assert!(copy.machine.plcs.iter().all(|p| p.diff_scope.is_empty()));
    // 陣列與字串逐元素宣告定位全域變數
    let symbols = file(&files, "symbols.csv");
    for row in [
        "plc2_Flags_0,BOOL,%MX0.6,plc2.Flags",
        "plc2_Flags_8,BOOL,%MX1.6,plc2.Flags",
        "plc2_Big_1,REAL,%MD1,plc2.Big",
        "plc2_Wide,ULINT,%ML0,plc2.Wide",
        "plc1_D_Note_w0,WORD,%MW1,plc1.D_Note",
        "plc1_D_Note_w7,WORD,%MW8,plc1.D_Note",
    ] {
        assert!(symbols.lines().any(|l| l == row), "{row}\n{symbols}");
    }
}

#[test]
fn project_json_declares_located_globals() {
    let files = run(&machine());
    let json: serde_json::Value =
        serde_json::from_str(file(&files, "project/project.json")).expect("JSON");
    assert_eq!(json["meta"]["name"], "cell");
    assert_eq!(json["meta"]["type"], "plc-project");
    let resource = &json["data"]["configuration"]["resource"];
    assert_eq!(resource["tasks"][0]["interval"], "T#20ms");
    assert_eq!(resource["instances"][0]["program"], "main");
    let globals = resource["globalVariables"].as_array().expect("陣列");
    let find = |name: &str| globals.iter().find(|g| g["name"] == name).expect(name);
    let time = find("plc1_D_Time");
    assert_eq!(time["location"], "%MW0");
    assert_eq!(time["type"]["definition"], "base-type");
    assert_eq!(time["type"]["value"], "INT");
    assert_eq!(time["initialValue"], "3000");
    assert_eq!(time["flag"], "retain");
    assert_eq!(find("plc1_Y_Ext")["location"], "%QX0.0");
    assert!(find("plc1_Y_Ext").get("initialValue").is_none());
    // 沒有被任何接腳綁定的 Tag 也要定位，Modbus 才有儲存區
    assert_eq!(find("plc1_M_Unused")["location"], "%MX0.5");
}

#[test]
fn modbus_server_exposes_the_fixed_buffers() {
    let files = run(&machine());
    let json: serde_json::Value =
        serde_json::from_str(file(&files, "project/devices/servers/modbus.json")).expect("JSON");
    let config = &json["modbusSlaveConfig"];
    assert_eq!(config["enabled"], true);
    assert_eq!(config["port"], 502);
    let map = &config["bufferMapping"];
    assert_eq!(map["holdingRegisters"]["qwCount"], 1024);
    assert_eq!(map["holdingRegisters"]["mwCount"], 8192);
    assert_eq!(map["holdingRegisters"]["mdCount"], 4096);
    assert_eq!(map["holdingRegisters"]["mlCount"], 1024);
    assert_eq!(map["coils"]["qxBits"], 8192);
    assert_eq!(map["coils"]["mxBits"], 8192);
    assert_eq!(map["discreteInputs"]["ixBits"], 0);
    assert_eq!(map["inputRegisters"]["iwCount"], 0);
}

#[test]
fn pou_and_datatype_files_follow_the_editor_text_format() {
    let files = run(&machine());
    for (path, text) in &files {
        if let Some(name) = path
            .strip_prefix("project/pous/function-blocks/")
            .and_then(|p| p.strip_suffix(".st"))
        {
            assert!(
                text.starts_with(&format!("FUNCTION_BLOCK {name}\n")),
                "{path}:\n{text}"
            );
        }
    }
    let main = file(&files, "project/pous/programs/main.st");
    assert!(main.starts_with("(*\n"), "{main}");
    assert_eq!(main.matches("(*").count(), 1);
    assert!(main.contains("\nPROGRAM main\nVAR_EXTERNAL\n"), "{main}");
    assert!(main.contains("  logic : machine_logic;\n"), "{main}");
    assert_eq!(
        file(&files, "project/datatypes/ST_clamp_station.dt"),
        "TYPE\n  ST_clamp_station : STRUCT\n    at_busy : BOOL;\n    cmd_go : BOOL;\n  END_STRUCT;\nEND_TYPE\n"
    );
}

#[test]
fn a_string_bound_to_a_pin_cannot_be_exported() {
    let text = errors(include_str!("data/machine.yaml"));
    assert!(text.contains("EXPORT"), "{text}");
    assert!(text.contains("plc1.D_Note"), "{text}");
    assert!(text.contains("字串"), "{text}");
}

#[test]
fn running_out_of_addresses_is_reported() {
    // 非空語法的家族沒有範圍限制，17 個 bool[500] 超過 %MX 的 8192 個
    let extra: String = (0..17)
        .map(|i| format!("  - {{ id: plc2.B{i}, address: DB{i}, type: 'bool[500]' }}\n"))
        .collect::<Vec<_>>()
        .concat();
    let text = machine()
        .replace(
            "    - { id: plc1, family: inovance_easy }\n",
            "    - { id: plc1, family: inovance_easy }\n    - { id: plc2, family: siemens_s7_1200 }\n",
        )
        .replace("units:\n", &format!("{extra}units:\n"));
    let text = errors(&text);
    assert!(text.contains("%MX"), "{text}");
}
