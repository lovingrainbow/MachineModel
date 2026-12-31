//! `intake` 子命令（尚未實作）。

/// `machinemodel intake` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {}

pub fn run(_args: &Args) -> i32 {
    eprintln!("intake 尚未實作");
    2
}
