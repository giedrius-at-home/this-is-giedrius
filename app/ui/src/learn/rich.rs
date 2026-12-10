//! The small markup lessons are written in, and its drawing: paragraphs,
//! `**bold**`, `*emphasis*`, `` `code` ``, fenced code blocks, `- ` and
//! `1. ` lists, and `> ` notes.

use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Plain(String),
    Bold(String),
    Em(String),
    Code(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Para(Vec<Span>),
    /// A fenced block, with the language after the fence.
    Code(String, String),
    List(bool, Vec<Vec<Span>>),
    Note(Vec<Span>),
}

/// The spans of one run of text. A marker with no partner is plain text.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let found = [("**", 0), ("`", 1), ("*", 2)]
            .into_iter()
            .find_map(|(mark, kind)| {
                let inner = rest.strip_prefix(mark)?;
                let end = inner.find(mark)?;
                (end > 0).then_some((kind, &inner[..end], &inner[end + mark.len()..]))
            });
        match found {
            Some((kind, inner, after)) => {
                if !plain.is_empty() {
                    out.push(Span::Plain(std::mem::take(&mut plain)));
                }
                out.push(match kind {
                    0 => Span::Bold(inner.to_owned()),
                    1 => Span::Code(inner.to_owned()),
                    _ => Span::Em(inner.to_owned()),
                });
                rest = after;
            }
            None => {
                let mut chars = rest.chars();
                if let Some(c) = chars.next() {
                    plain.push(c);
                }
                rest = chars.as_str();
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span::Plain(plain));
    }
    out
}

/// The text after a list marker (`- ` or `1. `), and whether it is numbered.
fn item(line: &str) -> Option<(bool, &str)> {
    if let Some(rest) = line.strip_prefix("- ") {
        return Some((false, rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0)
        .then(|| line[digits..].strip_prefix(". "))
        .flatten()
        .map(|rest| (true, rest))
}

/// `text` cut into blocks.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    fn flush(para: &mut Vec<&str>, out: &mut Vec<Block>) {
        if para.is_empty() {
            return;
        }
        let lines = std::mem::take(para);
        if let Some(items) = lines.iter().map(|l| item(l)).collect::<Option<Vec<_>>>() {
            let numbered = items.first().is_some_and(|i| i.0);
            out.push(Block::List(
                numbered,
                items.into_iter().map(|i| spans(i.1)).collect(),
            ));
        } else if lines.iter().all(|l| l.starts_with("> ")) {
            let joined: Vec<&str> = lines.iter().map(|l| &l[2..]).collect();
            out.push(Block::Note(spans(&joined.join(" "))));
        } else {
            out.push(Block::Para(spans(&lines.join(" "))));
        }
    }
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(language) = line.trim_start().strip_prefix("```") {
            flush(&mut para, &mut out);
            let mut code = Vec::new();
            for line in lines.by_ref() {
                if line.trim_start().starts_with("```") {
                    break;
                }
                code.push(line);
            }
            out.push(Block::Code(language.trim().to_owned(), code.join("\n")));
        } else if line.trim().is_empty() {
            flush(&mut para, &mut out);
        } else {
            para.push(line.trim());
        }
    }
    flush(&mut para, &mut out);
    out
}

fn inline(parts: Vec<Span>) -> impl IntoView {
    parts
        .into_iter()
        .map(|span| match span {
            Span::Plain(t) => view! { <span>{t}</span> }.into_any(),
            Span::Bold(t) => {
                view! { <strong class="font-semibold text-fg">{t}</strong> }.into_any()
            }
            Span::Em(t) => view! { <em>{t}</em> }.into_any(),
            Span::Code(t) => view! { <code class="lesson-code">{t}</code> }.into_any(),
        })
        .collect_view()
}

/// Lesson markup, drawn.
#[component]
pub fn Rich(#[prop(into)] text: String, #[prop(optional, into)] class: String) -> impl IntoView {
    let body = blocks(&text)
        .into_iter()
        .map(|block| match block {
            Block::Para(parts) => view! { <p>{inline(parts)}</p> }.into_any(),
            Block::Code(_, code) => view! { <pre class="lesson-pre"><code>{code}</code></pre> }.into_any(),
            Block::List(true, items) => view! {
                <ol class="grid list-decimal gap-1.5 pl-5">
                    {items.into_iter().map(|i| view! { <li>{inline(i)}</li> }).collect_view()}
                </ol>
            }
            .into_any(),
            Block::List(false, items) => view! {
                <ul class="grid list-disc gap-1.5 pl-5">
                    {items.into_iter().map(|i| view! { <li>{inline(i)}</li> }).collect_view()}
                </ul>
            }
            .into_any(),
            Block::Note(parts) => view! {
                <p class="rounded-lg border border-border bg-card-muted px-4 py-3">{inline(parts)}</p>
            }
            .into_any(),
        })
        .collect_view();
    view! { <div class=format!("lesson-prose grid gap-3 {class}")>{body}</div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_are_marked() {
        assert_eq!(
            spans("A **bit** is `0` or *one*."),
            vec![
                Span::Plain("A ".into()),
                Span::Bold("bit".into()),
                Span::Plain(" is ".into()),
                Span::Code("0".into()),
                Span::Plain(" or ".into()),
                Span::Em("one".into()),
                Span::Plain(".".into()),
            ]
        );
        // A lone marker is text, and code keeps its stars.
        assert_eq!(spans("2 * 3 = 6"), vec![Span::Plain("2 * 3 = 6".into())]);
        assert_eq!(spans("`a * b`"), vec![Span::Code("a * b".into())]);
        assert_eq!(spans("2 × 2 × 2"), vec![Span::Plain("2 × 2 × 2".into())]);
    }

    #[test]
    fn text_is_cut_into_blocks() {
        let text = "First line\nsame paragraph.\n\n- one\n- **two**\n\n```rust\nlet x = 1;\n\nlet y = 2;\n```\n\n> Mind this.\n\n1. a\n2. b";
        let blocks = blocks(text);
        assert_eq!(blocks.len(), 5);
        assert_eq!(
            blocks[0],
            Block::Para(vec![Span::Plain("First line same paragraph.".into())])
        );
        assert!(matches!(&blocks[1], Block::List(false, items) if items.len() == 2));
        assert_eq!(
            blocks[2],
            Block::Code("rust".into(), "let x = 1;\n\nlet y = 2;".into())
        );
        assert!(matches!(&blocks[3], Block::Note(_)));
        assert!(matches!(&blocks[4], Block::List(true, items) if items.len() == 2));
    }
}
