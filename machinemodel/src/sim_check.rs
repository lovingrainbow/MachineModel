//! `sim-check` 子命令（尚未實作）。

/// `machinemodel sim-check` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {}

pub fn run(_args: &Args) -> i32 {
    eprintln!("sim-check 尚未實作");
    2
}
