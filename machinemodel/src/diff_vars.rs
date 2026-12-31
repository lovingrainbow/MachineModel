//! `diff-vars` 子命令（尚未實作）。

/// `machinemodel diff-vars` 引數。
#[derive(Debug, clap::Args)]
pub struct Args {}

pub fn run(_args: &Args) -> i32 {
    eprintln!("diff-vars 尚未實作");
    2
}
