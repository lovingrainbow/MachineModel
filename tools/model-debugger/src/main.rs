use eframe::egui;

mod app;
mod io_import;
mod model;
mod type_editor;

use app::ModelDebuggerApp;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_maximized(true)
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("MachineModel Debugger & Studio v2"),
        ..Default::default()
    };

    eframe::run_native(
        "MachineModel Studio",
        native_options,
        Box::new(|cc| {
            setup_custom_fonts(&cc.egui_ctx);
            Ok(Box::new(ModelDebuggerApp::default()))
        }),
    )
}

fn setup_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let candidates = [
        // Windows system fonts
        "C:\\Windows\\Fonts\\msjh.ttc", // Microsoft JhengHei (微軟正黑體)
        "C:\\Windows\\Fonts\\msjhbd.ttc", // Microsoft JhengHei Bold
        "C:\\Windows\\Fonts\\msjhl.ttc", // Microsoft JhengHei Light
        "C:\\Windows\\Fonts\\msyh.ttc", // Microsoft YaHei (微軟雅黑)
        "C:\\Windows\\Fonts\\msyhbd.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc", // SimSun
        "C:\\Windows\\Fonts\\simhei.ttf", // SimHei
        // WSL mapped paths
        "/mnt/c/Windows/Fonts/msjh.ttc",
        "/mnt/c/Windows/Fonts/msjhbd.ttc",
        "/mnt/c/Windows/Fonts/msjhl.ttc",
        "/mnt/c/Windows/Fonts/msyh.ttc",
        "/mnt/c/Windows/Fonts/msyhbd.ttc",
        "/mnt/c/Windows/Fonts/simsun.ttc",
        "/mnt/c/Windows/Fonts/simhei.ttf",
        // Linux system fonts
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.otf",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        // macOS system fonts
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/Library/Fonts/Arial Unicode.ttf",
    ];

    let mut loaded = false;
    for path in &candidates {
        if let Ok(font_data) = std::fs::read(path) {
            fonts.font_data.insert(
                "cjk_fallback".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(font_data)),
            );

            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.insert(0, "cjk_fallback".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push("cjk_fallback".to_owned());
            }
            loaded = true;
            break;
        }
    }

    if !loaded {
        eprintln!(
            "⚠️ 警告：未能載入系統 CJK 中文字型，請確認系統已安裝微軟正黑體、微軟雅黑、Noto Sans CJK 或 DroidSansFallback"
        );
    }

    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (
            egui::TextStyle::Heading,
            egui::FontId::new(20.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Name("Subheading".into()),
            egui::FontId::new(17.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Body,
            egui::FontId::new(15.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            egui::FontId::new(14.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::new(14.0, egui::FontFamily::Monospace),
        ),
        (
            egui::TextStyle::Small,
            egui::FontId::new(12.5, egui::FontFamily::Proportional),
        ),
    ]
    .into();
    ctx.set_style(style);
    ctx.set_zoom_factor(1.15);
}

#[cfg(test)]
mod tests {
    use crate::io_import::{generate_inovance_easy_preset, parse_delimited, parse_yaml_tags};
    use crate::model::ProjectModel;

    #[test]
    fn test_cjk_font_loading() {
        let ctx = eframe::egui::Context::default();
        super::setup_custom_fonts(&ctx);
        let _ = ctx.run(eframe::egui::RawInput::default(), |ctx| {
            let font_id = eframe::egui::FontId::proportional(14.0);
            let galley = ctx.fonts(|f| {
                f.layout_no_wrap(
                    "中文標籤測試".to_string(),
                    font_id,
                    eframe::egui::Color32::WHITE,
                )
            });
            println!("galley text: {}, size: {:?}", galley.text(), galley.size());
            assert_ne!(galley.rows.len(), 0);
        });
    }

    #[test]
    fn test_textedit_enter_retains_focus_with_return_key_none() {
        let ctx = eframe::egui::Context::default();
        let mut text = "測試標籤".to_string();

        // 1. First frame: focus the widget
        let _ = ctx.run(eframe::egui::RawInput::default(), |ctx| {
            eframe::egui::CentralPanel::default().show(ctx, |ui| {
                let resp = ui.add(
                    eframe::egui::TextEdit::singleline(&mut text)
                        .id_salt("lbl_test")
                        .return_key(None),
                );
                resp.request_focus();
            });
        });

        // 2. Second frame: simulate pressing Enter key (as sent by IME candidate confirmation)
        let mut raw_input = eframe::egui::RawInput::default();
        raw_input.events.push(eframe::egui::Event::Key {
            key: eframe::egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: eframe::egui::Modifiers::NONE,
        });

        let _ = ctx.run(raw_input, |ctx| {
            eframe::egui::CentralPanel::default().show(ctx, |ui| {
                let resp = ui.add(
                    eframe::egui::TextEdit::singleline(&mut text)
                        .id_salt("lbl_test")
                        .return_key(None),
                );
                // With return_key(None), it MUST NOT lose focus!
                assert!(
                    !resp.lost_focus(),
                    "return_key(None) should prevent losing focus on Enter"
                );
                assert!(resp.has_focus(), "Widget should retain focus after Enter");
            });
        });
    }

    #[test]
    fn test_demo_project_loads_and_passes_validation() {
        let p = ProjectModel::demo();
        let (res, yaml) = p.validate();
        assert!(
            res.is_ok(),
            "示範專案必須通過驗證：{:?}\nYAML:\n{}",
            res.err(),
            yaml
        );
        let checked = res.unwrap();
        assert_eq!(checked.resolved.machine_id, "demo");
        assert_eq!(checked.resolved.units.len(), 3);
        assert_eq!(checked.resolved.tags.len(), 13);
    }

    #[test]
    fn test_csv_import_and_preset() {
        let csv_data = "address,id,type,label\nX0,Sens1,bool,入口開關\nY0,Valve1,bool,主閥\nD100,Speed,int16,轉速設定";
        let tags = parse_delimited(csv_data, "plc1").expect("CSV 應可成功解析");
        assert_eq!(tags.len(), 3);
        assert_eq!(tags[0].id, "plc1.Sens1");
        assert_eq!(tags[0].address, "X0");
        assert_eq!(tags[0].ty, "bool");
        assert_eq!(tags[0].label.as_deref(), Some("入口開關"));

        let preset = generate_inovance_easy_preset("plc1");
        assert_ne!(preset.len(), 0);
        assert!(preset.iter().any(|t| t.address == "X00"));
        assert!(preset.iter().any(|t| t.address == "Y00"));
    }

    #[test]
    fn test_yaml_tags_import() {
        let yaml_data = "- { id: plc1.X20, address: X20, type: bool, label: 原點 }\n- { id: plc1.Y20, address: Y20, type: bool }";
        let tags = parse_yaml_tags(yaml_data).expect("YAML tags 應可解析");
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].id, "plc1.X20");
        assert_eq!(tags[1].address, "Y20");
    }

    #[test]
    fn test_unit_crud_and_binding() {
        let mut p = ProjectModel::demo();
        assert_eq!(p.units.len(), 3);

        // 新增 Unit
        p.add_unit("cyl2".to_string(), "cylinder_double".to_string(), 2);
        assert_eq!(p.units.len(), 4);
        let cyl2 = p.units.iter().find(|u| u.id == "cyl2").unwrap();
        assert!(cyl2.bind.contains_key("lim_ext"));
        assert!(cyl2.bind.contains_key("valve_ext"));

        // 重新命名 Unit
        p.rename_unit("cyl2", "cyl2_renamed");
        assert!(p.units.iter().any(|u| u.id == "cyl2_renamed"));
        assert!(!p.units.iter().any(|u| u.id == "cyl2"));

        // 刪除 Unit
        p.delete_unit("cyl2_renamed");
        assert_eq!(p.units.len(), 3);
    }

    #[test]
    fn test_project_new_empty_and_roundtrip() {
        use machine_model::family::Family;

        let mut p = ProjectModel::new_empty(
            "test_machine",
            Some("測試機台".to_string()),
            Family::MelsecFxSerialTcp,
        );
        assert_eq!(p.machine_id, "test_machine");
        assert_eq!(p.machine_title.as_deref(), Some("測試機台"));
        assert_eq!(p.plcs.len(), 1);
        assert_eq!(p.plcs[0].family, Family::MelsecFxSerialTcp);
        assert_eq!(p.units.len(), 0);
        assert_eq!(p.tags.len(), 0);

        // 新增一個 Unit
        p.add_unit("sensor1".to_string(), "photoelectric_sensor".to_string(), 1);
        assert_eq!(p.units.len(), 1);

        // 匯出成 YAML 字串
        let yaml = p.to_yaml_string();
        assert!(yaml.contains("id: test_machine"));
        assert!(yaml.contains("family: melsec_fx_serial_tcp"));
        assert!(yaml.contains("type: photoelectric_sensor"));

        // 讀回 YAML
        let loaded = ProjectModel::from_yaml_str(&yaml, p.catalog.clone())
            .expect("YAML 應可還原為 ProjectModel");
        assert_eq!(loaded.machine_id, "test_machine");
        assert_eq!(loaded.machine_title.as_deref(), Some("測試機台"));
        assert_eq!(loaded.plcs[0].family, Family::MelsecFxSerialTcp);
        assert_eq!(loaded.units.len(), 1);
        assert_eq!(loaded.units[0].id, "sensor1");
    }

    #[test]
    fn test_unit_type_draft_roundtrip_and_validation() {
        use crate::type_editor::{CtrlPinDraft, FieldPinDraft, UnitTypeDraft};

        let mut draft = UnitTypeDraft::new_empty("feeder_v1");
        draft.title = "震動送料機".to_string();
        draft.field_in.push(FieldPinDraft {
            name: "sens_empty".to_string(),
            ty: "bool".to_string(),
            required: true,
            label: "缺料檢知".to_string(),
            unit: String::new(),
        });
        draft.field_out.push(FieldPinDraft {
            name: "act_motor".to_string(),
            ty: "bool".to_string(),
            required: true,
            label: "震動馬達輸出".to_string(),
            unit: String::new(),
        });
        draft.ctrl.push(CtrlPinDraft {
            prefix: "cmd".to_string(),
            suffix: "feed".to_string(),
            ty: "bool".to_string(),
            label: "啟動送料".to_string(),
            unit: String::new(),
            min: String::new(),
            max: String::new(),
            default_val: String::new(),
            message: String::new(),
            priority: None,
            action: None,
            values: None,
        });
        draft.ctrl.push(CtrlPinDraft {
            prefix: "error".to_string(),
            suffix: "jammed".to_string(),
            ty: "bool".to_string(),
            label: "卡料異常".to_string(),
            unit: String::new(),
            min: String::new(),
            max: String::new(),
            default_val: String::new(),
            message: "震動送料機卡料警報".to_string(),
            priority: None,
            action: None,
            values: None,
        });

        // 檢核 SC2 / SC3 規範
        let val_res = draft.validate();
        assert!(val_res.is_ok(), "Draft 應通過核心驗證：{:?}", val_res.err());

        // 轉換為 YAML 並反向解析
        let yaml = draft.to_yaml_string();
        assert!(yaml.contains("id: feeder_v1"));
        assert!(yaml.contains("sens_empty: { type: bool"));
        assert!(yaml.contains("act_motor: { type: bool"));
        assert!(yaml.contains("cmd_feed: { label: \"啟動送料\" }"));
        assert!(
            yaml.contains("error_jammed: { message: \"震動送料機卡料警報\", label: \"卡料異常\" }")
        );

        let parsed_draft =
            UnitTypeDraft::from_yaml_str(&yaml).expect("產生的 YAML 應可正確還原為 Draft");
        assert_eq!(parsed_draft.id, "feeder_v1");
        assert_eq!(parsed_draft.title, "震動送料機");
        assert_eq!(parsed_draft.field_in.len(), 2);
        assert_eq!(parsed_draft.field_out.len(), 2);
    }

    #[test]
    fn test_custom_type_crud_and_dependency_guard() {
        use crate::type_editor::UnitTypeDraft;

        let mut p = ProjectModel::demo();

        // 1. 核心標準類型不可刪除
        assert!(ProjectModel::is_standard_type("cylinder_double"));
        let del_std = p.delete_custom_type("cylinder_double");
        assert!(del_std.is_err(), "標準類型應不可被刪除");

        // 2. 複製標準類型為自訂類型
        let std_cyl = p.catalog.get("cylinder_double").unwrap();
        let mut draft = UnitTypeDraft::from_unit_type(std_cyl);
        draft.id = "custom_cylinder".to_string();
        draft.title = "自訂汽缸".to_string();

        let yaml = draft.to_yaml_string();
        let save_res = p.save_custom_type("custom_cylinder", &yaml);
        assert!(
            save_res.is_ok(),
            "自訂類型應能成功儲存：{:?}",
            save_res.err()
        );

        assert!(!ProjectModel::is_standard_type("custom_cylinder"));
        assert!(p.catalog.get("custom_cylinder").is_some());

        // 3. 在專案中新增使用該自訂類型的 Unit
        p.add_unit("cyl_custom_1".to_string(), "custom_cylinder".to_string(), 1);
        let in_use = p.units_using_type("custom_cylinder");
        assert_eq!(in_use, vec!["cyl_custom_1".to_string()]);

        // 4. 正在使用中的自訂類型防刪保護
        let del_in_use = p.delete_custom_type("custom_cylinder");
        assert!(del_in_use.is_err(), "使用中的類型應受保護不可刪除");
        assert!(del_in_use.unwrap_err().contains("cyl_custom_1"));

        // 5. 移除該 Unit 後即可順利刪除
        p.delete_unit("cyl_custom_1");
        assert_eq!(p.units_using_type("custom_cylinder").len(), 0);

        let del_ok = p.delete_custom_type("custom_cylinder");
        assert!(del_ok.is_ok(), "無 Unit 引用時自訂類型應可成功刪除");
        assert!(p.catalog.get("custom_cylinder").is_none());
    }

    #[test]
    fn test_standard_type_local_override_and_revert() {
        use crate::type_editor::UnitTypeDraft;

        let mut p = ProjectModel::demo();
        assert!(!p.is_local_override("cylinder_double"));

        // 1. 本地覆蓋 cylinder_double（修改 title 與接腳）
        let std_cyl = p.catalog.get("cylinder_double").unwrap();
        let mut draft = UnitTypeDraft::from_unit_type(std_cyl);
        draft.title = "雙作用氣缸（廠區特化覆蓋版）".to_string();

        let yaml = draft.to_yaml_string();
        let save_res = p.save_custom_type("cylinder_double", &yaml);
        assert!(
            save_res.is_ok(),
            "覆蓋標準類型應能成功：{:?}",
            save_res.err()
        );

        assert!(ProjectModel::is_standard_type("cylinder_double"));
        assert!(p.is_local_override("cylinder_double"));
        assert_eq!(
            p.catalog.get("cylinder_double").unwrap().title,
            "雙作用氣缸（廠區特化覆蓋版）"
        );

        // 2. 重設回原始核心標準
        let rev_res = p.revert_standard_override("cylinder_double");
        assert!(rev_res.is_ok(), "重設標準類型應能成功：{:?}", rev_res.err());
        assert!(!p.is_local_override("cylinder_double"));
        assert_eq!(
            p.catalog.get("cylinder_double").unwrap().title,
            "雙作用氣缸"
        );
    }

    #[test]
    fn test_tag_scan_rate_roundtrip() {
        use machine_model::schema::Scan;

        let mut p = ProjectModel::demo();
        // 尋找第一個 tag 並調整 scan rate 為 Fast
        p.tags[0].scan = Some(Scan::Fast);
        p.tags[1].scan = Some(Scan::Slow);

        let yaml = p.to_yaml_string();
        assert!(yaml.contains("scan: fast"));
        assert!(yaml.contains("scan: slow"));

        // 讀回驗證
        let loaded = ProjectModel::from_yaml_str(&yaml, p.catalog.clone())
            .expect("YAML 包含 scan rate 應能正確解析");
        assert_eq!(loaded.tags[0].scan, Some(Scan::Fast));
        assert_eq!(loaded.tags[1].scan, Some(Scan::Slow));
    }

    #[test]
    fn test_multi_plc_management() {
        use crate::model::TagConfig;
        use machine_model::family::Family;

        let mut p = ProjectModel::demo();
        assert_eq!(p.plcs.len(), 1);
        assert_eq!(p.next_available_plc_id(), "plc2");

        // 1. 新增非法 ID 應失敗
        assert!(
            p.add_plc("plc_two".to_string(), Family::SiemensS7_1200)
                .is_err()
        );
        assert!(
            p.add_plc("plc1".to_string(), Family::SiemensS7_1200)
                .is_err()
        );

        // 2. 成功新增 plc2
        assert!(
            p.add_plc("plc2".to_string(), Family::SiemensS7_1200)
                .is_ok()
        );
        assert_eq!(p.plcs.len(), 2);
        assert_eq!(p.next_available_plc_id(), "plc3");

        // 3. 在 plc2 上掛載 Tag
        p.tags.push(TagConfig {
            id: "plc2.DB1_0".to_string(),
            address: "DB1.DBX0.0".to_string(),
            ty: "bool".to_string(),
            label: Some("S7 測試點位".to_string()),
            description: None,
            polarity: None,
            safety_monitor: None,
            scan: None,
            unit: None,
            min: None,
            max: None,
            default: None,
            spare: None,
        });

        // 4. 有 Tag 引用時刪除 plc2 應受防呆保護而失敗
        let del_blocked = p.delete_plc("plc2");
        assert!(del_blocked.is_err());

        // 5. 移除該 Tag 後應可順利刪除 plc2
        p.tags.pop();
        let del_ok = p.delete_plc("plc2");
        assert!(del_ok.is_ok());
        assert_eq!(p.plcs.len(), 1);

        // 6. 僅剩一台 PLC 時不可刪除
        let del_last = p.delete_plc("plc1");
        assert!(del_last.is_err());
    }

    #[test]
    fn test_unsaved_changes_dirty_flag_and_workflow() {
        use crate::ModelDebuggerApp;
        use crate::app::PendingAction;
        use eframe::egui::Context;

        let mut app = ModelDebuggerApp::default();
        let ctx = Context::default();

        // 1. 初始狀態乾淨
        assert!(!app.is_dirty(), "初始 App 應為乾淨無修改狀態");

        // 2. 修改機台 ID 應變為髒狀態
        app.project.machine_id = "modified_machine".to_string();
        assert!(app.is_dirty(), "修改機台 ID 後應為 dirty");

        // 3. mark_clean 後應恢復乾淨
        app.mark_clean();
        assert!(!app.is_dirty(), "mark_clean 後應為 clean");

        // 4. 修改 Tag 應變為髒狀態
        app.project.tags[0].address = "D999".to_string();
        assert!(app.is_dirty(), "修改 Tag 位址後應為 dirty");

        // 5. 在髒狀態下請求「關閉專案」動作，應攔截並打開未存檔確認彈窗
        app.request_action(PendingAction::CloseProject, &ctx);
        assert!(app.show_unsaved_changes_modal, "應彈出未儲存變更彈窗");
        assert_eq!(app.pending_action, Some(PendingAction::CloseProject));

        // 6. 模擬「取消」：清空 pending_action 並關閉彈窗，但專案維持原樣
        app.show_unsaved_changes_modal = false;
        app.pending_action = None;
        assert_eq!(app.project.tags[0].address, "D999");
        assert!(app.is_dirty());

        // 7. 模擬「不儲存 (放棄變更)」：執行 pending_action
        app.execute_pending_action(PendingAction::CloseProject, &ctx);
        assert!(!app.is_dirty(), "執行關閉專案後應重設為乾淨狀態");
        assert_eq!(app.project.machine_id, "machine_01");
        assert!(app.project.tags.is_empty(), "空白新專案初始無 Tag");

        // 8. 測試修改 custom_type_sources
        app.project.custom_type_sources.push((
            "custom.yaml".to_string(),
            "id: custom\nversion: 1\nfield: {}\nctrl: {}\nparts: {}".to_string(),
        ));
        assert!(app.is_dirty(), "新增自訂類型 YAML 後應為 dirty");
        app.mark_clean();
        assert!(!app.is_dirty());
    }

    #[test]
    fn test_unit_and_type_clone_features() {
        let mut p = ProjectModel::demo();

        // 1. 複製 Unit 實例（包含型別、版本與綁定設定）
        assert!(p.units.iter().any(|u| u.id == "cyl1"));
        let cloned_id = p.clone_unit("cyl1").expect("複製 Unit 實例應成功");
        assert_eq!(cloned_id, "cyl1_copy");
        let orig = p.units.iter().find(|u| u.id == "cyl1").unwrap();
        let clone = p.units.iter().find(|u| u.id == "cyl1_copy").unwrap();
        assert_eq!(clone.ty, orig.ty);
        assert_eq!(clone.type_version, orig.type_version);
        assert_eq!(clone.bind, orig.bind);

        // 再複製一次應自動遞增序號（cyl1_copy2）
        let cloned_id_2 = p.clone_unit("cyl1").expect("再次複製應成功");
        assert_eq!(cloned_id_2, "cyl1_copy2");

        // 2. 測試自訂類型與覆蓋類型的 clone 操作 (TypeEditorModalState::open_clone)
        let mut state = crate::type_editor::TypeEditorModalState::default();
        let std_ut = p.catalog.get("cylinder_double").unwrap();
        state.open_clone(std_ut);
        assert!(state.is_open);
        assert!(state.is_new);
        assert_eq!(state.draft.id, "cylinder_double_custom");
        assert!(state.draft.title.contains("自訂複製版"));
        assert!(
            state.draft.validate().is_ok(),
            "複製後的自訂類型草稿應通過驗證"
        );
    }

    #[test]
    fn test_alarm_message_chinese_and_punctuation_handling() {
        use crate::type_editor::{CtrlPinDraft, UnitTypeDraft};

        let mut draft = UnitTypeDraft {
            id: "custom_feeder_alarm".to_string(),
            title: "自訂震動送料機（含中文特殊警報）".to_string(),
            ..Default::default()
        };
        draft.ctrl.push(CtrlPinDraft {
            prefix: "error".to_string(),
            suffix: "jammed".to_string(),
            ty: "bool".to_string(),
            label: "卡料異常：料斗堵塞".to_string(),
            unit: String::new(),
            min: String::new(),
            max: String::new(),
            default_val: String::new(),
            // 包含全形冒號、全形逗點、括號、空白等中文字元
            message: "異常：送料機卡料，請檢查進料通道（手動排除後復歸）".to_string(),
            priority: None,
            action: None,
            values: None,
        });

        // 1. 驗證草稿驗證通過
        let val_res = draft.validate();
        assert!(
            val_res.is_ok(),
            "含中文全形標點之警報訊息應能順利通過驗證：{:?}",
            val_res.err()
        );

        // 2. 轉為 YAML 字串檢查標準引號轉義
        let yaml = draft.to_yaml_string();
        assert!(
            yaml.contains("error_jammed: { message: \"異常：送料機卡料，請檢查進料通道（手動排除後復歸）\", label: \"卡料異常：料斗堵塞\" }"),
            "YAML 應將中文與標點正確輸出為引號跳脫字串：\n{yaml}"
        );

        // 3. 反向解析應 100% 還原
        let restored = UnitTypeDraft::from_yaml_str(&yaml).expect("產生的 YAML 應能正確解析");
        let jammed = restored
            .ctrl
            .iter()
            .find(|p| p.suffix == "jammed")
            .expect("應包含 error_jammed 腳位");
        assert_eq!(
            jammed.message,
            "異常：送料機卡料，請檢查進料通道（手動排除後復歸）"
        );
        assert_eq!(jammed.label, "卡料異常：料斗堵塞");
    }

    #[test]
    fn test_disk_save_and_load_roundtrip_with_custom_types() {
        use crate::type_editor::UnitTypeDraft;

        let temp_dir = std::env::temp_dir().join(format!(
            "model_debugger_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let machine_file = temp_dir.join("machine.yaml");

        let mut p = ProjectModel::demo();

        // 1. 新增自訂 Unit 類型並寫入磁碟
        let std_cyl = p.catalog.get("cylinder_double").unwrap();
        let mut draft = UnitTypeDraft::from_unit_type(std_cyl);
        draft.id = "custom_feeder_disk".to_string();
        draft.title = "磁碟測試自訂送料機".to_string();
        let yaml = draft.to_yaml_string();

        let save_type_res =
            p.save_custom_type_to_disk("custom_feeder_disk", &yaml, Some(&temp_dir));
        assert!(save_type_res.is_ok(), "儲存自訂類型至磁碟應成功");
        let expected_type_file = temp_dir.join("types").join("custom_feeder_disk.yaml");
        assert!(expected_type_file.exists(), "types/ 目錄下應產生實體檔案");

        // 2. 將專案連同自訂類型寫入磁碟
        p.add_unit("feeder_1".to_string(), "custom_feeder_disk".to_string(), 1);
        let save_proj_res = p.save_to_disk(machine_file.to_str().unwrap());
        assert!(save_proj_res.is_ok(), "儲存專案至磁碟應成功");
        assert!(machine_file.exists(), "machine.yaml 應存在");

        // 3. 從磁碟載入專案：應自動載入同層 types/ 內的 custom_feeder_disk
        let loaded =
            ProjectModel::load_from_disk(machine_file.to_str().unwrap()).expect("從磁碟載入應成功");
        assert_eq!(loaded.machine_id, "demo");
        assert!(loaded.catalog.get("custom_feeder_disk").is_some());
        assert_eq!(
            loaded.catalog.get("custom_feeder_disk").unwrap().title,
            "磁碟測試自訂送料機"
        );
        assert_eq!(loaded.custom_type_sources.len(), 1);
        assert_eq!(loaded.custom_type_sources[0].0, "custom_feeder_disk.yaml");
        assert!(
            loaded
                .units
                .iter()
                .any(|u| u.id == "feeder_1" && u.ty == "custom_feeder_disk")
        );

        // 4. 測試刪除 Unit 後驗證專案通過
        let mut loaded = loaded;
        loaded.delete_unit("feeder_1");
        let (val_res, _) = loaded.validate();
        assert!(
            val_res.is_ok(),
            "demo 專案在包含自訂類型庫時應通過驗證：{:?}",
            val_res.err()
        );

        // 5. 測試刪除自訂類型與實體檔案
        let del_res = loaded.delete_custom_type_from_disk("custom_feeder_disk", Some(&temp_dir));
        assert!(del_res.is_ok(), "刪除自訂類型應成功");
        assert!(!expected_type_file.exists(), "磁碟實體檔案應一併被移除");

        // 清理暫存目錄
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_type_editor_preserves_values_and_action_on_save() {
        use crate::type_editor::{TypeEditorModalState, UnitTypeDraft};
        use machine_model::unit_type::{WriteAction, parse_unit_type};

        let raw = "\
id: custom_mode_ctrl
version: 1
title: 模式控制器
ctrl:
  man_start: { type: bool, action: pulse, label: 啟動 }
  man_mode:
    type: int16
    label: 運轉模式
    values:
      0: 停止
      2: 自動
      5: 手動
  at_state:
    type: int16
    values:
      0: 停止
      1: 原點復歸
      4: \"異常：急停\"
parts: {}
";
        let ut = parse_unit_type("custom_mode_ctrl.yaml", raw).unwrap();

        // 1. 經由 TypeEditorModalState 開啟編輯並改標題、切換分頁後儲存
        let mut modal = TypeEditorModalState::default();
        modal.open_edit(&ut);
        modal.draft.title = "模式控制器（已編輯）".to_string();
        modal.sync_form_to_yaml();
        assert!(
            modal.validation_errors.is_empty(),
            "編輯後應通過驗證：{:?}",
            modal.validation_errors
        );
        modal.sync_yaml_to_form().unwrap();
        modal.sync_form_to_yaml();

        // 2. 寫入磁碟並重新載入，確認 values 與 action 完全保留
        let temp_dir = std::env::temp_dir().join(format!(
            "model_debugger_values_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let machine_file = temp_dir.join("machine.yaml");

        let mut p = ProjectModel::demo();
        p.save_custom_type_to_disk("custom_mode_ctrl", &modal.raw_yaml, Some(&temp_dir))
            .expect("儲存含 values 的自訂類型應成功");
        p.save_to_disk(machine_file.to_str().unwrap())
            .expect("儲存專案應成功");

        let loaded = ProjectModel::load_from_disk(machine_file.to_str().unwrap())
            .expect("重新載入專案應成功");
        let reloaded_ut = loaded.catalog.get("custom_mode_ctrl").unwrap();
        assert_eq!(reloaded_ut.title, "模式控制器（已編輯）");
        assert_eq!(
            reloaded_ut.ctrl.get("man_start").unwrap().action,
            Some(WriteAction::Pulse)
        );
        let man_mode_vals = reloaded_ut
            .ctrl
            .get("man_mode")
            .unwrap()
            .values
            .as_ref()
            .expect("man_mode 的 values 不應遺失");
        assert_eq!(man_mode_vals.get(&0).map(String::as_str), Some("停止"));
        assert_eq!(man_mode_vals.get(&2).map(String::as_str), Some("自動"));
        assert_eq!(man_mode_vals.get(&5).map(String::as_str), Some("手動"));

        let at_state_vals = reloaded_ut
            .ctrl
            .get("at_state")
            .unwrap()
            .values
            .as_ref()
            .expect("at_state 的 values 不應遺失");
        assert_eq!(at_state_vals.get(&1).map(String::as_str), Some("原點復歸"));
        assert_eq!(
            at_state_vals.get(&4).map(String::as_str),
            Some("異常：急停")
        );

        // 也確認 UnitTypeDraft::from_yaml_str 往返一致
        let roundtrip = UnitTypeDraft::from_yaml_str(&modal.raw_yaml).unwrap();
        assert_eq!(roundtrip.ctrl.len(), 3);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_type_editor_preserves_error_priority() {
        use crate::type_editor::UnitTypeDraft;
        let raw = "\
id: custom_alarm_ctrl
version: 1
title: 警報控制器
ctrl:
  error_estop: { message: 急停, priority: 90 }
  error_timeout: { message: 逾時 }
parts: {}
";
        let draft = UnitTypeDraft::from_yaml_str(raw).unwrap();
        let yaml = draft.to_yaml_string();
        assert!(yaml.contains("priority: 90"), "{yaml}");
        let roundtrip = UnitTypeDraft::from_yaml_str(&yaml).unwrap();
        let estop = roundtrip.ctrl.iter().find(|p| p.suffix == "estop").unwrap();
        assert_eq!(estop.priority, Some(90));
        let timeout = roundtrip
            .ctrl
            .iter()
            .find(|p| p.suffix == "timeout")
            .unwrap();
        assert_eq!(timeout.priority, None);
    }
}
