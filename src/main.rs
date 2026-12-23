mod cli;
mod cmd;
mod input;
mod json;
mod model;
mod parallel;
mod parser;
mod render;

use std::env;
use std::process::ExitCode;

use crate::cli::{Command, parse_args, print_help};

fn main() -> ExitCode {
    let mut args = Vec::new();
    for os_arg in env::args_os().skip(1) {
        match os_arg.into_string() {
            Ok(s) => args.push(s),
            Err(_) => {
                eprintln!("gdcontext: non-UTF-8 command-line argument is not supported");
                return ExitCode::from(2);
            }
        }
    }

    let code = match parse_args(&args) {
        Ok(Command::Outline(opts)) => cmd::outline::run(opts),
        Ok(Command::Locate(opts)) => cmd::locate::run(opts),
        Ok(Command::Read(opts)) => cmd::read::run(opts),
        Ok(Command::Help(sub)) => {
            print_help(sub);
            0
        }
        Ok(Command::Version) => {
            println!("gdcontext {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Err(err) => {
            eprintln!("gdcontext: {err}");
            2
        }
    };

    ExitCode::from(code as u8)
}
