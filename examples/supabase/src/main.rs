//! A drift detector for a Supabase table, with supabase-rattle and RattleJSON.
//!
//! It reads every row of a table, keeps a snapshot of them in a file, and on
//! the next run prints a JSON Patch (RFC 6902) of what changed since. Three
//! things that a plain JSON parser gets wrong matter here:
//!
//! - Postgres `bigint` and `numeric` columns arrive as JSON numbers that a
//!   double can't hold. RattleJSON keeps every digit, so an id of
//!   `9007199254740993` doesn't turn into `9007199254740992` and match the
//!   wrong row.
//! - The snapshot is stable: keys sorted, no whitespace, every digit kept,
//!   so it can be committed or hashed. (RFC 8785's canonical form would not
//!   do: it rounds numbers to doubles, and the id above would change.)
//!   Comparing is by value, so unchanged data never shows up as a change.
//! - The patch is exact and can be applied to the old snapshot to get the
//!   new one.
//!
//! ```sh
//! supabase start
//! export SUPABASE_URL=http://127.0.0.1:54321 SUPABASE_KEY=<sb_secret_... or service_role key>
//! cargo run --manifest-path examples/supabase/Cargo.toml -- todos
//! ```

use std::process::ExitCode;

use rattlejson::patch::{Patch, diff};
use rattlejson::{Object, Options, Value, WriteOptions, parse_with, to_string_pretty, to_string_with};
use supabase::Client;

/// Rows keyed by their primary key, so that the patch names rows by id rather
/// than by their position in the result.
fn by_id(rows: &Value, key: &str) -> Result<Value, String> {
    let items = rows.as_array().ok_or("expected an array of rows")?;
    let mut keyed = Object::new();
    for row in items {
        let id = match row.get(key) {
            // Numbers keep their digits: `as_str` is the exact text.
            Some(Value::Number(n)) => n.as_str().to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => return Err(format!("a row has no usable {key:?} column: {row}")),
        };
        if keyed.contains_key(id.as_str()) {
            return Err(format!("two rows have {key} = {id}"));
        }
        keyed.insert(id, row.clone());
    }
    Ok(Value::Object(keyed))
}

fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    let table = args.next().unwrap_or_else(|| "todos".to_string());
    let key = args.next().unwrap_or_else(|| "id".to_string());
    let snapshot_path = format!("{table}.snapshot.json");

    let client = Client::from_env().map_err(|e| format!("{e} (set SUPABASE_URL and SUPABASE_KEY)"))?;
    // The raw body, so that RattleJSON parses it: supabase-rattle's own
    // parser is not lossless for numbers.
    let body = client
        .from(table.as_str())
        .select("*")
        .order(key.as_str(), true)
        .execute_text()
        .map_err(|e| format!("reading {table}: {e}"))?;
    let rows = parse_with(body.as_bytes(), &Options::strict()).map_err(|e| format!("{table}: {e}"))?;
    let current = by_id(&rows, key.as_str())?;
    let snapshot = to_string_with(&current, &WriteOptions { sort_keys: true, ..WriteOptions::compact() });

    let changed = match std::fs::read(snapshot_path.as_str()) {
        Err(_) => {
            println!(
                "{} rows; no snapshot yet, so writing {snapshot_path}",
                rows.as_array().map(Vec::len).unwrap_or(0)
            );
            false
        }
        Ok(old_bytes) => {
            let old = parse_with(&old_bytes, &Options::strict()).map_err(|e| format!("{snapshot_path}: {e}"))?;
            let patch = diff(&old, &current);
            if patch.operations().is_empty() {
                println!("{table}: no changes since the last snapshot");
                false
            } else {
                println!("{table}: {} change(s) since the last snapshot:", patch.operations().len());
                println!("{}", to_string_pretty(&patch.to_value()));
                // The patch really does turn the old snapshot into the new rows.
                let mut check = old.clone();
                Patch::apply(&patch, &mut check).map_err(|e| e.to_string())?;
                assert_eq!(check, current);
                true
            }
        }
    };
    std::fs::write(snapshot_path.as_str(), snapshot.as_bytes()).map_err(|e| format!("{snapshot_path}: {e}"))?;
    Ok(changed)
}

fn main() -> ExitCode {
    match run() {
        Ok(false) => ExitCode::SUCCESS,
        // Like `diff`, exit 1 when something changed, for scripts and CI.
        Ok(true) => ExitCode::from(1),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}
