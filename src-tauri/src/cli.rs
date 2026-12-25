//! Command-line interface.
//!
//! `OmniOffice.exe --cli <command> …` runs a batch operation and returns an
//! exit code (0 success, 1 a command error, 2 a usage error), so automation
//! scripts and the Explorer "Send to" entry can drive the app:
//!
//! ```text
//! OmniOffice.exe --cli merge a.pdf b.pdf -o out.pdf
//! OmniOffice.exe --cli compress big.pdf -o small.pdf
//! OmniOffice.exe --cli ocr scan.pdf -o searchable.pdf --lang tur+eng
//! ```
//!
//! Without `--cli` the app starts as usual. On Windows the process is a GUI
//! subsystem binary, so [`attach_console`] attaches to the parent console and
//! the output is written to `CONOUT$`/`CONERR$`.

use pdfcore::pages::SplitMode;
use std::path::PathBuf;

pub const USAGE: &str = "\
OmniOffice CLI

  OmniOffice.exe --cli merge <in.pdf> <in.pdf> … -o <out.pdf>
  OmniOffice.exe --cli compress <in.pdf> -o <out.pdf>
  OmniOffice.exe --cli ocr <in.pdf> -o <out.pdf> [--lang tur+eng]
  OmniOffice.exe --cli convert <input> -o <output>
  OmniOffice.exe --cli split <in.pdf> -o <out_dir> [--ranges <r> | --every <N> | --max-mb <MB> | --bookmarks [--level <N>]]
  OmniOffice.exe --cli pdfa <in.pdf> -o <out.pdf> [--level 1b|2b|3b]
  OmniOffice.exe --cli verify (<in.pdf|in.udf> | --dir <folder>) [--json]
  OmniOffice.exe --cli sanitize <in.pdf> -o <out.pdf>
  OmniOffice.exe --cli watermark <in.pdf> -o <out.pdf> --text <TEXT> [--opacity <0..1>]
  OmniOffice.exe --cli recipe <input> -o <out.pdf> --recipe <recipe.json>
  OmniOffice.exe --cli info <in.pdf> [--json]

Exit codes: 0 success, 1 command error, 2 usage error.";

#[derive(Debug, PartialEq)]
pub enum CliCommand {
    Merge { inputs: Vec<PathBuf>, output: PathBuf },
    Compress { input: PathBuf, output: PathBuf },
    Ocr { input: PathBuf, output: PathBuf, languages: Vec<String> },
    Convert { input: PathBuf, output: PathBuf },
    Split { input: PathBuf, output_dir: PathBuf, mode: SplitMode },
    Pdfa { input: PathBuf, output: PathBuf, level: String },
    Verify { input: PathBuf, json: bool },
    VerifyDir { dir: PathBuf, json: bool },
    Sanitize { input: PathBuf, output: PathBuf },
    Watermark { input: PathBuf, output: PathBuf, text: String, opacity: f64 },
    Recipe { input: PathBuf, output: PathBuf, recipe_path: PathBuf },
    Info { input: PathBuf, json: bool },
}

#[derive(Default)]
struct CliFlags {
    output: Option<String>,
    dir: Option<String>,
    languages: Option<String>,
    ranges: Option<String>,
    every: Option<u32>,
    max_mb: Option<f64>,
    bookmarks: bool,
    level: Option<String>,
    text: Option<String>,
    opacity: Option<f64>,
    recipe: Option<String>,
    json: bool,
}

fn require_arg(rest: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    rest.get(*index).cloned().ok_or_else(|| format!("{flag} needs a value"))
}

fn parse_split_mode(flags: &CliFlags) -> Result<SplitMode, String> {
    let selected = usize::from(flags.ranges.is_some())
        + usize::from(flags.every.is_some())
        + usize::from(flags.max_mb.is_some())
        + usize::from(flags.bookmarks);
    if selected > 1 {
        return Err("choose only one of --ranges, --every, --max-mb or --bookmarks".into());
    }
    if let Some(raw) = &flags.ranges {
        let ranges: Vec<String> =
            raw.split(',').map(str::trim).filter(|part| !part.is_empty()).map(str::to_string).collect();
        if ranges.is_empty() {
            return Err("--ranges needs at least one range".into());
        }
        return Ok(SplitMode::Ranges { ranges });
    }
    if let Some(n) = flags.every {
        if n == 0 {
            return Err("--every must be >= 1".into());
        }
        return Ok(SplitMode::EveryN { n });
    }
    if let Some(mb) = flags.max_mb {
        if !mb.is_finite() || mb <= 0.0 {
            return Err("--max-mb must be a positive number".into());
        }
        return Ok(SplitMode::MaxSizeBytes { max_bytes: (mb * 1024.0 * 1024.0).round() as u64 });
    }
    if flags.bookmarks {
        let max_level = match &flags.level {
            Some(value) => {
                let parsed = value.parse::<u32>().map_err(|_| "--level for --bookmarks must be a positive integer")?;
                if parsed == 0 {
                    return Err("--level for --bookmarks must be >= 1".into());
                }
                Some(parsed)
            }
            None => None,
        };
        return Ok(SplitMode::ByBookmarks { max_level });
    }
    Ok(SplitMode::EveryN { n: 1 })
}

/// Parses `--cli …`. `Ok(None)` means the arguments are not a CLI invocation
/// (start the GUI); `Err` is a usage error (`""` means "show the help").
pub fn parse(args: &[String]) -> Result<Option<CliCommand>, String> {
    let Some(start) = args.iter().position(|arg| arg == "--cli") else {
        return Ok(None);
    };
    let rest = &args[start + 1..];
    let Some(subcommand) = rest.first() else {
        return Err("missing subcommand".into());
    };
    if matches!(subcommand.as_str(), "--help" | "-h" | "help") {
        return Err(String::new());
    }
    let mut positional: Vec<String> = Vec::new();
    let mut flags = CliFlags::default();
    let mut index = 1;
    while index < rest.len() {
        match rest[index].as_str() {
            "-o" | "--output" => flags.output = Some(require_arg(rest, &mut index, "-o")?),
            "--dir" => flags.dir = Some(require_arg(rest, &mut index, "--dir")?),
            "--lang" => flags.languages = Some(require_arg(rest, &mut index, "--lang")?),
            "--ranges" => flags.ranges = Some(require_arg(rest, &mut index, "--ranges")?),
            "--every" => {
                let value = require_arg(rest, &mut index, "--every")?;
                flags.every = Some(value.parse::<u32>().map_err(|_| "--every must be an integer")?);
            }
            "--max-mb" => {
                let value = require_arg(rest, &mut index, "--max-mb")?;
                flags.max_mb = Some(value.parse::<f64>().map_err(|_| "--max-mb must be a number")?);
            }
            "--bookmarks" => flags.bookmarks = true,
            "--level" => flags.level = Some(require_arg(rest, &mut index, "--level")?),
            "--text" => flags.text = Some(require_arg(rest, &mut index, "--text")?),
            "--opacity" => {
                let value = require_arg(rest, &mut index, "--opacity")?;
                flags.opacity = Some(value.parse::<f64>().map_err(|_| "--opacity must be a number")?);
            }
            "--recipe" => flags.recipe = Some(require_arg(rest, &mut index, "--recipe")?),
            "--json" => flags.json = true,
            "--help" | "-h" => return Err(String::new()),
            other => positional.push(other.to_string()),
        }
        index += 1;
    }
    let sub = subcommand.as_str();
    match sub {
        "verify" => {
            if let Some(dir) = flags.dir {
                return Ok(Some(CliCommand::VerifyDir { dir: PathBuf::from(dir), json: flags.json }));
            }
            let input = positional.into_iter().next().ok_or("verify needs an input file or --dir <folder>")?;
            return Ok(Some(CliCommand::Verify { input: PathBuf::from(input), json: flags.json }));
        }
        "info" => {
            let input = positional.into_iter().next().ok_or("info needs an input file")?;
            return Ok(Some(CliCommand::Info { input: PathBuf::from(input), json: flags.json }));
        }
        _ => {}
    }
    let output = PathBuf::from(flags.output.clone().ok_or("missing -o <output>")?);
    match sub {
        "merge" => {
            if positional.len() < 2 {
                return Err("merge needs at least two input files".into());
            }
            Ok(Some(CliCommand::Merge { inputs: positional.into_iter().map(PathBuf::from).collect(), output }))
        }
        "compress" => {
            let input = positional.into_iter().next().ok_or("compress needs an input file")?;
            Ok(Some(CliCommand::Compress { input: PathBuf::from(input), output }))
        }
        "ocr" => {
            let input = positional.into_iter().next().ok_or("ocr needs an input file")?;
            let languages = flags
                .languages
                .map(|value| {
                    value.split(['+', ',']).map(str::trim).filter(|part| !part.is_empty()).map(str::to_string).collect()
                })
                .unwrap_or_else(|| vec!["tur".to_string(), "eng".to_string()]);
            Ok(Some(CliCommand::Ocr { input: PathBuf::from(input), output, languages }))
        }
        "convert" => {
            let input = positional.into_iter().next().ok_or("convert needs an input file")?;
            Ok(Some(CliCommand::Convert { input: PathBuf::from(input), output }))
        }
        "split" => {
            let input = positional.into_iter().next().ok_or("split needs an input file")?;
            Ok(Some(CliCommand::Split {
                input: PathBuf::from(input),
                output_dir: output,
                mode: parse_split_mode(&flags)?,
            }))
        }
        "pdfa" => {
            let input = positional.into_iter().next().ok_or("pdfa needs an input file")?;
            let level = flags.level.unwrap_or_else(|| "2b".to_string());
            Ok(Some(CliCommand::Pdfa { input: PathBuf::from(input), output, level }))
        }
        "sanitize" => {
            let input = positional.into_iter().next().ok_or("sanitize needs an input file")?;
            Ok(Some(CliCommand::Sanitize { input: PathBuf::from(input), output }))
        }
        "watermark" => {
            let input = positional.into_iter().next().ok_or("watermark needs an input file")?;
            let text = flags.text.filter(|value| !value.trim().is_empty()).ok_or("watermark needs --text <TEXT>")?;
            let opacity = flags.opacity.unwrap_or(0.25);
            if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
                return Err("--opacity must be between 0.0 and 1.0".into());
            }
            Ok(Some(CliCommand::Watermark { input: PathBuf::from(input), output, text, opacity }))
        }
        "recipe" => {
            let input = positional.into_iter().next().ok_or("recipe needs an input file")?;
            let recipe_path = PathBuf::from(flags.recipe.ok_or("recipe needs --recipe <recipe.json>")?);
            Ok(Some(CliCommand::Recipe { input: PathBuf::from(input), output, recipe_path }))
        }
        other => Err(format!("unknown subcommand: {other}")),
    }
}

/// Runs a parsed command and returns a short success message.
pub fn execute(command: &CliCommand) -> Result<String, String> {
    crate::cli_exec::execute(command)
}

/// Attaches to the parent process console so CLI output is visible. The app is
/// built as a GUI subsystem binary, so without this a `--cli` run prints
/// nothing.
#[cfg(windows)]
pub fn attach_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
pub fn attach_console() {}

fn write_line(message: &str, error: bool) {
    use std::io::Write;
    #[cfg(windows)]
    {
        let target = if error { "CONERR$" } else { "CONOUT$" };
        if let Ok(mut console) = std::fs::OpenOptions::new().write(true).open(target) {
            let _ = writeln!(console, "{message}");
            return;
        }
    }
    if error {
        let _ = writeln!(std::io::stderr(), "{message}");
    } else {
        let _ = writeln!(std::io::stdout(), "{message}");
    }
}

/// Runs the CLI when `--worker`, `--worker-daemon` or a command is present,
/// returning the process exit code. `None` means "not a CLI invocation; start the GUI".
pub fn run_if_present(args: Vec<String>) -> Option<i32> {
    if let Some(code) = crate::worker::run_if_worker(&args) {
        return Some(code);
    }
    match parse(&args) {
        Ok(None) => None,
        Ok(Some(command)) => {
            attach_console();
            match execute(&command) {
                Ok(message) => {
                    write_line(&message, false);
                    Some(0)
                }
                Err(error) => {
                    write_line(&format!("error: {error}"), true);
                    Some(1)
                }
            }
        }
        Err(message) => {
            attach_console();
            if message.is_empty() {
                write_line(USAGE, false);
                Some(0)
            } else {
                write_line(&format!("error: {message}\n\n{USAGE}"), true);
                Some(2)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn a_gui_launch_is_not_a_cli_invocation() {
        assert_eq!(parse(&args(&["OmniOffice.exe", "a.pdf"])), Ok(None));
        assert_eq!(parse(&args(&[])), Ok(None));
    }

    #[test]
    fn parses_merge_with_output() {
        let command = parse(&args(&["app", "--cli", "merge", "a.pdf", "b.pdf", "-o", "out.pdf"])).unwrap();
        assert_eq!(
            command,
            Some(CliCommand::Merge {
                inputs: vec![PathBuf::from("a.pdf"), PathBuf::from("b.pdf")],
                output: PathBuf::from("out.pdf"),
            })
        );
    }

    #[test]
    fn parses_ocr_languages_and_defaults() {
        let command = parse(&args(&["app", "--cli", "ocr", "s.pdf", "-o", "o.pdf", "--lang", "tur+eng"])).unwrap();
        assert_eq!(
            command,
            Some(CliCommand::Ocr {
                input: PathBuf::from("s.pdf"),
                output: PathBuf::from("o.pdf"),
                languages: vec!["tur".to_string(), "eng".to_string()],
            })
        );
        let default = parse(&args(&["app", "--cli", "ocr", "s.pdf", "-o", "o.pdf"])).unwrap();
        assert_eq!(
            default,
            Some(CliCommand::Ocr {
                input: PathBuf::from("s.pdf"),
                output: PathBuf::from("o.pdf"),
                languages: vec!["tur".to_string(), "eng".to_string()],
            })
        );
    }

    #[test]
    fn reports_usage_errors() {
        assert!(parse(&args(&["app", "--cli"])).is_err());
        assert!(parse(&args(&["app", "--cli", "merge", "a.pdf"])).is_err(), "one input is not enough");
        assert!(parse(&args(&["app", "--cli", "merge", "a.pdf", "b.pdf"])).is_err(), "no output");
        assert!(parse(&args(&["app", "--cli", "frobnicate", "-o", "x"])).is_err());
        assert_eq!(parse(&args(&["app", "--cli", "--help"])), Err(String::new()));
    }

    #[test]
    fn merge_command_produces_a_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("a.pdf");
        let second = dir.path().join("b.pdf");
        for path in [&first, &second] {
            let mut doc = lopdf::Document::with_version("1.5");
            let pages_id = doc.new_object_id();
            let content = doc.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), b"BT ET".to_vec()));
            let page = doc.add_object(lopdf::dictionary! {
                "Type" => "Page", "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()], "Contents" => content,
            });
            let pages = lopdf::dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
            doc.objects.insert(pages_id, lopdf::Object::Dictionary(pages));
            let catalog = doc.add_object(lopdf::dictionary! { "Type" => "Catalog", "Pages" => pages_id });
            doc.trailer.set("Root", catalog);
            doc.save(path).unwrap();
        }
        let output = dir.path().join("merged.pdf");
        let command = CliCommand::Merge { inputs: vec![first, second], output: output.clone() };
        let message = execute(&command).unwrap();
        assert!(message.contains("merged 2 page"), "{message}");
        assert!(std::fs::read(&output).unwrap().starts_with(b"%PDF"));
    }
}
