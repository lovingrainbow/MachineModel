//! `openplc_tcp`（僅供驗證用）：`%` 位址解析、型別檢查與接腳規則。

mod common;

use common::{LEAF, MID, ROOT};
use machine_model::analyze;
use machine_model::catalog::UnitCatalog;
use machine_model::family::Family;
use machine_model::{address, load, parse};

fn doc(entries: &[&str]) -> String {
    format!(
        "schema_version: 2\nmachine:\n  id: m1\n  plcs:\n    - {{id: plc1, family: openplc_tcp}}\ntags:\n  - {}\n",
        entries.join("\n  - ")
    )
}

fn codes(entries: &[&str]) -> Vec<&'static str> {
    match load(&doc(entries)) {
        Ok(_) => vec![],
        Err(d) => d.iter().map(|x| x.code).collect(),
    }
}

fn tag(address: &str, ty: &str) -> String {
    format!("{{id: plc1.A, address: '{address}', type: '{ty}'}}")
}

#[test]
fn parses_percent_addresses() {
    let a = address::parse(Family::OpenplcTcp, "%MX1.3").unwrap();
    assert_eq!((a.class.name, a.number, a.bit), ("%MX", 11, None));
    let a = address::parse(Family::OpenplcTcp, "%md7").unwrap();
    assert_eq!((a.class.name, a.number, a.bit), ("%MD", 7, None));
    for bad in [
        "%IX0.0",
        "%IW0",
        "%MX0",
        "%MX0.8",
        "%MW0.1",
        "%MW8192",
        "%MX1024.0",
        "MW0",
        "D100",
        " %MW0",
        "%MW0 ",
    ] {
        assert!(address::parse(Family::OpenplcTcp, bad).is_err(), "{bad:?}");
    }
    // 其他家族不接受 `%`
    assert!(address::parse(Family::InovanceEasyTcp, "%MW0").is_err());
}

#[test]
fn every_class_accepts_only_its_own_types() {
    let types = [
        "bool", "int16", "uint16", "int32", "uint32", "int64", "uint64", "float32", "float64",
        "string:4",
    ];
    for (addr, allowed) in [
        ("%QX0.0", &["bool"][..]),
        ("%MX0.0", &["bool"][..]),
        ("%QW0", &["int16", "uint16"][..]),
        ("%MW0", &["int16", "uint16", "string:4"][..]),
        ("%MD0", &["int32", "uint32", "float32"][..]),
        ("%ML0", &["int64", "uint64", "float64"][..]),
    ] {
        for ty in types {
            let expected: &[&str] = if allowed.contains(&ty) { &[] } else { &["R19"] };
            assert_eq!(codes(&[&tag(addr, ty)]), expected, "{addr} {ty}");
        }
    }
}

#[test]
fn spans_are_counted_in_class_elements() {
    let ok = |a: (&str, &str), b: (&str, &str)| {
        codes(&[
            &format!("{{id: plc1.A, address: '{}', type: '{}'}}", a.0, a.1),
            &format!("{{id: plc1.B, address: '{}', type: '{}'}}", b.0, b.1),
        ])
    };
    let none = Vec::<&str>::new();
    // %MD／%ML 一個編號放一個值
    assert_eq!(ok(("%MD0", "float32"), ("%MD1", "float32")), none);
    assert_eq!(ok(("%ML0", "float64"), ("%ML1", "int64")), none);
    assert_eq!(ok(("%MD0", "float32[2]"), ("%MD1", "int32")), ["R8"]);
    assert_eq!(ok(("%MD0", "float32[2]"), ("%MD2", "int32")), none);
    // 字串在 %MW 佔多個字組
    assert_eq!(ok(("%MW0", "string:5"), ("%MW2", "int16")), ["R8"]);
    assert_eq!(ok(("%MW0", "string:5"), ("%MW3", "int16")), none);
    // 位元以線圈計
    assert_eq!(ok(("%MX0.6", "bool[3]"), ("%MX1.0", "bool")), ["R8"]);
    assert_eq!(ok(("%MX0.6", "bool[2]"), ("%MX1.0", "bool")), none);
    // 不同類別不重疊
    assert_eq!(ok(("%QX0.0", "bool"), ("%MX0.0", "bool")), none);
}

#[test]
fn spans_must_stay_inside_the_class() {
    let none = Vec::<&str>::new();
    assert_eq!(codes(&[&tag("%MX1023.7", "bool")]), none);
    assert_eq!(codes(&[&tag("%MX1023.7", "bool[2]")]), ["R18"]);
    assert_eq!(codes(&[&tag("%MD4095", "float32")]), none);
    assert_eq!(codes(&[&tag("%MD4095", "float32[2]")]), ["R18"]);
}

#[test]
fn polarity_is_allowed_on_simulated_bool_inputs() {
    assert_eq!(
        codes(&["{id: plc1.A, address: '%MX0.0', type: bool, polarity: NC}"]),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes(&["{id: plc1.A, address: '%MW0', type: int16, polarity: NC}"]),
        ["R24"]
    );
}

fn pin_codes(i1: &str, o1: &str) -> Vec<&'static str> {
    let catalog = UnitCatalog::from_sources(&[("leaf", LEAF), ("mid", MID), ("root", ROOT)])
        .expect("測試目錄必須有效")
        .0;
    let leaf2 = "{id: leaf2, type: leaf, type_version: 1, bind: {i1: plc1.I2, o1: plc1.O2, error_e: plc1.E2}}";
    let text = format!(
        "{}units:\n  - {{id: machine, type: root, type_version: 1, bind: {{m: mid1}}}}\n  - {{id: mid1, type: mid, type_version: 1, bind: {{a: leaf1, b: leaf2}}}}\n  - {{id: leaf1, type: leaf, type_version: 1, bind: {{i1: plc1.I1, o1: plc1.O1, error_e: plc1.E1}}}}\n  - {leaf2}\n",
        doc(&[
            &format!("{{id: plc1.I1, address: '{i1}', type: bool}}"),
            &format!("{{id: plc1.O1, address: '{o1}', type: bool}}"),
            "{id: plc1.E1, address: '%MX9.0', type: bool}",
            "{id: plc1.I2, address: '%MX9.1', type: bool}",
            "{id: plc1.O2, address: '%QX9.0', type: bool}",
            "{id: plc1.E2, address: '%MX9.2', type: bool}",
        ])
    );
    let model = parse(&text).expect("測試資料必須能解析");
    analyze::check_pins(&model, &catalog)
        .iter()
        .map(|d| d.code)
        .collect()
}

#[test]
fn field_pins_use_openplc_classes() {
    // %IX 經 Modbus 唯讀、模擬輸入必須放 %MX／%QX
    assert_eq!(pin_codes("%MX0.0", "%QX0.0"), Vec::<&str>::new());
    assert_eq!(pin_codes("%QX0.1", "%QX0.0"), Vec::<&str>::new());
    // 實體輸出仍只能是 %Q
    assert_eq!(pin_codes("%MX0.0", "%MX0.1"), ["U4"]);
}

#[test]
fn a_32_bit_physical_output_may_use_md() {
    // runtime 沒有 `%QD`
    let ty = "id: heater\nversion: 1\ntitle: H\nfield:\n  out:\n    power: { type: float32 }\n";
    let catalog = UnitCatalog::from_sources(&[("heater", ty)])
        .expect("類型")
        .0;
    let text = format!(
        "{}units:\n  - {{id: machine, type: heater, type_version: 1, bind: {{power: plc1.P}}}}\n",
        doc(&["{id: plc1.P, address: '%MD0', type: float32}"])
    );
    let model = parse(&text).expect("解析");
    assert_eq!(analyze::check_pins(&model, &catalog), []);
}
