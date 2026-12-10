//! A Thrift struct printed one field a line: where the field starts, its
//! first bytes, its id, its name from the Parquet definition and its
//! value. Structs and lists of structs are indented under their field.

use super::encode::hex;
use super::names::{Kind, Of, field};
use super::thrift::{Field, Value};

/// A scalar as text. A number of an enum gets its name beside it; bytes
/// are shown as text when they are text, and in hex when they are not.
fn scalar(value: &Value, of: Of) -> String {
    match (value, of) {
        (Value::Int(n), Of::Enum(names)) => {
            let name = usize::try_from(*n).ok().and_then(|i| names.get(i));
            format!("{n} {}", name.copied().unwrap_or("?"))
        }
        (Value::Int(n), _) => n.to_string(),
        (Value::Bool(b), _) => b.to_string(),
        (Value::Double(d), _) => d.to_string(),
        (Value::Binary(bytes), _) => {
            let printable = bytes.iter().all(|b| (0x20..0x7F).contains(b));
            if printable && bytes.len() <= 48 {
                format!("\"{}\"", String::from_utf8_lossy(bytes))
            } else if bytes.len() <= 16 {
                hex(bytes)
            } else {
                format!("{} .. ({} bytes)", hex(&bytes[..16]), bytes.len())
            }
        }
        (Value::List(items), _) => {
            let items: Vec<String> = items.iter().map(|item| scalar(item, of)).collect();
            format!("[{}]", items.join(", "))
        }
        (Value::Struct(_), _) => String::new(),
    }
}

/// One line: offset, bytes, and the text at its depth.
fn line(at: Option<usize>, bytes: &[u8], depth: usize, text: &str) -> String {
    let at = at.map_or(String::new(), |at| at.to_string());
    let shown = if bytes.len() > 8 {
        format!("{} ..", hex(&bytes[..8]))
    } else {
        hex(bytes)
    };
    format!("{at:>6}  {shown:<28}{}{text}", "  ".repeat(depth))
}

/// The fields of `value`, a struct of `kind`, as lines. `bytes` are the
/// bytes the struct was read from, so that each field's own can be shown.
pub fn dump(bytes: &[u8], value: &Value, kind: Kind, depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    for f in value.fields() {
        let (name, of) = field(kind, f.id).unwrap_or(("?", Of::Struct(Kind::Other)));
        let label = format!("{} {name}", f.id);
        let child = match of {
            Of::Struct(kind) => kind,
            _ => Kind::Other,
        };
        // Up to where the first field inside begins: the header alone.
        let header = |first: Option<&Field>| &bytes[f.at..first.map_or(f.end, |inner| inner.at)];
        match &f.value {
            Value::Struct(fields) => {
                let empty = if fields.is_empty() { " (empty)" } else { "" };
                let text = format!("{label}:{empty}");
                out.push(line(Some(f.at), header(fields.first()), depth, &text));
                out.extend(dump(bytes, &f.value, child, depth + 1));
            }
            Value::List(items) if matches!(items.first(), Some(Value::Struct(_))) => {
                let first = items.first().and_then(|item| item.fields().first());
                let text = format!("{label}: a list of {}", items.len());
                out.push(line(Some(f.at), header(first), depth, &text));
                for (i, item) in items.iter().enumerate() {
                    out.push(line(None, &[], depth + 1, &format!("[{i}]")));
                    out.extend(dump(bytes, item, child, depth + 2));
                }
            }
            plain => {
                let text = format!("{label} = {}", scalar(plain, of));
                out.push(line(Some(f.at), &bytes[f.at..f.end], depth, &text));
            }
        }
    }
    out
}
