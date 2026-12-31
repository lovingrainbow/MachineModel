//! 裝置模擬行為、I/O 模擬器與情境執行器（藍圖 P5）。
//!
//! 一切以 Tag id 表示，不使用位址（`OpenPLC` 匯出的模型副本位址不同、id 相同）。
//! 時間只由 [`PlcIo`] 提供，所以測試可以是決定性的。
//! 模擬行為尚未經實機驗證。
//!
//! 用法：[`load_sim_specs`]、[`load_scenarios`] → [`check`] → [`Simulator::new`] →
//! 依序對每個情境呼叫 [`run_scenario`]。

mod check;
mod load;
mod run;
mod sim;

pub use check::check;
pub use load::{Scenario, SimSpec, load_scenarios, load_sim_specs};
/// Tag 值：`bool` 用 `Bool`，整數用 `Int`，浮點用 `Float`，字串用 `Text`。
pub use machine_model::schema::Scalar as Value;
pub use run::{Failure, FailureKind, PlcIo, run_scenario};
pub use sim::Simulator;
