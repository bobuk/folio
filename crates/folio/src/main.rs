//! `folio`: see `folio --help` and `folio skill`.

use clap::Parser;
use folio::cli::Cli;
use folio::commands;
use folio::host::HostError;

fn main() {
    let cli = Cli::parse();
    let code = match commands::run(&cli) {
        Ok(code) => code,
        Err(e) => {
            report(&e);
            e.exit_code()
        }
    };
    std::process::exit(code);
}

/// The error on stderr; a refusal after Done prints the result on stdout.
fn report(e: &HostError) {
    eprintln!("folio: {e}");
    match e {
        HostError::Check(file, diagnostics) => {
            for d in diagnostics {
                eprintln!("{}:{}: error[{}]: {}", file.display(), d.line, d.rule, d.message);
            }
        }
        HostError::Done(outcome) => {
            println!("{}", serde_json::to_string_pretty(outcome).unwrap_or_default());
        }
        _ => {}
    }
}
