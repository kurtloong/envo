use std::collections::BTreeMap;

use crate::model::{PlatformScope, StructuredEntry, StructuredEnvPayload};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedLine {
    Blank,
    Comment(String),
    Entry {
        key: String,
        value: String,
        export_prefix: bool,
        inline_comment: Option<String>,
        raw_lines: Vec<String>,
    },
}

pub fn parse_dotenv_lines(input: &str) -> Vec<ParsedLine> {
    let text = input.strip_prefix('\u{feff}').unwrap_or(input);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();

    let mut out = Vec::new();
    let mut i = 0;

    // Avoid trailing phantom empty line caused by final '\n'
    let effective_len = if lines.last() == Some(&"") && normalized.ends_with('\n') {
        lines.len() - 1
    } else {
        lines.len()
    };

    while i < effective_len {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            out.push(ParsedLine::Blank);
            i += 1;
            continue;
        }
        if trimmed.starts_with('#') {
            out.push(ParsedLine::Comment(line.to_string()));
            i += 1;
            continue;
        }

        let (export_prefix, rest) = if let Some(after) = trimmed.strip_prefix("export ") {
            (true, after.trim_start())
        } else {
            (false, trimmed)
        };

        let Some(eq_idx) = rest.find('=') else {
            out.push(ParsedLine::Comment(line.to_string()));
            i += 1;
            continue;
        };

        let key = rest[..eq_idx].trim();
        if !is_valid_env_key(key) {
            out.push(ParsedLine::Comment(line.to_string()));
            i += 1;
            continue;
        }

        let val_part = rest[eq_idx + 1..].trim_start();
        if val_part.starts_with('"') || val_part.starts_with('\'') {
            let quote = val_part.as_bytes()[0] as char;
            let mut raw_lines = vec![line.to_string()];
            let mut buf = String::from(&val_part[1..]);

            loop {
                if let Some((parsed_val, inline_comment)) = try_finish_quoted(&buf, quote) {
                    out.push(ParsedLine::Entry {
                        key: key.to_string(),
                        value: parsed_val,
                        export_prefix,
                        inline_comment,
                        raw_lines,
                    });
                    i += 1;
                    break;
                }
                i += 1;
                if i >= effective_len {
                    // Unterminated quote: treat accumulated text literally
                    out.push(ParsedLine::Entry {
                        key: key.to_string(),
                        value: unescape_double(&buf),
                        export_prefix,
                        inline_comment: None,
                        raw_lines,
                    });
                    break;
                }
                buf.push('\n');
                buf.push_str(lines[i]);
                raw_lines.push(lines[i].to_string());
            }
        } else {
            let (value, inline_comment) = split_unquoted_inline_comment(val_part);
            out.push(ParsedLine::Entry {
                key: key.to_string(),
                value,
                export_prefix,
                inline_comment,
                raw_lines: vec![line.to_string()],
            });
            i += 1;
        }
    }

    out
}

pub fn parse_dotenv_to_payload(input: &str) -> StructuredEnvPayload {
    let lines = parse_dotenv_lines(input);
    let mut entries: Vec<StructuredEntry> = Vec::new();
    let mut index_by_key: BTreeMap<String, usize> = BTreeMap::new();
    let mut pending_comments: Vec<String> = Vec::new();
    let mut order_counter = 0;

    for line in lines {
        match line {
            ParsedLine::Blank => {
                pending_comments.clear();
            }
            ParsedLine::Comment(c) => {
                pending_comments.push(c);
            }
            ParsedLine::Entry {
                key,
                value,
                inline_comment,
                ..
            } => {
                let comment = if !pending_comments.is_empty() {
                    Some(pending_comments.join("\n"))
                } else {
                    inline_comment
                };
                pending_comments.clear();

                if let Some(&idx) = index_by_key.get(&key) {
                    entries[idx].base_value = value;
                    if comment.is_some() {
                        entries[idx].comment = comment;
                    }
                } else {
                    let idx = entries.len();
                    index_by_key.insert(key.clone(), idx);
                    entries.push(StructuredEntry {
                        key,
                        base_value: value,
                        platform_scope: PlatformScope::All,
                        device_overrides: BTreeMap::new(),
                        comment,
                        order: order_counter,
                    });
                    order_counter += 1;
                }
            }
        }
    }

    StructuredEnvPayload {
        schema_version: 1,
        entries,
    }
}

pub fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn try_finish_quoted(buf: &str, quote: char) -> Option<(String, Option<String>)> {
    let chars: Vec<char> = buf.chars().collect();
    let mut idx = 0;
    let mut value = String::new();
    let mut escaped = false;

    while idx < chars.len() {
        let ch = chars[idx];
        if quote == '"' {
            if escaped {
                match ch {
                    'n' => value.push('\n'),
                    'r' => value.push('\r'),
                    't' => value.push('\t'),
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    other => {
                        value.push('\\');
                        value.push(other);
                    }
                }
                escaped = false;
                idx += 1;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                idx += 1;
                continue;
            }
        }

        if ch == quote {
            let rest: String = chars[idx + 1..].iter().collect();
            let trimmed_rest = rest.trim();
            let inline_comment = trimmed_rest
                .strip_prefix('#')
                .map(|c| c.trim().to_string());
            return Some((value, inline_comment));
        }

        value.push(ch);
        idx += 1;
    }

    None
}

fn unescape_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    if escaped {
        out.push('\\');
    }
    out
}

fn split_unquoted_inline_comment(raw: &str) -> (String, Option<String>) {
    let chars: Vec<char> = raw.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if ch == '#' && idx > 0 && chars[idx - 1].is_whitespace() {
            let val: String = chars[..idx].iter().collect();
            let comment: String = chars[idx + 1..].iter().collect();
            return (val.trim_end().to_string(), Some(comment.trim().to_string()));
        }
    }
    (raw.trim_end().to_string(), None)
}
