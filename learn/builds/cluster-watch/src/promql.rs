//! GIVEN: a parser for the subset of PromQL this build evaluates. You do
//! not write this module.
//!
//! It turns text such as `sum by (node) (rate(x_total{job="node"}[5m]))`
//! into an [`Expr`], checking types as it goes, so that the evaluator you
//! write (milestones 3 to 5) can trust what it is given. The subset:
//!
//! - selectors: `name`, `name{l="v", l!="v", l=~"a|b"}`, `{__name__="x"}`.
//!   `=~` takes a literal alternation only: words separated by `|`, with
//!   none of `.*+?()[]{}^$\`. As in Prometheus it is fully anchored: `a|b`
//!   matches the values `a` and `b`, not `ab`. A selector needs at least
//!   one matcher that does not match the empty string;
//! - ranges `x[5m]` and `offset`: `x offset 1h`, `x[5m] offset 1h`;
//!   durations in `ms`, `s`, `m`, `h`, `d`, `w`, `y`, also combined (`1h30m`);
//! - the functions `rate`, `increase`, `delta`, `avg_over_time`,
//!   `max_over_time`, `deriv` (each of one range), `predict_linear(range,
//!   seconds)` and `histogram_quantile(q, vector)`;
//! - `sum`, `avg`, `max`, `min` and `count`, with `by (…)` or `without (…)`
//!   before or after the parenthesised argument;
//! - `+`, `-`, `*`, `/` and the comparisons `==`, `!=`, `>`, `<`, `>=`,
//!   `<=`, with `bool`, and `on (…)` or `ignoring (…)` between two
//!   vectors; unary minus; parentheses; numbers.
//!
//! Precedence, lowest first: comparisons, then `+ -`, then `* /`, all left
//! associative, as in Prometheus. What the subset leaves out is refused
//! with an error that says so: `group_left`, `group_right`, `!~`, `and`,
//! `or`, `unless`, `^`, `%`, subqueries, `@`, strings outside a matcher.
//!
//! Types are checked as Prometheus checks them: a function gets the type
//! it asks for; an aggregation takes an instant vector; a range vector is
//! not an operand; a comparison between two scalars needs `bool`; `bool`
//! goes only with a comparison; `on` and `ignoring` only between vectors.

use std::fmt;

/// What a matcher compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchOp {
    /// `=`
    Equal,
    /// `!=`
    NotEqual,
    /// `=~`, a literal alternation, fully anchored.
    Alternatives,
}

/// One label matcher of a selector or of a route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matcher {
    pub name: String,
    pub op: MatchOp,
    /// For `Alternatives`, the words joined by `|`, as written.
    pub value: String,
}

impl Matcher {
    pub fn new(name: &str, op: MatchOp, value: &str) -> Matcher {
        Matcher {
            name: name.to_owned(),
            op,
            value: value.to_owned(),
        }
    }

    pub fn equal(name: &str, value: &str) -> Matcher {
        Matcher::new(name, MatchOp::Equal, value)
    }

    /// Whether a label's value (`""` when the label is missing) matches.
    pub fn matches(&self, value: &str) -> bool {
        match self.op {
            MatchOp::Equal => self.value == value,
            MatchOp::NotEqual => self.value != value,
            MatchOp::Alternatives => self.value.split('|').any(|word| word == value),
        }
    }

    /// Whether this matcher matches a whole label set.
    pub fn matches_labels(&self, labels: &crate::Labels) -> bool {
        self.matches(labels.get(&self.name))
    }
}

/// An instant vector selector: matchers and an offset.
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    /// The matchers; the metric name, if written outside the braces, is
    /// the first, an `Equal` matcher on `__name__`.
    pub matchers: Vec<Matcher>,
    /// `offset`, in milliseconds (0 without one).
    pub offset_ms: i64,
}

/// The functions of the subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Rate,
    Increase,
    Delta,
    AvgOverTime,
    MaxOverTime,
    Deriv,
    PredictLinear,
    HistogramQuantile,
}

impl Func {
    pub fn name(self) -> &'static str {
        match self {
            Func::Rate => "rate",
            Func::Increase => "increase",
            Func::Delta => "delta",
            Func::AvgOverTime => "avg_over_time",
            Func::MaxOverTime => "max_over_time",
            Func::Deriv => "deriv",
            Func::PredictLinear => "predict_linear",
            Func::HistogramQuantile => "histogram_quantile",
        }
    }

    fn by_name(name: &str) -> Option<Func> {
        Some(match name {
            "rate" => Func::Rate,
            "increase" => Func::Increase,
            "delta" => Func::Delta,
            "avg_over_time" => Func::AvgOverTime,
            "max_over_time" => Func::MaxOverTime,
            "deriv" => Func::Deriv,
            "predict_linear" => Func::PredictLinear,
            "histogram_quantile" => Func::HistogramQuantile,
            _ => return None,
        })
    }

    /// The types of the arguments.
    fn args(self) -> &'static [Type] {
        match self {
            Func::PredictLinear => &[Type::Matrix, Type::Scalar],
            Func::HistogramQuantile => &[Type::Scalar, Type::Vector],
            _ => &[Type::Matrix],
        }
    }
}

/// The aggregations of the subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AggOp {
    Sum,
    Avg,
    Max,
    Min,
    Count,
}

/// Which labels an aggregation keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// `by (…)`: only these. `sum(x)` is `By(vec![])`: one result with no
    /// labels.
    By(Vec<String>),
    /// `without (…)`: all but these and the metric name.
    Without(Vec<String>),
}

/// The binary operators of the subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Gt,
    Lt,
    Ge,
    Le,
}

impl BinOp {
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Eq | BinOp::Ne | BinOp::Gt | BinOp::Lt | BinOp::Ge | BinOp::Le
        )
    }

    fn precedence(self) -> u8 {
        match self {
            BinOp::Mul | BinOp::Div => 3,
            BinOp::Add | BinOp::Sub => 2,
            _ => 1,
        }
    }
}

/// How two vectors' elements are matched: `on (…)` or `ignoring (…)`.
/// Without either, the matching ignores no label but the metric name, as
/// `ignoring ()` does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VectorMatching {
    /// `true` for `on`, `false` for `ignoring`.
    pub on: bool,
    pub labels: Vec<String>,
}

/// A parsed expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    /// An instant vector selector.
    Selector(Selector),
    /// A range vector selector: the samples in (t − range − offset, t − offset].
    Range {
        selector: Selector,
        range_ms: i64,
    },
    Call {
        func: Func,
        args: Vec<Expr>,
    },
    Aggregate {
        op: AggOp,
        grouping: Grouping,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        /// `bool`: comparisons give 1 or 0 instead of filtering.
        return_bool: bool,
        /// Only between two vectors.
        matching: VectorMatching,
    },
    /// Unary minus.
    Neg(Box<Expr>),
}

/// The type of an expression's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Scalar,
    Vector,
    Matrix,
}

impl Expr {
    /// The type of the value this expression gives.
    pub fn value_type(&self) -> Type {
        match self {
            Expr::Number(_) => Type::Scalar,
            Expr::Selector(_) | Expr::Call { .. } | Expr::Aggregate { .. } => Type::Vector,
            Expr::Range { .. } => Type::Matrix,
            Expr::Binary { lhs, rhs, .. } => {
                if lhs.value_type() == Type::Scalar && rhs.value_type() == Type::Scalar {
                    Type::Scalar
                } else {
                    Type::Vector
                }
            }
            Expr::Neg(e) => e.value_type(),
        }
    }

    /// Every selector in the expression, in the order written.
    pub fn selectors(&self) -> Vec<&Selector> {
        let mut out = Vec::new();
        self.collect_selectors(&mut out);
        out
    }

    fn collect_selectors<'a>(&'a self, out: &mut Vec<&'a Selector>) {
        match self {
            Expr::Number(_) => {}
            Expr::Selector(s) | Expr::Range { selector: s, .. } => out.push(s),
            Expr::Call { args, .. } => args.iter().for_each(|a| a.collect_selectors(out)),
            Expr::Aggregate { expr, .. } | Expr::Neg(expr) => expr.collect_selectors(out),
            Expr::Binary { lhs, rhs, .. } => {
                lhs.collect_selectors(out);
                rhs.collect_selectors(out);
            }
        }
    }
}

/// Why a text is not an expression of the subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Byte offset in the text.
    pub pos: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at {}: {}", self.pos, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Parses an expression of the subset.
pub fn parse(text: &str) -> Result<Expr, ParseError> {
    let tokens = lex(text)?;
    let mut p = Parser { tokens, at: 0 };
    let expr = p.expr(0)?;
    if p.at < p.tokens.len() {
        return Err(p.error("unexpected text after the expression"));
    }
    Ok(expr)
}

/// A duration such as `5m`, `1h30m` or `250ms`, in milliseconds.
pub fn parse_duration(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut total: i64 = 0;
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        if start == at {
            return None;
        }
        let n: i64 = text[start..at].parse().ok()?;
        let unit_start = at;
        while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
            at += 1;
        }
        let unit = match &text[unit_start..at] {
            "ms" => 1,
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            "d" => 86_400_000,
            "w" => 7 * 86_400_000,
            "y" => 365 * 86_400_000,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
    }
    Some(total)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Number(f64),
    Duration(i64),
    Str(String),
    Punct(&'static str),
}

const PUNCT: [&str; 19] = [
    "!=", "=~", "!~", "==", ">=", "<=", "(", ")", "{", "}", "[", "]", ",", "=", "+", "-", "*", "/",
    ">",
];

fn lex(text: &str) -> Result<Vec<(usize, Tok)>, ParseError> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    let err = |pos: usize, m: &str| ParseError {
        pos,
        message: m.to_owned(),
    };
    while at < bytes.len() {
        let c = bytes[at];
        if c.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        let start = at;
        if c.is_ascii_alphabetic() || c == b'_' || c == b':' {
            while at < bytes.len()
                && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_' || bytes[at] == b':')
            {
                at += 1;
            }
            out.push((start, Tok::Ident(text[start..at].to_owned())));
        } else if c.is_ascii_digit()
            || (c == b'.' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
        {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'.') {
                // An exponent's sign belongs to the number.
                at += 1;
                if (bytes[at - 1] == b'e' || bytes[at - 1] == b'E')
                    && at < bytes.len()
                    && (bytes[at] == b'+' || bytes[at] == b'-')
                    && text[start..at - 1]
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b == b'.')
                {
                    at += 1;
                }
            }
            let word = &text[start..at];
            if let Some(ms) = parse_duration(word)
                && word.bytes().any(|b| b.is_ascii_alphabetic())
            {
                out.push((start, Tok::Duration(ms)));
                continue;
            }
            match word.parse::<f64>() {
                Ok(v)
                    if !word
                        .bytes()
                        .any(|b| b.is_ascii_alphabetic() && b != b'e' && b != b'E') =>
                {
                    out.push((start, Tok::Number(v)))
                }
                _ => {
                    return Err(err(
                        start,
                        &format!("{word:?} is neither a number nor a duration"),
                    ));
                }
            }
        } else if c == b'"' {
            at += 1;
            let mut s = String::new();
            loop {
                let Some(&b) = bytes.get(at) else {
                    return Err(err(start, "a string is not closed"));
                };
                match b {
                    b'"' => {
                        at += 1;
                        break;
                    }
                    b'\\' => {
                        match bytes.get(at + 1) {
                            Some(b'\\') => s.push('\\'),
                            Some(b'"') => s.push('"'),
                            Some(b'n') => s.push('\n'),
                            _ => return Err(err(at, "an unknown escape in a string")),
                        }
                        at += 2;
                    }
                    _ => {
                        let ch = text[at..].chars().next().expect("inside the text");
                        s.push(ch);
                        at += ch.len_utf8();
                    }
                }
            }
            out.push((start, Tok::Str(s)));
        } else {
            let Some(p) = PUNCT
                .iter()
                .chain(&["<"])
                .find(|p| text[at..].starts_with(**p))
            else {
                return Err(err(
                    at,
                    &format!("{:?} is not part of the subset", c as char),
                ));
            };
            at += p.len();
            out.push((start, Tok::Punct(p)));
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<(usize, Tok)>,
    at: usize,
}

const AGGREGATIONS: [(&str, AggOp); 5] = [
    ("sum", AggOp::Sum),
    ("avg", AggOp::Avg),
    ("max", AggOp::Max),
    ("min", AggOp::Min),
    ("count", AggOp::Count),
];

const REFUSED: [&str; 10] = [
    "group_left",
    "group_right",
    "and",
    "or",
    "unless",
    "atan2",
    "topk",
    "bottomk",
    "quantile",
    "stddev",
];

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at).map(|(_, t)| t)
    }

    fn pos(&self) -> usize {
        self.tokens.get(self.at).map_or_else(
            || self.tokens.last().map_or(0, |(p, _)| *p + 1),
            |(p, _)| *p,
        )
    }

    fn error(&self, message: &str) -> ParseError {
        ParseError {
            pos: self.pos(),
            message: message.to_owned(),
        }
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Punct(q)) if *q == p) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, p: &str) -> Result<(), ParseError> {
        if self.eat_punct(p) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {p:?}")))
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(w)) if w == word) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn binop(&self) -> Option<BinOp> {
        let Some(Tok::Punct(p)) = self.peek() else {
            return None;
        };
        Some(match *p {
            "+" => BinOp::Add,
            "-" => BinOp::Sub,
            "*" => BinOp::Mul,
            "/" => BinOp::Div,
            "==" => BinOp::Eq,
            "!=" => BinOp::Ne,
            ">" => BinOp::Gt,
            "<" => BinOp::Lt,
            ">=" => BinOp::Ge,
            "<=" => BinOp::Le,
            _ => return None,
        })
    }

    /// Precedence climbing: operators binding tighter than `min`.
    fn expr(&mut self, min: u8) -> Result<Expr, ParseError> {
        let mut lhs = self.unary()?;
        loop {
            if let Some(Tok::Ident(w)) = self.peek()
                && REFUSED.contains(&w.as_str())
            {
                return Err(self.error(&format!("{w} is not part of the subset")));
            }
            let Some(op) = self.binop() else { break };
            if op.precedence() <= min {
                break;
            }
            let op_pos = self.pos();
            self.at += 1;
            let return_bool = self.eat_word("bool");
            if return_bool && !op.is_comparison() {
                return Err(self.error("bool goes only with a comparison"));
            }
            let mut matching = VectorMatching::default();
            let mut explicit = false;
            for (word, on) in [("on", true), ("ignoring", false)] {
                if self.eat_word(word) {
                    matching = VectorMatching {
                        on,
                        labels: self.label_list()?,
                    };
                    explicit = true;
                    break;
                }
            }
            for refused in ["group_left", "group_right"] {
                if self.eat_word(refused) {
                    return Err(ParseError {
                        pos: op_pos,
                        message: format!(
                            "{refused} is not part of the subset: only one-to-one matching"
                        ),
                    });
                }
            }
            let rhs = self.expr(op.precedence())?;
            let (lt, rt) = (lhs.value_type(), rhs.value_type());
            if lt == Type::Matrix || rt == Type::Matrix {
                return Err(ParseError {
                    pos: op_pos,
                    message: "a range vector is not an operand".to_owned(),
                });
            }
            if op.is_comparison() && lt == Type::Scalar && rt == Type::Scalar && !return_bool {
                return Err(ParseError {
                    pos: op_pos,
                    message: "comparisons between scalars must use bool".to_owned(),
                });
            }
            if explicit && (lt != Type::Vector || rt != Type::Vector) {
                return Err(ParseError {
                    pos: op_pos,
                    message: "on and ignoring go only between two vectors".to_owned(),
                });
            }
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                return_bool,
                matching,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat_punct("-") {
            let e = self.unary()?;
            if e.value_type() == Type::Matrix {
                return Err(self.error("a range vector cannot be negated"));
            }
            return Ok(match e {
                Expr::Number(v) => Expr::Number(-v),
                e => Expr::Neg(Box::new(e)),
            });
        }
        if self.eat_punct("+") {
            return self.unary();
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let e = self.primary()?;
        let Expr::Selector(mut selector) = e else {
            if matches!(self.peek(), Some(Tok::Punct("["))) {
                return Err(self.error("subqueries are not part of the subset"));
            }
            return Ok(e);
        };
        let mut range = None;
        if self.eat_punct("[") {
            let Some(Tok::Duration(ms)) = self.peek().cloned() else {
                return Err(self.error("a range needs a duration such as 5m"));
            };
            self.at += 1;
            if ms <= 0 {
                return Err(self.error("a range must be positive"));
            }
            if !self.eat_punct("]") {
                return Err(self.error("expected \"]\" (subqueries are not part of the subset)"));
            }
            range = Some(ms);
        }
        if self.eat_word("offset") {
            let negative = self.eat_punct("-");
            let Some(Tok::Duration(ms)) = self.peek().cloned() else {
                return Err(self.error("offset needs a duration such as 1h"));
            };
            self.at += 1;
            selector.offset_ms = if negative { -ms } else { ms };
        }
        Ok(match range {
            Some(range_ms) => Expr::Range { selector, range_ms },
            None => Expr::Selector(selector),
        })
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let pos = self.pos();
        let Some(tok) = self.peek().cloned() else {
            return Err(self.error("the expression ends too soon"));
        };
        match tok {
            Tok::Number(v) => {
                self.at += 1;
                Ok(Expr::Number(v))
            }
            Tok::Punct("(") => {
                self.at += 1;
                let e = self.expr(0)?;
                self.expect_punct(")")?;
                Ok(e)
            }
            Tok::Punct("{") => self.selector(None, pos),
            Tok::Ident(word) => {
                self.at += 1;
                if let Some((_, op)) = AGGREGATIONS.iter().find(|(n, _)| *n == word) {
                    return self.aggregate(*op);
                }
                if let Some(func) = Func::by_name(&word) {
                    return self.call(func);
                }
                if REFUSED.contains(&word.as_str()) || matches!(self.peek(), Some(Tok::Punct("(")))
                {
                    return Err(ParseError {
                        pos,
                        message: format!("{word} is not part of the subset"),
                    });
                }
                if ["by", "without", "on", "ignoring", "bool", "offset"].contains(&word.as_str()) {
                    return Err(ParseError {
                        pos,
                        message: format!("{word} is a keyword here"),
                    });
                }
                self.selector(Some(word), pos)
            }
            Tok::Str(_) => Err(self.error("strings are not part of the subset outside a matcher")),
            Tok::Duration(_) => Err(self.error("a duration is not a value")),
            Tok::Punct(p) => Err(self.error(&format!("{p:?} cannot start an expression"))),
        }
    }

    fn selector(&mut self, name: Option<String>, pos: usize) -> Result<Expr, ParseError> {
        let mut matchers = Vec::new();
        if let Some(name) = name {
            matchers.push(Matcher::equal(crate::labels::METRIC_NAME, &name));
        }
        if self.eat_punct("{") {
            loop {
                if self.eat_punct("}") {
                    break;
                }
                let Some(Tok::Ident(label)) = self.peek().cloned() else {
                    return Err(self.error("expected a label name"));
                };
                self.at += 1;
                let op = match self.peek() {
                    Some(Tok::Punct("=")) => MatchOp::Equal,
                    Some(Tok::Punct("!=")) => MatchOp::NotEqual,
                    Some(Tok::Punct("=~")) => MatchOp::Alternatives,
                    Some(Tok::Punct("!~")) => {
                        return Err(self.error("!~ is not part of the subset"));
                    }
                    _ => return Err(self.error("expected =, != or =~")),
                };
                self.at += 1;
                let Some(Tok::Str(value)) = self.peek().cloned() else {
                    return Err(self.error("expected a quoted value"));
                };
                if op == MatchOp::Alternatives
                    && value.chars().any(|c| ".*+?()[]{}^$\\".contains(c))
                {
                    return Err(self.error(
                        "=~ takes a literal alternation only, such as \"a|b\", in this subset",
                    ));
                }
                self.at += 1;
                matchers.push(Matcher::new(&label, op, &value));
                if !self.eat_punct(",") {
                    self.expect_punct("}")?;
                    break;
                }
            }
        }
        if !matchers.iter().any(|m| !m.matches("")) {
            return Err(ParseError {
                pos,
                message:
                    "a selector needs at least one matcher that does not match the empty string"
                        .to_owned(),
            });
        }
        Ok(Expr::Selector(Selector {
            matchers,
            offset_ms: 0,
        }))
    }

    fn label_list(&mut self) -> Result<Vec<String>, ParseError> {
        self.expect_punct("(")?;
        let mut labels = Vec::new();
        loop {
            if self.eat_punct(")") {
                break;
            }
            let Some(Tok::Ident(l)) = self.peek().cloned() else {
                return Err(self.error("expected a label name"));
            };
            self.at += 1;
            labels.push(l);
            if !self.eat_punct(",") {
                self.expect_punct(")")?;
                break;
            }
        }
        Ok(labels)
    }

    fn grouping(&mut self) -> Result<Option<Grouping>, ParseError> {
        if self.eat_word("by") {
            Ok(Some(Grouping::By(self.label_list()?)))
        } else if self.eat_word("without") {
            Ok(Some(Grouping::Without(self.label_list()?)))
        } else {
            Ok(None)
        }
    }

    fn aggregate(&mut self, op: AggOp) -> Result<Expr, ParseError> {
        let before = self.grouping()?;
        self.expect_punct("(")?;
        let pos = self.pos();
        let expr = self.expr(0)?;
        if self.eat_punct(",") {
            return Err(self.error("this aggregation takes one argument"));
        }
        self.expect_punct(")")?;
        let after = self.grouping()?;
        if before.is_some() && after.is_some() {
            return Err(self.error("by or without is given twice"));
        }
        if expr.value_type() != Type::Vector {
            return Err(ParseError {
                pos,
                message: "an aggregation takes an instant vector".to_owned(),
            });
        }
        Ok(Expr::Aggregate {
            op,
            grouping: before.or(after).unwrap_or(Grouping::By(Vec::new())),
            expr: Box::new(expr),
        })
    }

    fn call(&mut self, func: Func) -> Result<Expr, ParseError> {
        self.expect_punct("(")?;
        let mut args = Vec::new();
        let types = func.args();
        loop {
            if args.is_empty() && self.eat_punct(")") {
                break;
            }
            let pos = self.pos();
            let arg = self.expr(0)?;
            let want = types.get(args.len()).copied();
            if want != Some(arg.value_type()) {
                return Err(ParseError {
                    pos,
                    message: format!(
                        "argument {} of {} must be {}",
                        args.len() + 1,
                        func.name(),
                        match want {
                            Some(Type::Matrix) => "a range vector",
                            Some(Type::Vector) => "an instant vector",
                            Some(Type::Scalar) => "a number",
                            None => "absent: too many arguments",
                        }
                    ),
                });
            }
            args.push(arg);
            if !self.eat_punct(",") {
                self.expect_punct(")")?;
                break;
            }
        }
        if args.len() != types.len() {
            return Err(self.error(&format!(
                "{} takes {} argument(s)",
                func.name(),
                types.len()
            )));
        }
        Ok(Expr::Call { func, args })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(name: &str) -> Selector {
        Selector {
            matchers: vec![Matcher::equal("__name__", name)],
            offset_ms: 0,
        }
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("5m"), Some(300_000));
        assert_eq!(parse_duration("1h30m"), Some(5_400_000));
        assert_eq!(parse_duration("250ms"), Some(250));
        assert_eq!(parse_duration("5"), None);
        assert_eq!(parse_duration("5x"), None);
    }

    #[test]
    fn a_rate_in_a_sum() {
        let e = parse("sum by (node) (rate(x_total{job=\"node\"}[5m]))").unwrap();
        let mut s = sel("x_total");
        s.matchers.push(Matcher::equal("job", "node"));
        assert_eq!(
            e,
            Expr::Aggregate {
                op: AggOp::Sum,
                grouping: Grouping::By(vec!["node".into()]),
                expr: Box::new(Expr::Call {
                    func: Func::Rate,
                    args: vec![Expr::Range {
                        selector: s,
                        range_ms: 300_000
                    }]
                })
            }
        );
        // The grouping may follow the argument.
        assert_eq!(
            parse("sum(rate(x_total{job=\"node\"}[5m])) by (node)").unwrap(),
            e
        );
    }

    #[test]
    fn precedence_and_modifiers() {
        let e = parse("a + b * 2 > bool on (node) c").unwrap();
        let Expr::Binary {
            op,
            lhs,
            return_bool,
            matching,
            ..
        } = e
        else {
            panic!()
        };
        assert_eq!(op, BinOp::Gt);
        assert!(return_bool);
        assert_eq!(
            matching,
            VectorMatching {
                on: true,
                labels: vec!["node".into()]
            }
        );
        let Expr::Binary { op, rhs, .. } = *lhs else {
            panic!()
        };
        assert_eq!(op, BinOp::Add);
        assert!(matches!(*rhs, Expr::Binary { op: BinOp::Mul, .. }));
        // Left associative.
        let Expr::Binary { lhs, .. } = parse("a - b - c").unwrap() else {
            panic!()
        };
        assert!(matches!(*lhs, Expr::Binary { op: BinOp::Sub, .. }));
    }

    #[test]
    fn offsets_and_ranges() {
        let Expr::Range { selector, range_ms } = parse("x[5m] offset 1h").unwrap() else {
            panic!()
        };
        assert_eq!((range_ms, selector.offset_ms), (300_000, 3_600_000));
        let Expr::Selector(s) = parse("x offset 30s").unwrap() else {
            panic!()
        };
        assert_eq!(s.offset_ms, 30_000);
    }

    #[test]
    fn alternation_is_literal_and_anchored() {
        let Expr::Selector(s) = parse("x{node=~\"node01|node02\"}").unwrap() else {
            panic!()
        };
        let m = &s.matchers[1];
        assert!(m.matches("node01") && m.matches("node02"));
        assert!(!m.matches("node01node02") && !m.matches("node0"));
        assert!(parse("x{node=~\"node.*\"}").is_err());
    }

    #[test]
    fn what_the_subset_refuses() {
        for bad in [
            "x[5m] + 1",
            "1 > 2",
            "rate(x)",
            "sum(x[5m])",
            "a + bool b",
            "a * on (n) group_left b",
            "a and b",
            "x{a!~\"b\"}",
            "{a=\"\"}",
            "x[5m:1m]",
            "1 + on (a) x",
            "predict_linear(x[1h])",
            "histogram_quantile(x, 0.9)",
            "abs(x)",
            "x %",
            "",
        ] {
            assert!(parse(bad).is_err(), "{bad} was accepted");
        }
        assert!(parse("1 > bool 2").is_ok());
        assert!(parse("-x").is_ok());
        assert!(parse("predict_linear(x[1h], 4 * 3600) < 0").is_ok());
        assert!(parse("histogram_quantile(0.99, sum by (le) (rate(x_bucket[5m])))").is_ok());
    }

    #[test]
    fn numbers() {
        assert_eq!(parse("1.5e3").unwrap(), Expr::Number(1500.0));
        assert_eq!(parse("-2").unwrap(), Expr::Number(-2.0));
        assert_eq!(parse("2e-3").unwrap(), Expr::Number(0.002));
    }
}
