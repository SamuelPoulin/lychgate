//! Changes the login screen as root, for the settings window: `pkexec lychgate-helper apply` with
//! a batch on stdin, or `lychgate-helper rollback`. What it accepts and how it checks a change
//! before making it: `lychgate::install`.

#![forbid(unsafe_code)]

use std::io::Read;
use std::process::ExitCode;

use lychgate::install::{self, AsGreeter, Batch, Paths};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.as_slice() {
        [verb] if verb == "apply" => apply(),
        [verb] if verb == "rollback" => install::rollback(&Paths::system()),
        _ => {
            Err("usage: lychgate-helper apply|rollback (apply reads a batch from the settings window on stdin)".into())
        }
    };
    match done {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn apply() -> Result<String, String> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(install::MAX_BATCH as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("couldn't read the change: {e}"))?;
    let batch = Batch::decode(&bytes)?;
    let greeter = AsGreeter::from_greetd()?;
    install::apply(&Paths::system(), &batch, &|c, id, dir| greeter.check(c, id, dir))
}
