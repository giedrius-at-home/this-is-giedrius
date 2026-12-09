//! A small JSON reader, enough for the dumps that `tools/make_files.py`
//! writes. Numbers are kept as their text, so that an `i64` and the exact
//! digits of a float are read without a detour through `f64`.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(text: &str) -> Json {
        let mut p = Parser {
            chars: text.chars().collect(),
            at: 0,
        };
        let value = p.value();
        p.space();
        assert_eq!(p.at, p.chars.len(), "text after the JSON value");
        value
    }

    /// The field `key` of an object.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Object(fields) => fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v)
                .unwrap_or_else(|| panic!("no field {key:?}")),
            other => panic!("{other:?} is not an object"),
        }
    }

    pub fn items(&self) -> &[Json] {
        match self {
            Json::Array(items) => items,
            other => panic!("{other:?} is not an array"),
        }
    }

    pub fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            other => panic!("{other:?} is not a string"),
        }
    }

    pub fn int(&self) -> i64 {
        match self {
            Json::Number(n) => n
                .parse()
                .unwrap_or_else(|_| panic!("{n} is not an integer")),
            other => panic!("{other:?} is not a number"),
        }
    }

    /// An integer, or `None` for `null`.
    pub fn opt_int(&self) -> Option<i64> {
        match self {
            Json::Null => None,
            other => Some(other.int()),
        }
    }

    /// Bytes written as hex, or `None` for `null`.
    pub fn opt_hex(&self) -> Option<Vec<u8>> {
        match self {
            Json::Null => None,
            other => Some(hex(other.str())),
        }
    }
}

/// The bytes that `text` spells in hex, two digits a byte; spaces are
/// ignored.
pub fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16).unwrap_or_else(|| panic!("{c:?} is not hex")) as u8)
        .collect();
    assert!(digits.len() % 2 == 0, "an odd number of hex digits");
    digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect()
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn space(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn next(&mut self) -> char {
        let c = *self.chars.get(self.at).expect("the JSON ends too soon");
        self.at += 1;
        c
    }

    fn literal(&mut self, word: &str, value: Json) -> Json {
        for expected in word.chars() {
            assert_eq!(self.next(), expected, "a bad literal");
        }
        value
    }

    fn value(&mut self) -> Json {
        self.space();
        match self.chars.get(self.at).copied().expect("a JSON value") {
            'n' => self.literal("null", Json::Null),
            't' => self.literal("true", Json::Bool(true)),
            'f' => self.literal("false", Json::Bool(false)),
            '"' => Json::Str(self.string()),
            '[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.chars[self.at] == ']' {
                    self.at += 1;
                    return Json::Array(items);
                }
                loop {
                    items.push(self.value());
                    self.space();
                    match self.next() {
                        ',' => continue,
                        ']' => return Json::Array(items),
                        c => panic!("{c:?} in an array"),
                    }
                }
            }
            '{' => {
                self.at += 1;
                let mut fields = Vec::new();
                self.space();
                if self.chars[self.at] == '}' {
                    self.at += 1;
                    return Json::Object(fields);
                }
                loop {
                    self.space();
                    let key = self.string();
                    self.space();
                    assert_eq!(self.next(), ':', "a colon after a key");
                    fields.push((key, self.value()));
                    self.space();
                    match self.next() {
                        ',' => continue,
                        '}' => return Json::Object(fields),
                        c => panic!("{c:?} in an object"),
                    }
                }
            }
            _ => {
                let start = self.at;
                while self
                    .chars
                    .get(self.at)
                    .is_some_and(|c| c.is_ascii_digit() || "+-.eE".contains(*c))
                {
                    self.at += 1;
                }
                assert!(self.at > start, "an unexpected character in JSON");
                Json::Number(self.chars[start..self.at].iter().collect())
            }
        }
    }

    fn string(&mut self) -> String {
        assert_eq!(self.next(), '"', "a string");
        let mut out = String::new();
        loop {
            match self.next() {
                '"' => return out,
                '\\' => match self.next() {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let mut code = self.hex4();
                        if (0xD800..0xDC00).contains(&code) {
                            assert_eq!((self.next(), self.next()), ('\\', 'u'));
                            let low = self.hex4();
                            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        }
                        out.push(char::from_u32(code).expect("a character"));
                    }
                    c => out.push(c),
                },
                c => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> u32 {
        (0..4).fold(0, |n, _| n * 16 + self.next().to_digit(16).expect("hex"))
    }
}
