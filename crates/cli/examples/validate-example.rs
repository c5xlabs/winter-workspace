//! Non-dispatching argument checker for the full gate. Never installed with the CLI.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match winter_workspace_core::validate_example(&args) {
        Ok(path) => {
            println!("{}", path.join(" "));
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
