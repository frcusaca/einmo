//! `zweimomo-eval <language>`: evaluate stdin with one of zweimomo's
//! evaluators and print the value. A thin wrapper — see
//! [`zweimomo::eval_cli`] for the behavior and its tests.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    zweimomo::eval_cli::run(
        &args,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
    .exit_code()
}
