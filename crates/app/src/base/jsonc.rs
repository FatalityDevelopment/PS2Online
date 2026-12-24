//! JSON with comments: settings.json is read with its comments and trailing commas,
//! and one top-level property is set by editing the text in place, so the user's comments and layout survive.

use serde_json::Value;

/// The text with comments and trailing commas removed (strings kept as they are), ready for serde_json.
fn strip(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let start = i;
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                out.push_str(&text[start..i]);
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
            }
            b',' => {
                // A comma followed only by whitespace and comments before a closing bracket is a trailing comma.
                let j = skip_trivia(b, i + 1);
                if !matches!(b.get(j), Some(b'}') | Some(b']')) {
                    out.push(',');
                }
                i += 1;
            }
            _ => {
                let ch = text[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

pub fn parse(text: &str) -> Result<Value, serde_json::Error> {
    let stripped = strip(text);
    if stripped.trim().is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_str(&stripped)
}

/// Skips whitespace and comments from `i`.
fn skip_trivia(b: &[u8], mut i: usize) -> usize {
    loop {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if b.get(i) == Some(&b'/') && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if b.get(i) == Some(&b'/') && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
        } else {
            return i;
        }
    }
}

/// The end of the JSON value starting at `i` (strings, nesting and comments respected).
fn value_end(b: &[u8], mut i: usize) -> usize {
    let mut depth = 0i32;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                if depth == 0 {
                    return i.min(b.len());
                }
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            b',' if depth == 0 => return i,
            b'/' if b.get(i + 1) == Some(&b'/') || b.get(i + 1) == Some(&b'*') => {
                let j = skip_trivia(b, i);
                if depth == 0 {
                    return i;
                }
                i = j;
                continue;
            }
            b'\n' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// Sets top-level `key` to `value` (removes it for `None`) in the text of a JSON object, keeping the rest as is.
pub fn set_property(text: &str, key: &str, value: Option<&Value>) -> String {
    let b = text.as_bytes();
    let open = match text.find('{') {
        Some(i) => i,
        None => {
            return match value {
                Some(v) => format!(
                    "{{\n    {}: {}\n}}\n",
                    serde_json::to_string(key).unwrap_or_default(),
                    v
                ),
                None => "{}\n".to_owned(),
            };
        }
    };
    // Walk the top-level members, looking for `key`.
    let mut i = open + 1;
    let mut last_member_end = None;
    loop {
        i = skip_trivia(b, i);
        if i >= b.len() || b[i] == b'}' {
            break;
        }
        if b[i] == b',' {
            i += 1;
            continue;
        }
        if b[i] != b'"' {
            break;
        }
        let key_start = i;
        let key_end = value_end(b, i);
        let name: Option<String> = serde_json::from_str(&text[key_start..key_end]).ok();
        let mut j = skip_trivia(b, key_end);
        if b.get(j) == Some(&b':') {
            j += 1;
        }
        let v_start = skip_trivia(b, j);
        let v_end = value_end(b, v_start);
        if name.as_deref() == Some(key) {
            return match value {
                Some(v) => format!("{}{}{}", &text[..v_start], v, &text[v_end..]),
                None => {
                    // Remove the member and the comma that follows (or precedes) it.
                    let mut end = skip_trivia(b, v_end);
                    if b.get(end) == Some(&b',') {
                        end += 1;
                        format!(
                            "{}{}",
                            &text[..key_start],
                            text[end..]
                                .trim_start_matches([' ', '\t'])
                                .trim_start_matches(['\r', '\n'])
                        )
                    } else {
                        let before = text[..key_start].trim_end();
                        let before = before.strip_suffix(',').unwrap_or(before);
                        format!("{}\n{}", before, &text[end..])
                    }
                }
            };
        }
        last_member_end = Some(v_end);
        i = v_end;
    }
    let Some(v) = value else {
        return text.to_owned();
    };
    let member = format!("{}: {}", serde_json::to_string(key).unwrap_or_default(), v);
    match last_member_end {
        Some(end) => format!("{},\n    {}{}", &text[..end], member, &text[end..]),
        None => {
            let close = text[open..].find('}').map(|c| open + c).unwrap_or(text.len());
            format!("{}{{\n    {}\n{}", &text[..open], member, &text[close..])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_trailing_comma_may_be_followed_by_a_comment() {
        assert_eq!(
            parse("{\n  \"a\": 1, // the last one\n  /* or so */\n}").unwrap(),
            json!({"a": 1})
        );
        assert_eq!(
            parse("{\"a\": [1, /* two */ 2,], // more\n \"b\": 3}").unwrap(),
            json!({"a": [1, 2], "b": 3})
        );
    }

    #[test]
    fn parses_comments_and_trailing_commas() {
        let v = parse("{\n  // a comment\n  \"a\": 1, /* b */ \"s\": \"x // not a comment\",\n}")
            .unwrap();
        assert_eq!(v, json!({"a": 1, "s": "x // not a comment"}));
        assert_eq!(parse("").unwrap(), json!({}));
    }

    #[test]
    fn sets_a_property_keeping_comments() {
        let text =
            "{\n    // font\n    \"editor.fontSize\": 14,\n    \"files.exclude\": [\".git\"]\n}\n";
        let out = set_property(text, "editor.fontSize", Some(&json!(16)));
        assert!(out.contains("// font"));
        assert_eq!(parse(&out).unwrap(), json!({"editor.fontSize": 16, "files.exclude": [".git"]}));

        let added = set_property(text, "editor.wordWrap", Some(&json!("on")));
        assert_eq!(parse(&added).unwrap()["editor.wordWrap"], json!("on"));
        assert!(added.contains("// font"));

        let removed = set_property(text, "editor.fontSize", None);
        assert_eq!(parse(&removed).unwrap(), json!({"files.exclude": [".git"]}));

        let last_removed = set_property(text, "files.exclude", None);
        assert_eq!(parse(&last_removed).unwrap(), json!({"editor.fontSize": 14}));

        assert_eq!(
            parse(&set_property("{}", "a", Some(&json!(true)))).unwrap(),
            json!({"a": true})
        );
    }
}
