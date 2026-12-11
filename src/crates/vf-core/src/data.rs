//! Structured data between JSON, YAML, TOML and CSV, in Rust, with no engine: the file is read into one tree of
//! values (a JSON value, keys kept in their order) and written out in the other format.
//!
//! What each format cannot hold is said, never dropped in silence:
//! - TOML has no top level other than a table and no empty value: a list at the top becomes `[[rows]]` (and CSV
//!   reads a TOML or JSON `{"rows": [...]}` back as that list), a bare value becomes `value = ...`, an empty field
//!   is left out and counted in a note, an empty value inside a list is an error;
//! - CSV is a table: a list of records gives one column per key (in the order they first appear), a single record
//!   one row, anything nested is written as JSON text in its cell. Read back, a cell that is plainly a number or
//!   `true`/`false` becomes one; `00123` and numbers of more than 15 digits stay text, as in the spreadsheet route.
//! - A CSV text cell starting with `=`, `+`, `-`, `@`, tab or carriage return gets a `'` in front, so a
//!   spreadsheet opening the file shows the text instead of running it as a formula (OWASP "CSV injection").

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::job;

/// The data formats, by the extension they are written with.
pub const EXTS: &[&str] = &["json", "yaml", "yml", "toml", "csv"];

/// A file larger than this is not read: the whole tree is held in memory, several times the file's size.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The key a top-level list is kept under where only a table can stand (TOML).
const ROWS: &str = "rows";

/// The format an extension names (`yml` is `yaml`).
fn format_of(ext: &str) -> Option<&'static str> {
    match ext.to_ascii_lowercase().as_str() {
        "json" => Some("json"),
        "yaml" | "yml" => Some("yaml"),
        "toml" => Some("toml"),
        "csv" => Some("csv"),
        _ => None,
    }
}

/// Converts `src` into `out_ext`, into `out_dir`, and returns the file written. Notes (fields left out) go to `note`.
pub fn convert(src: &Path, out_ext: &str, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
    let from = format_of(ext).ok_or_else(|| format!("'.{ext}' is not a data file this converter reads (JSON, YAML, TOML or CSV)"))?;
    let to = format_of(out_ext).ok_or_else(|| format!("'{out_ext}' is not a data format (JSON, YAML, TOML or CSV)"))?;
    let size = fs::metadata(src).map_err(|e| format!("{}: {e}", src.display()))?.len();
    if size > MAX_BYTES {
        return Err(format!("This file is too large to convert as data ({} MB; the most is {} MB).", size / 1_048_576, MAX_BYTES / 1_048_576));
    }
    let bytes = fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let text = String::from_utf8(bytes).map_err(|_| "The file is not UTF-8 text.".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let value = read(from, text)?;
    let (out, dropped) = write(to, value)?;
    if dropped > 0 {
        note(format!("{dropped} empty field(s) left out: TOML has no empty value."));
    }
    let tmp = job::scratch_dir().map_err(|e| e.to_string())?;
    let target = tmp.join(format!("out.{out_ext}"));
    let result = fs::write(&target, out).map_err(|e| e.to_string()).and_then(|()| {
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("data");
        job::deliver(&target, out_dir, &format!("{stem}.{out_ext}"))
    });
    let _ = fs::remove_dir_all(&tmp);
    result
}

/// Parses `text` written in `format`.
pub fn read(format: &str, text: &str) -> Result<Value, String> {
    match format {
        "json" => serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}")),
        "yaml" => serde_saphyr::from_str(text).map_err(|e| format!("This is not valid YAML: {e}")),
        "toml" => toml::from_str(text).map_err(|e| format!("This is not valid TOML: {e}")),
        "csv" => read_csv(text),
        other => Err(format!("unknown data format {other}")),
    }
}

/// Writes `value` in `format`; also returns how many empty fields TOML had to leave out.
pub fn write(format: &str, value: Value) -> Result<(String, usize), String> {
    match format {
        "json" => {
            let mut s = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
            s.push('\n');
            Ok((s, 0))
        }
        "yaml" => serde_saphyr::to_string(&value).map(|s| (s, 0)).map_err(|e| e.to_string()),
        "toml" => {
            let mut dropped = 0;
            let table = match strip_nulls(value, &mut dropped)? {
                Value::Object(m) => Value::Object(m),
                Value::Array(rows) => Value::Object(Map::from_iter([(ROWS.to_owned(), Value::Array(rows))])),
                other => Value::Object(Map::from_iter([("value".to_owned(), other)])),
            };
            toml::to_string_pretty(&table).map(|s| (s, dropped)).map_err(|e| format!("This data cannot be written as TOML: {e}"))
        }
        "csv" => write_csv(&value).map(|s| (s, 0)),
        other => Err(format!("unknown data format {other}")),
    }
}

/// Fields whose value is empty (`null`) taken out of every table, counted in `dropped`. An empty value in a list has
/// no field to drop: an error, since leaving it out would shift the rest of the list.
fn strip_nulls(value: Value, dropped: &mut usize) -> Result<Value, String> {
    Ok(match value {
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, v) in m {
                if v.is_null() {
                    *dropped += 1;
                } else {
                    out.insert(k, strip_nulls(v, dropped)?);
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            if items.iter().any(Value::is_null) {
                return Err("This data has an empty value (null) in a list, which TOML cannot hold.".to_owned());
            }
            Value::Array(items.into_iter().map(|v| strip_nulls(v, dropped)).collect::<Result<_, _>>()?)
        }
        other => other,
    })
}

/// A CSV with a header row: one record per line, keyed by the headers.
fn read_csv(text: &str) -> Result<Value, String> {
    let mut reader = csv::ReaderBuilder::new().flexible(false).from_reader(text.as_bytes());
    let headers: Vec<String> = reader.headers().map_err(|e| format!("This CSV cannot be read: {e}"))?.iter().map(str::to_owned).collect();
    let mut seen = std::collections::HashSet::new();
    for h in &headers {
        if !seen.insert(h.as_str()) {
            return Err(format!("This CSV has the column \"{h}\" twice: the records would lose one of them."));
        }
    }
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| format!("This CSV cannot be read: {e}"))?;
        let row: Map<String, Value> = headers.iter().cloned().zip(record.iter().map(cell_value)).collect();
        rows.push(Value::Object(row));
    }
    Ok(Value::Array(rows))
}

/// A CSV cell as the value it plainly is: a number, `true`/`false`, or text. A code with a leading zero (`00123`)
/// and a number of more than 15 digits stay text: a number would lose the zero, or the last digits.
fn cell_value(cell: &str) -> Value {
    // the ' our own writer (and spreadsheets) put before a formula-like text is not part of the text
    if let Some(rest) = cell.strip_prefix('\'')
        && rest.starts_with(['=', '+', '-', '@', '\t', '\r'])
    {
        return Value::String(rest.to_owned());
    }
    match cell {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    let digits = cell.strip_prefix('-').unwrap_or(cell);
    let (int, frac) = digits.split_once('.').map_or((digits, None), |(i, f)| (i, Some(f)));
    let plain = !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && (int == "0" || !int.starts_with('0'))
        && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
        && int.len() + frac.map_or(0, str::len) <= 15;
    if plain {
        if frac.is_none()
            && let Ok(n) = cell.parse::<i64>()
        {
            return Value::from(n);
        }
        if let Some(n) = cell.parse::<f64>().ok().and_then(serde_json::Number::from_f64) {
            return Value::Number(n);
        }
    }
    Value::String(cell.to_owned())
}

/// The records a value holds as a table: a list, a table whose only field is a list (`{"rows": [...]}`, as TOML
/// writes one), or a single record.
fn table_rows(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(rows) => rows.iter().collect(),
        Value::Object(m) if m.len() == 1 && m.values().all(Value::is_array) => m.values().next().and_then(Value::as_array).map(|r| r.iter().collect()).unwrap_or_default(),
        other => vec![other],
    }
}

fn write_csv(value: &Value) -> Result<String, String> {
    let rows = table_rows(value);
    let mut columns: Vec<String> = Vec::new();
    for row in &rows {
        match row {
            Value::Object(m) => {
                for k in m.keys() {
                    if !columns.contains(k) {
                        columns.push(k.clone());
                    }
                }
            }
            _ if !columns.iter().any(|c| c == "value") => columns.push("value".to_owned()),
            _ => {}
        }
    }
    let mut w = csv::WriterBuilder::new().terminator(csv::Terminator::CRLF).from_writer(Vec::new());
    w.write_record(columns.iter().map(|c| guard(c))).map_err(|e| e.to_string())?;
    for row in rows {
        let cells: Vec<String> = columns
            .iter()
            .map(|c| match row {
                Value::Object(m) => m.get(c).map(cell_text).unwrap_or_default(),
                other if c == "value" => cell_text(other),
                _ => String::new(),
            })
            .collect();
        w.write_record(&cells).map_err(|e| e.to_string())?;
    }
    let bytes = w.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn cell_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => guard(s),
        Value::Bool(_) | Value::Number(_) => v.to_string(),
        nested => serde_json::to_string(nested).unwrap_or_default(),
    }
}

/// Text a spreadsheet would run as a formula, made to show as text (see the module notes).
fn guard(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn round(from: &str, text: &str, to: &str) -> String {
        write(to, read(from, text).unwrap()).unwrap().0
    }

    #[test]
    fn the_formula_guard_goes_away_when_the_csv_is_read_back() {
        let rows = serde_json::json!([{ "a": "=1+1", "b": "'kept" }]);
        let (csv, _) = write("csv", rows.clone()).unwrap();
        assert!(csv.contains("'=1+1"), "{csv}");
        assert_eq!(read("csv", &csv).unwrap(), rows, "a ' before plain text stays, the guard goes");
    }

    #[test]
    fn json_to_yaml_and_back_keeps_values_and_key_order() {
        let src = r#"{"zeta": 1, "alpha": [true, 2.5, "x"], "nested": {"b": null, "a": "à"}}"#;
        let yaml = round("json", src, "yaml");
        assert!(yaml.find("zeta").unwrap() < yaml.find("alpha").unwrap(), "{yaml}");
        let back = read("yaml", &yaml).unwrap();
        assert_eq!(back, read("json", src).unwrap());
        assert_eq!(back.as_object().unwrap().keys().collect::<Vec<_>>(), ["zeta", "alpha", "nested"]);
    }

    #[test]
    fn toml_round_trip_and_its_limits() {
        let src = "title = \"Città\"\n[owner]\nname = \"Gabri\"\nyears = [2025, 2026]\n";
        let v = read("toml", src).unwrap();
        assert_eq!(v, json!({"title": "Città", "owner": {"name": "Gabri", "years": [2025, 2026]}}));
        assert_eq!(read("toml", &round("json", &v.to_string(), "toml")).unwrap(), v);
        // a list at the top becomes [[rows]]; an empty field is left out and counted
        let (toml, dropped) = write("toml", json!([{"a": 1, "b": null}, {"a": 2}])).unwrap();
        assert_eq!(dropped, 1);
        assert!(toml.contains("[[rows]]"), "{toml}");
        assert!(write("toml", json!({"list": [1, null]})).is_err());
    }

    #[test]
    fn csv_reads_numbers_but_keeps_codes_as_text() {
        let v = read("csv", "code,qty,price,ok,name,big\n00123,7,-1.50,true,\"Rossi, Mario\",1234567890123456\n").unwrap();
        assert_eq!(v, json!([{"code": "00123", "qty": 7, "price": -1.5, "ok": true, "name": "Rossi, Mario", "big": "1234567890123456"}]));
        assert!(read("csv", "a,a\n1,2\n").is_err(), "a repeated column is refused");
    }

    #[test]
    fn csv_from_nested_data_and_formula_guard() {
        let csv = write_csv(&json!([{"a": 1, "b": "=SUM(A1)"}, {"c": {"x": [1]}, "a": "-3"}])).unwrap();
        assert_eq!(csv, "a,b,c\r\n1,'=SUM(A1),\r\n'-3,,\"{\"\"x\"\":[1]}\"\r\n");
        // what TOML wrote comes back as the table, and a negative number stays a number
        assert_eq!(write_csv(&json!({"rows": [{"n": -2}]})).unwrap(), "n\r\n-2\r\n");
        assert_eq!(write_csv(&json!({"k": "v"})).unwrap(), "k\r\nv\r\n");
        assert_eq!(write_csv(&json!([1, "two"])).unwrap(), "value\r\n1\r\ntwo\r\n");
    }

    #[test]
    fn csv_to_toml_to_csv() {
        let csv = "id,city\n1,Biella\n2,Torino\n";
        let toml = round("csv", csv, "toml");
        assert_eq!(round("toml", &toml, "csv"), "id,city\r\n1,Biella\r\n2,Torino\r\n");
    }

    #[test]
    fn convert_writes_beside_with_the_source_name() {
        let dir = std::env::temp_dir().join(format!("vf_data_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("listino città.csv");
        fs::write(&src, "\u{feff}sku,qty\nA1,3\n").unwrap();
        let out = convert(&src, "json", &dir, &|_| {}).unwrap();
        assert_eq!(out.file_name().unwrap(), "listino città.json");
        assert_eq!(serde_json::from_str::<Value>(&fs::read_to_string(&out).unwrap()).unwrap(), json!([{"sku": "A1", "qty": 3}]));
        let yml = dir.join("cfg.yml");
        fs::write(&yml, "a: [1, 2]\n").unwrap();
        assert!(convert(&yml, "toml", &dir, &|_| {}).unwrap().ends_with("cfg.toml"));
        fs::write(dir.join("bad.json"), "{nope").unwrap();
        assert!(convert(&dir.join("bad.json"), "yaml", &dir, &|_| {}).unwrap_err().contains("not valid JSON"));
        let _ = fs::remove_dir_all(&dir);
    }
}
