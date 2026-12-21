//! `rattlejson`: check, format, canonicalize, repair, query and patch JSON
//! from the command line.
//!
//! It has no dependencies, like the library, so Rattle can build it too.

// Rattle's dialect may not have let chains, so nested `if let`s stay.
#![allow(clippy::collapsible_if)]

use std::fs;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

use rattlejson::canonical::to_canonical_string;
use rattlejson::patch::Patch;
use rattlejson::repair::{Fix, repair_bytes};
use rattlejson::{DuplicateKeys, Error, Object, Options, Pointer, Value, WriteOptions, to_string_with};

const USAGE: &str = "\
rattlejson: check, format, canonicalize, repair, query and patch JSON

USAGE
    rattlejson check  [FILE...]          Check that each file is valid JSON
    rattlejson fmt    [FILE]             Pretty-print (or --compact)
    rattlejson canon  [FILE]             Write RFC 8785 canonical JSON
    rattlejson fix    [FILE]             Repair broken JSON, listing each change
    rattlejson get    POINTER [FILE]     Print the value at an RFC 6901 pointer
    rattlejson patch  PATCH [FILE]       Apply an RFC 6902 patch file
    rattlejson diff   FROM TO            Print the RFC 6902 patch from FROM to TO

    FILE is a path, or - (the default) for standard input.

OPTIONS
    --strict               Refuse repeated keys
    --untrusted            Strict, with tight limits (depth 64, 16 MiB)
    --max-depth N          Deepest nesting allowed (default 512)
    --lines                check: the input is JSON Lines (one value per line)
    --format text|json     check, fix: how to report problems
    --indent N | --tab     fmt, patch, get: indentation (default 2 spaces)
    --compact              fmt, patch, get: no whitespace
    --sort-keys            fmt, patch, get: sort object members by key
    --ascii                Escape every non-ASCII character
    --raw                  get: print a string without quotes
    --write, -w            fmt, fix, patch: rewrite FILE in place
    --check                fmt, fix: change nothing; exit 1 if FILE would change
    --quiet, -q            fix: don't list the changes
    --color auto|always|never
    -h, --help             Show this help
    -V, --version          Show the version

EXIT STATUS
    0  success
    1  invalid JSON, a failed test, a missing pointer, --check found changes,
       or diff found differences
    2  a usage error or a file that can't be read or written
";

/// What went wrong, with the exit status it gives.
enum Failure {
    /// Invalid input or a check that failed: status 1. Already reported.
    Invalid,
    /// A usage or IO problem: status 2.
    Usage(String),
}

type Outcome = Result<(), Failure>;

fn usage<S: Into<String>>(message: S) -> Failure {
    Failure::Usage(message.into())
}

#[derive(Clone)]
struct Args {
    command: String,
    positional: Vec<String>,
    strict: bool,
    untrusted: bool,
    max_depth: Option<usize>,
    lines: bool,
    json_format: bool,
    indent: Option<String>,
    sort_keys: bool,
    ascii: bool,
    raw: bool,
    write: bool,
    check: bool,
    quiet: bool,
    color: bool,
}

fn parse_args(argv: Vec<String>) -> Result<Option<Args>, Failure> {
    let mut args = Args {
        command: String::new(),
        positional: Vec::new(),
        strict: false,
        untrusted: false,
        max_depth: None,
        lines: false,
        json_format: false,
        indent: Some(String::from("  ")),
        sort_keys: false,
        ascii: false,
        raw: false,
        write: false,
        check: false,
        quiet: false,
        color: std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let mut i = 0;
    let mut only_files = false;
    while i < argv.len() {
        let arg = argv[i].as_str();
        let mut value = |name: &str| -> Result<String, Failure> {
            i += 1;
            match argv.get(i) {
                Some(v) => Ok(v.clone()),
                None => Err(usage(format!("{name} needs a value"))),
            }
        };
        if only_files || !arg.starts_with('-') || arg == "-" {
            if args.command.is_empty() {
                args.command = String::from(arg);
            } else {
                args.positional.push(String::from(arg));
            }
        } else {
            match arg {
                "--" => only_files = true,
                "-h" | "--help" => {
                    print!("{USAGE}");
                    return Ok(None);
                }
                "-V" | "--version" => {
                    println!("rattlejson {}", rattlejson::VERSION);
                    return Ok(None);
                }
                "--strict" => args.strict = true,
                "--untrusted" => args.untrusted = true,
                "--max-depth" => {
                    let v = value("--max-depth")?;
                    args.max_depth = Some(v.parse().map_err(|_| usage(format!("--max-depth: {v:?} is not a number")))?);
                }
                "--lines" => args.lines = true,
                "--format" => {
                    let v = value("--format")?;
                    args.json_format = match v.as_str() {
                        "json" => true,
                        "text" => false,
                        _ => return Err(usage(format!("--format must be text or json, not {v:?}"))),
                    };
                }
                "--indent" => {
                    let v = value("--indent")?;
                    let n: usize = v.parse().map_err(|_| usage(format!("--indent: {v:?} is not a number")))?;
                    if n > 16 {
                        return Err(usage("--indent can be at most 16"));
                    }
                    args.indent = Some(" ".repeat(n));
                }
                "--tab" => args.indent = Some(String::from("\t")),
                "--compact" => args.indent = None,
                "--sort-keys" => args.sort_keys = true,
                "--ascii" => args.ascii = true,
                "--raw" => args.raw = true,
                "-w" | "--write" => args.write = true,
                "--check" => args.check = true,
                "-q" | "--quiet" => args.quiet = true,
                "--color" => {
                    let v = value("--color")?;
                    args.color = match v.as_str() {
                        "always" => true,
                        "never" => false,
                        "auto" => args.color,
                        _ => return Err(usage(format!("--color must be auto, always or never, not {v:?}"))),
                    };
                }
                _ => return Err(usage(format!("unknown option {arg}; see rattlejson --help"))),
            }
        }
        i += 1;
    }
    if args.command.is_empty() {
        print!("{USAGE}");
        return Ok(None);
    }
    Ok(Some(args))
}

fn options(args: &Args) -> Options {
    let mut o = if args.untrusted {
        Options::untrusted()
    } else if args.strict {
        Options::strict()
    } else {
        Options::default()
    };
    if let Some(depth) = args.max_depth {
        o.limits.max_depth = depth;
    }
    if args.lines {
        o.multiple_values = true;
    }
    o
}

fn write_options(args: &Args) -> WriteOptions {
    WriteOptions { indent: args.indent.clone(), ascii_only: args.ascii, sort_keys: args.sort_keys }
}

/// A file's name for messages: `<stdin>` for `-`.
fn label(path: &str) -> &str {
    if path == "-" { "<stdin>" } else { path }
}

fn read_input(path: &str) -> Result<Vec<u8>, Failure> {
    if path == "-" {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).map_err(|e| usage(format!("<stdin>: {e}")))?;
        Ok(bytes)
    } else {
        fs::read(path).map_err(|e| usage(format!("{path}: {e}")))
    }
}

/// Writes `text` to `path` through a temporary file, so that a failure
/// can't leave half a file.
fn write_file(path: &str, text: &str) -> Outcome {
    let temporary = format!("{path}.rattlejson-tmp");
    fs::write(temporary.as_str(), text.as_bytes()).map_err(|e| usage(format!("{path}: {e}")))?;
    fs::rename(temporary.as_str(), path).map_err(|e| {
        let _ = fs::remove_file(temporary.as_str());
        usage(format!("{path}: {e}"))
    })
}

fn print_stdout(text: &str) -> Outcome {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes()).map_err(|e| usage(format!("<stdout>: {e}")))?;
    out.flush().map_err(|e| usage(format!("<stdout>: {e}")))
}

struct Paint {
    on: bool,
}

impl Paint {
    fn wrap(&self, code: &str, text: &str) -> String {
        if self.on { format!("\x1b[{code}m{text}\x1b[0m") } else { String::from(text) }
    }
    fn red(&self, text: &str) -> String {
        self.wrap("1;31", text)
    }
    fn yellow(&self, text: &str) -> String {
        self.wrap("33", text)
    }
    fn cyan(&self, text: &str) -> String {
        self.wrap("36", text)
    }
    fn bold(&self, text: &str) -> String {
        self.wrap("1", text)
    }
}

/// Prints an error with its place, a code frame and a hint, to stderr.
fn report(paint: &Paint, path: &str, error: &Error, source: Option<&[u8]>) {
    let mut text = String::new();
    let place = match error.position() {
        Some(p) => format!("{}:{}:{}", label(path), p.line, p.column),
        None => String::from(label(path)),
    };
    text.push_str(
        format!(
            "{}: {}: {}\n",
            paint.bold(place.as_str()),
            paint.red(format!("error[{}]", error.code().name()).as_str()),
            error.message()
        )
        .as_str(),
    );
    if let Some(bytes) = source {
        let frame = error.frame(bytes);
        for line in frame.lines() {
            text.push_str("  ");
            text.push_str(paint.cyan(line).as_str());
            text.push('\n');
        }
    }
    if let Some(hint) = error.hint() {
        text.push_str(format!("  {} {hint}\n", paint.yellow("hint:")).as_str());
    }
    eprint!("{text}");
}

fn error_value(path: &str, error: &Error) -> Value {
    let mut o = Object::new();
    o.insert("file", label(path));
    o.insert("valid", false);
    o.insert("code", error.code().name());
    o.insert("message", error.message());
    if let Some(p) = error.position() {
        o.insert("line", p.line);
        o.insert("column", p.column);
        o.insert("offset", p.offset);
    }
    o.insert("hint", error.hint());
    Value::Object(o)
}

/// Files larger than this are checked as a stream, and re-read only to
/// show a code frame if they are invalid.
const STREAM_FROM: u64 = 8 << 20;

/// A check's verdict: valid, or the error and the text to show it in.
type Verdict = Result<(), (Error, Option<Vec<u8>>)>;

fn check_one(path: &str, options: &Options) -> Result<Verdict, Failure> {
    if path != "-" {
        let size = fs::metadata(path).map_err(|e| usage(format!("{path}: {e}")))?.len();
        if size > STREAM_FROM {
            let file = fs::File::open(path).map_err(|e| usage(format!("{path}: {e}")))?;
            let mut reader = rattlejson::Reader::with_options(file, options.clone());
            loop {
                match reader.next_event() {
                    Ok(Some(_)) => {}
                    Ok(None) => return Ok(Ok(())),
                    Err(e) => {
                        if e.code() == rattlejson::ErrorCode::Io {
                            return Err(usage(format!("{path}: {}", e.message())));
                        }
                        // A frame needs the text; read it if it isn't huge.
                        let source = if size <= 4 * STREAM_FROM { fs::read(path).ok() } else { None };
                        return Ok(Err((e, source)));
                    }
                }
            }
        }
    }
    let bytes = read_input(path)?;
    match rattlejson::validate(&bytes, options) {
        Ok(()) => Ok(Ok(())),
        Err(e) => Ok(Err((e, Some(bytes)))),
    }
}

fn check(args: &Args, paint: &Paint) -> Outcome {
    let options = options(args);
    let files = if args.positional.is_empty() { vec![String::from("-")] } else { args.positional.clone() };
    let mut results = Vec::new();
    let mut invalid = 0;
    for path in &files {
        match check_one(path.as_str(), &options)? {
            Ok(()) => {
                let mut o = Object::new();
                o.insert("file", label(path.as_str()));
                o.insert("valid", true);
                results.push(Value::Object(o));
            }
            Err((error, source)) => {
                invalid += 1;
                if args.json_format {
                    results.push(error_value(path.as_str(), &error));
                } else {
                    report(paint, path.as_str(), &error, source.as_deref());
                }
            }
        }
    }
    if args.json_format {
        let mut text = rattlejson::to_string_pretty(&Value::Array(results));
        text.push('\n');
        print_stdout(text.as_str())?;
    } else if files.len() > 1 {
        eprintln!("{} of {} files valid", files.len() - invalid, files.len());
    }
    if invalid > 0 { Err(Failure::Invalid) } else { Ok(()) }
}

fn single_file(args: &Args, after: usize) -> Result<String, Failure> {
    match args.positional.len().saturating_sub(after) {
        0 => {
            if args.write {
                return Err(usage("--write needs a file, not standard input"));
            }
            Ok(String::from("-"))
        }
        1 => Ok(args.positional[after].clone()),
        _ => Err(usage(format!("{} takes one file", args.command))),
    }
}

/// Reads and parses one file, reporting a parse error.
fn load(path: &str, options: &Options, paint: &Paint) -> Result<Value, Failure> {
    let bytes = read_input(path)?;
    match rattlejson::parse_with(&bytes, options) {
        Ok(v) => Ok(v),
        Err(e) => {
            report(paint, path, &e, Some(&bytes));
            Err(Failure::Invalid)
        }
    }
}

/// Prints `text`, writes it over `path`, or with --check, reports whether it
/// would change `original`.
fn deliver(args: &Args, path: &str, original: &[u8], text: &str) -> Outcome {
    if args.check {
        if original == text.as_bytes() {
            return Ok(());
        }
        eprintln!("{}: would change", label(path));
        return Err(Failure::Invalid);
    }
    if args.write {
        if original != text.as_bytes() {
            write_file(path, text)?;
        }
        return Ok(());
    }
    print_stdout(text)
}

fn fmt(args: &Args, paint: &Paint) -> Outcome {
    let path = single_file(args, 0)?;
    let bytes = read_input(path.as_str())?;
    let value = match rattlejson::parse_with(&bytes, &options(args)) {
        Ok(v) => v,
        Err(e) => {
            report(paint, path.as_str(), &e, Some(&bytes));
            return Err(Failure::Invalid);
        }
    };
    let mut text = to_string_with(&value, &write_options(args));
    text.push('\n');
    deliver(args, path.as_str(), &bytes, text.as_str())
}

fn canon(args: &Args, paint: &Paint) -> Outcome {
    let path = single_file(args, 0)?;
    let mut strict = options(args);
    strict.duplicate_keys = DuplicateKeys::Error;
    let value = load(path.as_str(), &strict, paint)?;
    match to_canonical_string(&value) {
        Ok(text) => print_stdout(text.as_str()),
        Err(e) => {
            report(paint, path.as_str(), &e, None);
            Err(Failure::Invalid)
        }
    }
}

fn fix_value(path: &str, fix: &Fix) -> Value {
    let mut o = Object::new();
    o.insert("file", label(path));
    o.insert("kind", fix.kind.name());
    o.insert("line", fix.position.line);
    o.insert("column", fix.position.column);
    o.insert("offset", fix.position.offset);
    o.insert("removed", fix.removed.clone());
    o.insert("inserted", fix.inserted.clone());
    Value::Object(o)
}

fn fix(args: &Args, paint: &Paint) -> Outcome {
    let path = single_file(args, 0)?;
    let bytes = read_input(path.as_str())?;
    let repaired = match repair_bytes(&bytes, &options(args).limits) {
        Ok(r) => r,
        Err(e) => {
            report(paint, path.as_str(), &e, Some(&bytes));
            return Err(Failure::Invalid);
        }
    };
    if args.json_format {
        let fixes: Vec<Value> = repaired.fixes.iter().map(|f| fix_value(path.as_str(), f)).collect();
        let mut o = Object::new();
        o.insert("file", label(path.as_str()));
        o.insert("fixes", Value::Array(fixes));
        if !args.write && !args.check {
            o.insert("text", repaired.text.clone());
        }
        let mut text = rattlejson::to_string_pretty(&Value::Object(o));
        text.push('\n');
        if args.write {
            write_file(path.as_str(), repaired.text.as_str())?;
        }
        print_stdout(text.as_str())?;
        return if args.check && repaired.changed() { Err(Failure::Invalid) } else { Ok(()) };
    }
    if !args.quiet {
        for f in &repaired.fixes {
            eprintln!(
                "{}: {} {}",
                paint.bold(format!("{}:{}:{}", label(path.as_str()), f.position.line, f.position.column).as_str()),
                paint.yellow(format!("fixed[{}]", f.kind.name()).as_str()),
                f.description()
            );
        }
        if repaired.changed() && args.write {
            let count = repaired.fixes.len();
            eprintln!("{count} {} written to {}", if count == 1 { "change" } else { "changes" }, label(path.as_str()));
        }
    }
    deliver(args, path.as_str(), &bytes, repaired.text.as_str())
}

fn render(args: &Args, value: &Value) -> String {
    if args.raw {
        if let Value::String(s) = value {
            let mut text = s.clone();
            text.push('\n');
            return text;
        }
    }
    let mut text = to_string_with(value, &write_options(args));
    text.push('\n');
    text
}

fn get(args: &Args, paint: &Paint) -> Outcome {
    let pointer_text = match args.positional.first() {
        Some(p) => p.clone(),
        None => return Err(usage("get needs a JSON Pointer, such as /items/0/name")),
    };
    let pointer = if pointer_text.starts_with('#') {
        Pointer::parse_fragment(pointer_text.as_str())
    } else {
        Pointer::parse(pointer_text.as_str())
    };
    let pointer = pointer.map_err(|e| usage(format!("{e}")))?;
    let path = single_file(args, 1)?;
    let doc = load(path.as_str(), &options(args), paint)?;
    match pointer.get(&doc) {
        Some(v) => print_stdout(render(args, v).as_str()),
        None => {
            eprintln!("{}: {} names nothing", label(path.as_str()), pointer_text);
            Err(Failure::Invalid)
        }
    }
}

fn patch(args: &Args, paint: &Paint) -> Outcome {
    let patch_path = match args.positional.first() {
        Some(p) => p.clone(),
        None => return Err(usage("patch needs a patch file")),
    };
    let path = single_file(args, 1)?;
    if patch_path == "-" && path == "-" {
        return Err(usage("the patch and the document can't both come from standard input"));
    }
    let patch_value = load(patch_path.as_str(), &options(args), paint)?;
    let patch = match Patch::from_value(&patch_value) {
        Ok(p) => p,
        Err(e) => {
            report(paint, patch_path.as_str(), &e, None);
            return Err(Failure::Invalid);
        }
    };
    let bytes = read_input(path.as_str())?;
    let mut doc = match rattlejson::parse_with(&bytes, &options(args)) {
        Ok(v) => v,
        Err(e) => {
            report(paint, path.as_str(), &e, Some(&bytes));
            return Err(Failure::Invalid);
        }
    };
    if let Err(e) = patch.apply(&mut doc) {
        report(paint, path.as_str(), &e, None);
        return Err(Failure::Invalid);
    }
    let text = render(&Args { raw: false, ..args.clone() }, &doc);
    deliver(args, path.as_str(), &bytes, text.as_str())
}

fn diff(args: &Args, paint: &Paint) -> Outcome {
    if args.positional.len() != 2 {
        return Err(usage("diff needs two files: FROM and TO"));
    }
    let from_path = args.positional[0].as_str();
    let to_path = args.positional[1].as_str();
    if from_path == "-" && to_path == "-" {
        return Err(usage("FROM and TO can't both come from standard input"));
    }
    let from = load(from_path, &options(args), paint)?;
    let to = load(to_path, &options(args), paint)?;
    let patch = rattlejson::patch::diff(&from, &to);
    let text = render(&Args { raw: false, ..args.clone() }, &patch.to_value());
    print_stdout(text.as_str())?;
    if patch.operations().is_empty() { Ok(()) } else { Err(Failure::Invalid) }
}

fn run(argv: Vec<String>) -> Outcome {
    let args = match parse_args(argv)? {
        Some(a) => a,
        None => return Ok(()),
    };
    let paint = Paint { on: args.color };
    match args.command.as_str() {
        "check" => check(&args, &paint),
        "fmt" | "format" => fmt(&args, &paint),
        "canon" | "canonical" => canon(&args, &paint),
        "fix" | "repair" => fix(&args, &paint),
        "get" => get(&args, &paint),
        "patch" => patch(&args, &paint),
        "diff" => diff(&args, &paint),
        "help" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(usage(format!("unknown command {other:?}; see rattlejson --help"))),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Invalid) => ExitCode::from(1),
        Err(Failure::Usage(message)) => {
            eprintln!("rattlejson: {message}");
            ExitCode::from(2)
        }
    }
}
