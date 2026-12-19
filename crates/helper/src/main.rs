//! Runs one action of a fixed table with administrator rights. Takes no paths and no commands.

use std::process::ExitCode;

use reforged_core::{Os, system};

fn main() -> ExitCode {
    #[cfg(unix)]
    if !rustix::process::geteuid().is_root() {
        eprintln!("reforged-helper is started by the app, with permission from the system");
        return ExitCode::FAILURE;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match system::helper(&args, Os::current(), &system::RealHost) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
