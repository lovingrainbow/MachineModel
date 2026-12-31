//! 由解析後的機台模型產生 ST 程式（規格 §7、§9.5）。
//!
//! 本 crate 不做 I/O：[`export`] 回 `(路徑, 內容)`，寫檔由呼叫端負責。
//! 所有輸出均未經實機驗證。驗證目標 `OpenPLC`：[`export`] 輸出單一文字 ST，
//! [`openplc_editor::export`] 輸出 `OpenPLC` Editor 專案與配置好位址的模型副本。
//! 匯川 H5U／Easy 備用路徑：[`inovance::export`] 輸出程式本體與供手動輸入的表格。

use machine_model::catalog::UnitCatalog;
use machine_model::diag::Diagnostic;
use machine_model::resolve::ResolvedModel;

pub mod dialect;
pub mod inovance;
pub mod openplc_editor;
pub mod plan;
pub mod writers;

use dialect::Dialect;

/// 降階並寫出 `machine.st` 與 `symbols.csv`。
///
/// `resolved` 必須來自通過 `machine_model::load_checked` 的模型，且使用同一份 `catalog`。
pub fn export(
    resolved: &ResolvedModel,
    catalog: &UnitCatalog,
    dialect: &dyn Dialect,
) -> Result<Vec<(String, String)>, Vec<Diagnostic>> {
    let plan = plan::build(resolved, catalog, dialect)?;
    Ok(writers::write(&plan, dialect))
}
