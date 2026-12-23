use crate::cmd::locate::{LocateInputMode, LocateOptions};
use crate::cmd::outline::OutlineOptions;
use crate::cmd::read::ReadOptions;
use crate::render::ColorMode;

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
    let mut stdin = false;
    let mut nul_delimited = false;
    let mut json = false;
    let mut color = ColorMode::Auto;
    let mut positional_only = false;

    let mut i = 0;
    while i < args.len() {
        if positional_only {
            files.push(args[i].clone());
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--color", "a value (auto, always, or never)")?
        {
            color = ColorMode::parse(v)?;
        } else {
            match args[i].as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("outline"))),
                "--" => positional_only = true,
                "--stdin" => stdin = true,
                "-0" | "--null" => nul_delimited = true,
                "--json" => json = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for outline"));
                }
                _ => files.push(args[i].clone()),
            }
        }
        i += 1;
    }

    if nul_delimited && !stdin {
        return Err("-0/--null requires --stdin".to_string());
    }

    Ok(Command::Outline(OutlineOptions {
        files,
        stdin,
        nul_delimited,
        json,
        color,
    }))
}

fn parse_locate(args: &[String]) -> Result<Command, String> {
    let mut specs = Vec::new();
    let mut stdin = false;
    let mut nul_delimited = false;
    let mut input_mode = LocateInputMode::Default;
    let mut json = false;
    let mut color = ColorMode::Auto;
    let mut positional_only = false;

    let mut i = 0;
    while i < args.len() {
        if positional_only {
            specs.push(args[i].clone());
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--color", "a value (auto, always, or never)")?
        {
            color = ColorMode::parse(v)?;
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--input", "a value (e.g. --input rg)")?
        {
            input_mode = match v {
                "rg" => LocateInputMode::Rg,
                other => {
                    return Err(format!(
                        "unsupported --input format '{other}' (expected 'rg')"
                    ));
                }
            };
        } else {
            match args[i].as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("locate"))),
                "--" => positional_only = true,
                "--stdin" => stdin = true,
                "-0" | "--null" => nul_delimited = true,
                "--json" => json = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for locate"));
                }
                _ => specs.push(args[i].clone()),
            }
        }
        i += 1;
    }

    if nul_delimited && (!stdin || input_mode == LocateInputMode::Rg) {
        return Err(
            "-0/--null requires --stdin (and cannot be combined with --input rg)".to_string(),
        );
    }

    Ok(Command::Locate(LocateOptions {
        specs,
        stdin,
        nul_delimited,
        input_mode,
        json,
        color,
    }))
}

fn parse_read(args: &[String]) -> Result<Command, String> {
    let mut specs = Vec::new();
    let mut stdin = false;
    let mut nul_delimited = false;
    let mut max_block_lines: Option<usize> = None;
    let mut max_block_bytes: Option<usize> = None;
    let mut max_total_bytes: Option<usize> = None;
    let mut color = ColorMode::Auto;
    let mut positional_only = false;

    let mut i = 0;
    while i < args.len() {
        if positional_only {
            specs.push(args[i].clone());
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--color", "a value (auto, always, or never)")?
        {
            color = ColorMode::parse(v)?;
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--max-block-lines", "a positive integer")?
        {
            max_block_lines = Some(parse_positive_usize("--max-block-lines", v)?);
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--max-block-bytes", "a positive integer")?
        {
            max_block_bytes = Some(parse_positive_usize("--max-block-bytes", v)?);
        } else if let Some(v) =
            match_flag_value(args, &mut i, "--max-total-bytes", "a positive integer")?
        {
            max_total_bytes = Some(parse_positive_usize("--max-total-bytes", v)?);
        } else {
            match args[i].as_str() {
                "-h" | "--help" => return Ok(Command::Help(Some("read"))),
                "--" => positional_only = true,
                "--stdin" => stdin = true,
                "-0" | "--null" => nul_delimited = true,
                s if s.starts_with('-') && s.len() > 1 => {
                    return Err(format!("unknown option '{s}' for read"));
                }
                _ => specs.push(args[i].clone()),
            }
        }
        i += 1;
    }

    if nul_delimited && !stdin {
        return Err("-0/--null requires --stdin".to_string());
    }

    Ok(Command::Read(ReadOptions {
        specs,
        stdin,
        nul_delimited,
        max_block_lines,
        max_block_bytes,
        max_total_bytes,
        color,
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
                 Enumerate structural blocks in one or more files.\n\n\
                 Options:\n  \
                   --json                    Output flat Block records as JSON Lines\n  \
                   --stdin                   Read file paths from stdin\n  \
                   -0, --null                Split stdin file paths on NUL bytes\n  \
                   --color <auto|always|never>  Colorize text output (auto: TTY only)\n  \
                   -h, --help                Show this help"
            );
        }
        Some("locate") => {
            println!(
                "Usage: gdcontext locate [OPTIONS] [LOCATION]...\n\n\
                 Map file positions/ranges to enclosing structural blocks.\n\
                 Locations accept file:line, file:line:col, or file:start-end.\n\n\
                 Options:\n  \
                   --json                    Output flat LocatedBlock records as JSON Lines\n  \
                   --stdin                   Read locations or JSONL records from stdin\n  \
                   -0, --null                Split stdin locations on NUL bytes\n  \
                   --input rg                Read ripgrep --json match stream from stdin\n  \
                   --color <auto|always|never>  Colorize text output (auto: TTY only)\n  \
                   -h, --help                Show this help"
            );
        }
        Some("read") => {
            println!(
                "Usage: gdcontext read [OPTIONS] [TARGET]...\n\n\
                 Read raw line spans from files (without line numbers).\n\
                 Targets accept file, file:line, file:start-end, or JSONL via --stdin.\n\n\
                 Options:\n  \
                   --stdin                   Read targets or JSONL records from stdin\n  \
                   -0, --null                Split stdin targets on NUL bytes\n  \
                   --max-block-lines <N>     Fold spans exceeding N lines to [folded]\n  \
                   --max-block-bytes <N>     Fold spans exceeding N bytes to [folded]\n  \
                   --max-total-bytes <N>     Fold spans once cumulative output exceeds N bytes\n  \
                   --color <auto|always|never>  Colorize headers/ranges (auto: TTY only)\n  \
                   -h, --help                Show this help"
            );
        }
        _ => {
            println!(
                "gdcontext {} — Block-level file reading CLI for AI agents\n\n\
                 Usage:\n  \
                   gdcontext <COMMAND> [OPTIONS]\n\n\
                 Commands:\n  \
                   outline    Enumerate structural blocks in files\n  \
                   locate     Map file positions/ranges to enclosing blocks\n  \
                   read       Batch-read raw spans (with optional --max-block-lines folding)\n\n\
                 Run 'gdcontext <COMMAND> --help' for details.",
                env!("CARGO_PKG_VERSION")
            );
        }
    }
}
