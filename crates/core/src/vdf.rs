//! Reads the text files where Steam keeps its settings.

use std::iter::Peekable;
use std::str::Chars;

/// A value, or a block of named values in their order.
#[derive(Clone, Debug, PartialEq)]
pub enum Vdf {
    Text(String),
    Block(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Reads a whole file, or returns `None` if it is cut off or broken.
    pub fn parse(text: &str) -> Option<Self> {
        block(&mut text.chars().peekable(), false)
    }

    /// Follows names from this block. Steam changes their case between files.
    pub fn get(&self, path: &[&str]) -> Option<&Self> {
        path.iter().try_fold(self, |at, name| {
            at.children()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value)
        })
    }

    pub fn text(&self, path: &[&str]) -> Option<&str> {
        match self.get(path)? {
            Self::Text(text) => Some(text),
            Self::Block(_) => None,
        }
    }

    /// The values of a block, or nothing for a text.
    pub fn children(&self) -> impl Iterator<Item = (&str, &Self)> {
        let children = match self {
            Self::Text(_) => &[],
            Self::Block(children) => children.as_slice(),
        };
        children.iter().map(|(key, value)| (key.as_str(), value))
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn block(chars: &mut Peekable<Chars>, inner: bool) -> Option<Vdf> {
    let mut children = Vec::new();
    loop {
        let key = match token(chars)? {
            Some(Token::Text(key)) => key,
            Some(Token::Close) if inner => return Some(Vdf::Block(children)),
            None if !inner => return Some(Vdf::Block(children)),
            _ => return None,
        };
        let value = match token(chars)?? {
            Token::Text(text) => Vdf::Text(text),
            Token::Open => block(chars, true)?,
            Token::Close => return None,
        };
        children.push((key, value));
    }
}

/// The next token, `Some(None)` at the end, or `None` if a text is not closed.
fn token(chars: &mut Peekable<Chars>) -> Option<Option<Token>> {
    loop {
        match chars.next() {
            None => return Some(None),
            Some('{') => return Some(Some(Token::Open)),
            Some('}') => return Some(Some(Token::Close)),
            Some('"') => return Some(Some(Token::Text(quoted(chars)?))),
            Some('/') if chars.peek() == Some(&'/') => {
                chars.by_ref().find(|c| *c == '\n');
            }
            Some(c) if c.is_whitespace() => {}
            Some(first) => {
                let mut text = String::from(first);
                while let Some(c) =
                    chars.next_if(|c| !c.is_whitespace() && !matches!(c, '"' | '{' | '}'))
                {
                    text.push(c);
                }
                return Some(Some(Token::Text(text)));
            }
        }
    }
}

fn quoted(chars: &mut Peekable<Chars>) -> Option<String> {
    let mut text = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(text),
            '\\' => match chars.next()? {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                other => text.push(other),
            },
            c => text.push(c),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
"Root"
{
    // a comment
    "Path"    "C:\\Games\\Foo"
    "quote"   "say \"hi\""
    "Inner" { "Key" "value" }
}
"#;

    #[test]
    fn reads_nested_values_with_any_case() {
        let root = Vdf::parse(TEXT).unwrap();
        assert_eq!(root.text(&["root", "INNER", "key"]), Some("value"));
        assert_eq!(root.text(&["Root", "path"]), Some(r"C:\Games\Foo"));
        assert_eq!(root.text(&["Root", "quote"]), Some("say \"hi\""));
        assert_eq!(root.text(&["Root", "missing"]), None);
        assert_eq!(root.get(&["Root"]).unwrap().children().count(), 3);
    }

    #[test]
    fn cut_off_text_is_refused() {
        for end in [TEXT.len() - 3, TEXT.find("value").unwrap() + 2] {
            assert!(Vdf::parse(&TEXT[..end]).is_none());
        }
    }
}
