//! `scaffold-st` 子命令（尚未實作）。

/// `machinemodel scaffold-st` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {}

pub fn run(_args: &Args) -> i32 {
    eprintln!("scaffold-st 尚未實作");
    2
}
