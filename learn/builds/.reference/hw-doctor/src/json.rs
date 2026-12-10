//! GIVEN: a small JSON parser and writer. You do not write this module.
//!
//! Redfish is JSON, and JSON is not the subject of this build, so the
//! starter comes with this module finished and tested (the same module
//! the build of *Data formats* gave, with one change: numbers that are
//! not whole are kept). Use it, do not change it.
//!
//! - **Whole numbers** that fit an `i64` are [`Value::Int`]. A number
//!   with a fraction or an exponent (`24.5`, `2e3`), which a real BMC may
//!   send, is kept as its text in [`Value::Real`]; nothing in the
//!   simulated fleet sends one.
//! - **Objects keep their keys in order**, as they were parsed or built,
//!   and a key may appear twice ([`Value::get`] finds the first).
//! - **The writer is compact**: no space and no newline anywhere, so one
//!   value is one line. It escapes `"` and `\`, writes `\n`, `\r`, `\t`,
//!   `\b` and `\f` as those escapes, other characters below U+0020 as
//!   `\u00XX` (lowercase hex), and everything else as it is, in UTF-8.
//!
//! ```
//! use hwdoc::json::{self, Value};
//!
//! let value = json::parse(r#"{"Status":{"Health":"OK"},"Reading":52}"#).unwrap();
//! let status = value.get("Status").unwrap();
//! assert_eq!(status.get("Health").and_then(Value::as_str), Some("OK"));
//! assert_eq!(value.get("Reading").and_then(Value::as_i64), Some(52));
//! assert_eq!(value.to_json(), r#"{"Status":{"Health":"OK"},"Reading":52}"#);
//! ```

use std::fmt;

/// A JSON value.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Value {
    Null,
    Bool(bool),
    /// A whole number.
    Int(i64),
    /// A number with a fraction or an exponent, as its text.
    Real(String),
    Str(String),
    Array(Vec<Value>),
    /// The members of an object, in order.
    Object(Vec<(String, Value)>),
}

/// Why a text is not JSON, and where: `at` is the byte where the parser
/// gave up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub at: usize,
    pub why: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.why, self.at)
    }
}

impl std::error::Error for ParseError {}

/// How deep arrays and objects may nest. Deeper input is refused rather
/// than allowed to exhaust the stack.
pub const MAX_DEPTH: usize = 64;

/// Parses one JSON value. White space before and after it is allowed;
/// anything else after it is an error.
///
/// # Errors
///
/// When `text` is not one JSON value of the kinds this module supports.
pub fn parse(text: &str) -> Result<Value, ParseError> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
    };
    parser.space();
    let value = parser.value(0)?;
    parser.space();
    if parser.at != parser.bytes.len() {
        return Err(parser.error("more after the value"));
    }
    Ok(value)
}

/// An object of the given members, in the given order.
pub fn object<K: Into<String>>(members: impl IntoIterator<Item = (K, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.into(), value))
            .collect(),
    )
}

impl Value {
    /// The value as one line of compact JSON.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    /// Writes the value as compact JSON at the end of `out`.
    pub fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Int(n) => out.push_str(&n.to_string()),
            Value::Real(text) => out.push_str(text),
            Value::Str(s) => write_string(s, out),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Value::Object(members) => {
                out.push('{');
                for (i, (key, value)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(key, out);
                    out.push(':');
                    value.write(out);
                }
                out.push('}');
            }
        }
    }

    /// The first member named `key`, when this is an object that has one.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(members) => Some(members),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Str(s.to_owned())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Value {
        Value::Str(s)
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Value {
        Value::Int(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn error(&self, why: &'static str) -> ParseError {
        ParseError { at: self.at, why }
    }

    fn space(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.bytes.get(self.at) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, ParseError> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(self.error("an unknown word"))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, ParseError> {
        match self.peek() {
            None => Err(self.error("the text ends where a value should be")),
            Some(b'n') => self.literal("null", Value::Null),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'[') => self.array(depth),
            Some(b'{') => self.object(depth),
            Some(_) => Err(self.error("a character that starts no value")),
        }
    }

    fn number(&mut self) -> Result<Value, ParseError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        let digits = self.at;
        while let Some(b'0'..=b'9') = self.peek() {
            self.at += 1;
        }
        if self.at == digits {
            return Err(self.error("a minus sign without digits"));
        }
        if self.bytes[digits] == b'0' && self.at - digits > 1 {
            return Err(ParseError {
                at: digits,
                why: "a number with a leading zero",
            });
        }
        if let Some(b'.' | b'e' | b'E') = self.peek() {
            if self.peek() == Some(b'.') {
                self.at += 1;
                let fraction = self.at;
                while let Some(b'0'..=b'9') = self.peek() {
                    self.at += 1;
                }
                if self.at == fraction {
                    return Err(self.error("a fraction without digits"));
                }
            }
            if let Some(b'e' | b'E') = self.peek() {
                self.at += 1;
                if let Some(b'+' | b'-') = self.peek() {
                    self.at += 1;
                }
                let exponent = self.at;
                while let Some(b'0'..=b'9') = self.peek() {
                    self.at += 1;
                }
                if self.at == exponent {
                    return Err(self.error("an exponent without digits"));
                }
            }
            let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap_or_default();
            return Ok(Value::Real(text.to_owned()));
        }
        // The bytes are a sign and ASCII digits, so they are UTF-8.
        let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap_or_default();
        text.parse().map(Value::Int).map_err(|_| ParseError {
            at: start,
            why: "a number too large for an i64",
        })
    }

    fn hex4(&mut self) -> Result<u32, ParseError> {
        let mut n = 0;
        for _ in 0..4 {
            let digit = match self.peek() {
                Some(b @ b'0'..=b'9') => b - b'0',
                Some(b @ b'a'..=b'f') => b - b'a' + 10,
                Some(b @ b'A'..=b'F') => b - b'A' + 10,
                _ => return Err(self.error("a \\u escape without four hex digits")),
            };
            n = n * 16 + u32::from(digit);
            self.at += 1;
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String, ParseError> {
        // The opening quote.
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.peek() {
                None => return Err(self.error("a string that is not closed")),
                Some(b'"') => {
                    self.at += 1;
                    break;
                }
                Some(b'\\') => {
                    self.at += 1;
                    let escaped = match self.peek() {
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            self.at += 1;
                            let start = self.at - 2;
                            let first = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&first) {
                                if !self.bytes[self.at..].starts_with(b"\\u") {
                                    return Err(ParseError {
                                        at: start,
                                        why: "a lone surrogate",
                                    });
                                }
                                self.at += 2;
                                let second = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&second) {
                                    return Err(ParseError {
                                        at: start,
                                        why: "a lone surrogate",
                                    });
                                }
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else {
                                first
                            };
                            let c = char::from_u32(code).ok_or(ParseError {
                                at: start,
                                why: "a lone surrogate",
                            })?;
                            let mut buf = [0; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                            continue;
                        }
                        _ => return Err(self.error("an unknown escape")),
                    };
                    self.at += 1;
                    let mut buf = [0; 4];
                    out.extend_from_slice(escaped.encode_utf8(&mut buf).as_bytes());
                }
                Some(b) if b < 0x20 => {
                    return Err(self.error("a control character inside a string"));
                }
                Some(b) => {
                    out.push(b);
                    self.at += 1;
                }
            }
        }
        // The input is a &str and escapes add whole characters, so this
        // holds; the check costs little and keeps the parser panic-free.
        String::from_utf8(out).map_err(|_| self.error("a string that is not UTF-8"))
    }

    fn array(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth >= MAX_DEPTH {
            return Err(self.error("nested too deep"));
        }
        self.at += 1;
        let mut items = Vec::new();
        self.space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.space();
            items.push(self.value(depth + 1)?);
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.error("an array without , or ]")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth >= MAX_DEPTH {
            return Err(self.error("nested too deep"));
        }
        self.at += 1;
        let mut members = Vec::new();
        self.space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.space();
            if self.peek() != Some(b'"') {
                return Err(self.error("an object key that is not a string"));
            }
            let key = self.string()?;
            self.space();
            if self.peek() != Some(b':') {
                return Err(self.error("an object key without :"));
            }
            self.at += 1;
            self.space();
            let value = self.value(depth + 1)?;
            members.push((key, value));
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err(self.error("an object without , or }")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_every_kind_parse() {
        let v = parse(r#" {"a":[1,-2,0,true,false,null,"x"],"b":{}} "#).unwrap();
        assert_eq!(
            v,
            object([
                (
                    "a",
                    Value::Array(vec![
                        Value::Int(1),
                        Value::Int(-2),
                        Value::Int(0),
                        Value::Bool(true),
                        Value::Bool(false),
                        Value::Null,
                        Value::from("x"),
                    ])
                ),
                ("b", Value::Object(vec![])),
            ])
        );
        assert_eq!(parse("[]").unwrap(), Value::Array(vec![]));
        assert_eq!(parse("9223372036854775807").unwrap(), Value::Int(i64::MAX));
        assert_eq!(parse("-9223372036854775808").unwrap(), Value::Int(i64::MIN));
        // Numbers that are not whole are kept as their text.
        for text in ["24.5", "-0.25", "2e3", "1.5E-7"] {
            assert_eq!(parse(text).unwrap(), Value::Real(text.to_owned()));
            assert_eq!(parse(text).unwrap().to_json(), text);
        }
    }

    #[test]
    fn keys_keep_their_order_and_repeats() {
        let v = parse(r#"{"z":1,"a":2,"z":3}"#).unwrap();
        assert_eq!(v.get("z"), Some(&Value::Int(1)));
        assert_eq!(v.to_json(), r#"{"z":1,"a":2,"z":3}"#);
    }

    #[test]
    fn strings_escape_and_unescape() {
        let s = "a\"b\\c/d\n\r\t\u{8}\u{c}\u{1}é€😀";
        let written = Value::from(s).to_json();
        assert_eq!(written, "\"a\\\"b\\\\c/d\\n\\r\\t\\b\\f\\u0001é€😀\"");
        assert_eq!(parse(&written).unwrap(), Value::from(s));
        assert_eq!(parse(r#""é€😀\/""#).unwrap(), Value::from("é€😀/"));
    }

    #[test]
    fn what_is_not_json_is_refused_where_it_goes_wrong() {
        for (text, at) in [
            ("", 0),
            ("{", 1),
            (r#"{"a"}"#, 4),
            (r#"{"a":1,}"#, 7),
            (r#"{a:1}"#, 1),
            ("[1 2]", 3),
            ("01", 0),
            ("1.", 2),
            ("2e", 2),
            ("2e+", 3),
            ("-", 1),
            ("99999999999999999999", 0),
            ("tru", 0),
            ("nul", 0),
            ("\"abc", 4),
            ("\"a\nb\"", 2),
            (r#""\x""#, 2),
            (r#""\u12""#, 5),
            (r#""\ud800""#, 1),
            (r#""\ud800A""#, 1),
            ("1 2", 2),
            ("@", 0),
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.at, at, "{text:?}: {error}");
        }
    }

    #[test]
    fn deep_nesting_is_refused_not_a_crash() {
        let deep = "[".repeat(10_000);
        assert_eq!(parse(&deep).unwrap_err().why, "nested too deep");
        let ok = format!("{}{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert!(parse(&ok).is_ok());
    }

    #[test]
    fn every_cut_of_a_text_is_an_error_or_a_value_never_a_panic() {
        let text = r#"{"add":{"path":"dt=2026-12-08/part-é.jsonl","size":-12,"ok":[true,null,{"x":"\"q\""}]}}"#;
        for end in 0..=text.len() {
            if let Some(cut) = text.get(..end) {
                let _ = parse(cut);
            }
        }
        let value = parse(text).unwrap();
        assert_eq!(parse(&value.to_json()).unwrap(), value);
    }
}
