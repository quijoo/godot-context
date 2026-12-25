use crate::cmd::locate::LocateOptions;
use crate::cmd::outline::OutlineOptions;
use crate::cmd::read::ReadOptions;

pub enum Command {
    Outline(OutlineOptions),
    Locate(LocateOptions),
    Read(ReadOptions),
    Help(Option<&'static str>),
    Version,
}

pub fn parse_args(args: &[String]) -> Result<Command, String> {
    let Some(first) = args.first().map(String::as_str) else {
        return Ok(Command::Help(None));
    };

    match first {
        "-h" | "--help" | "help" => {
            let sub = args.get(1).and_then(|s| match s.as_str() {
                "outline" => Some("outline"),
                "locate" => Some("locate"),
                "read" => Some("read"),
                _ => None,
            });
            Ok(Command::Help(sub))
        }
        "-V" | "--version" => Ok(Command::Version),
        "outline" => parse_outline(&args[1..]),
        "locate" => parse_locate(&args[1..]),
        "read" => parse_read(&args[1..]),
        other => Err(format!(
            "unknown subcommand '{other}' (expected outline, locate, or read)"
        )),
    }
}

fn match_flag_value<'a>(
    args: &'a [String],
    i: &mut usize,
    flag: &str,
    hint: &str,
) -> Result<Option<&'a str>, String> {
    let arg = args[*i].as_str();
    if arg == flag {
        *i += 1;
        let val = args
            .get(*i)
            .ok_or_else(|| format!("{flag} requires {hint}"))?;
        Ok(Some(val.as_str()))
    } else if let Some(val) = arg.strip_prefix(flag).and_then(|s| s.strip_prefix('=')) {
        Ok(Some(val))
    } else {
        Ok(None)
    }
}

fn parse_outline(args: &[String]) -> Result<Command, String> {
    let mut files = Vec::new();
    let mut json = false;
    let mut positional_only = false;

    for arg in args {
        if positional_only {
            files.push(arg.clone());
        } else {
            match arg.as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("outline"))),
                "--" => positional_only = true,
                "--json" => json = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for outline"));
                }
                _ => files.push(arg.clone()),
            }
        }
    }

    Ok(Command::Outline(OutlineOptions { files, json }))
}

fn parse_locate(args: &[String]) -> Result<Command, String> {
    let mut specs = Vec::new();
    let mut json = false;
    let mut positional_only = false;

    for arg in args {
        if positional_only {
            specs.push(arg.clone());
        } else {
            match arg.as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("locate"))),
                "--" => positional_only = true,
                "--json" => json = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for locate"));
                }
                _ => specs.push(arg.clone()),
            }
        }
    }

    Ok(Command::Locate(LocateOptions { specs, json }))
}

fn parse_read(args: &[String]) -> Result<Command, String> {
    let mut specs = Vec::new();
    let mut block_bytes: Option<usize> = None;
    let mut total_bytes: Option<usize> = None;
    let mut positional_only = false;

    let mut i = 0;
    while i < args.len() {
        if positional_only {
            specs.push(args[i].clone());
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--block-bytes", "a positive integer")?
        {
            block_bytes = Some(parse_positive_usize("--block-bytes", v)?);
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--total-bytes", "a positive integer")?
        {
            total_bytes = Some(parse_positive_usize("--total-bytes", v)?);
        } else {
            match args[i].as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("read"))),
                "--" => positional_only = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for read"));
                }
                _ => specs.push(args[i].clone()),
            }
        }
        i += 1;
    }

    Ok(Command::Read(ReadOptions {
        specs,
        block_bytes,
        total_bytes,
    }))
}

fn parse_positive_usize(flag: &str, val: &str) -> Result<usize, String> {
    let n = val
        .parse::<usize>()
        .map_err(|_| format!("invalid value '{val}' for {flag}: expected positive integer"))?;
    if n == 0 {
        return Err(format!("{flag} must be >= 1"));
    }
    Ok(n)
}

pub fn print_help(subcmd: Option<&str>) {
    match subcmd {
        Some("outline") => {
            println!(
                "Usage: gdcontext outline [OPTIONS] [FILE]...\n\n\
                 Enumerate structural blocks in one or more files.\n\
                 Reads file paths (newline- or NUL-delimited) from stdin when no FILE is given.\n\n\
                 Options:\n  \
                   --json        Output flat Block records as JSON Lines\n  \
                   -h, --help    Show this help"
            );
        }
        Some("locate") => {
            println!(
                "Usage: gdcontext locate [OPTIONS] [LOCATION]...\n\n\
                 Map file positions/ranges to enclosing structural blocks with preview.\n\
                 Accepts file:line[:col], file:start-end, JSONL, or piped `rg --json`.\n\
                 Reads from stdin automatically when no LOCATION is given.\n\n\
                 Options:\n  \
                   --json        Output flat LocatedBlock records as JSON Lines\n  \
                   -h, --help    Show this help"
            );
        }
        Some("read") => {
            println!(
                "Usage: gdcontext read [OPTIONS] [TARGET]...\n\n\
                 Read raw line spans from files (without line numbers).\n\
                 Accepts file, file:line, file:start-end, or JSONL; reads stdin when no TARGET is given.\n\n\
                 Options:\n  \
                   --block-bytes <N>  Fold any span exceeding N raw bytes with a 1-line preview\n  \
                   --total-bytes <N>  Stop and fold once cumulative stdout exceeds N bytes\n  \
                   -h, --help         Show this help"
            );
        }
        _ => {
            println!(
                "gdcontext {} — Block-level file reading CLI for AI agents\n\n\
                 Usage:\n  \
                   gdcontext <COMMAND> [OPTIONS]\n\n\
                 Commands:\n  \
                   outline    Enumerate structural blocks in files\n  \
                   locate     Map file positions/ranges to enclosing blocks with preview\n  \
                   read       Batch-read raw spans (with optional byte-budget folding)\n\n\
                 Run 'gdcontext <COMMAND> --help' for details.",
                env!("CARGO_PKG_VERSION")
            );
        }
    }
}
