//! Non-dispatching argument checker for the full gate. Never installed with the CLI.

use std::process::ExitCode;

use winter_workspace_core::ExampleTarget;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--is-group") {
        return if winter_workspace_core::is_bare_group(&args[1..]) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    match winter_workspace_core::validate_example(&args) {
        Ok(ExampleTarget::Command(path)) => {
            println!("{}", path.join(" "));
            ExitCode::SUCCESS
        }
        Ok(ExampleTarget::Alias) => {
            eprintln!("use the canonical command in examples");
            ExitCode::FAILURE
        }
        Ok(ExampleTarget::HelpOrVersionFlag) => {
            eprintln!("expected a command, not a help or version flag");
            ExitCode::FAILURE
        }
        Err(end) => {
            let message = end
                .diagnostic()
                .unwrap_or_else(|| "incomplete command".to_owned());
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
