use serde_json::Value;

/// Parses JSON as found in real AC mods: BOM, Windows-1252, comments, trailing commas,
/// raw control characters inside strings. Returns `None` when nothing works.
pub fn parse(bytes: &[u8]) -> Option<Value> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0,
    };
    if text.trim().is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<Value>(&text) {
        return Some(v);
    }
    json5::from_str::<Value>(&escape_controls_in_strings(&text)).ok()
}

fn escape_controls_in_strings(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
                out.push(c);
                continue;
            }
            match c {
                '\u{5c}' => {
                    escaped = true;
                    out.push(c);
                }
                '"' => {
                    in_string = false;
                    out.push(c);
                }
                '\u{a}' => out.push_str("\u{5c}n"),
                '\u{d}' => {}
                '\u{9}' => out.push_str("\u{5c}t"),
                c if (c as u32) < 0x20 => out.push(' '),
                c => out.push(c),
            }
        } else {
            if c == '"' {
                in_string = true;
            }
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_json() {
        assert_eq!(parse(br#"{"a":1}"#).unwrap()["a"], 1);
    }

    #[test]
    fn bom_comments_and_trailing_commas() {
        let v =
            parse(b"\xEF\xBB\xBF{\n // c\n \"a\": [1, 2,],\n /* b */ \"b\": \"x\",\n}").unwrap();
        assert_eq!(v["a"][1], 2);
        assert_eq!(v["b"], "x");
    }

    #[test]
    fn windows_1252_and_raw_newlines_in_strings() {
        let v = parse(b"{\"name\":\"Citro\xEBn\",\"d\":\"one\ntwo\ttab\"}").unwrap();
        assert_eq!(v["name"], "Citro\u{eb}n");
        assert_eq!(v["d"], "one\ntwo\ttab");
    }

    #[test]
    fn hopeless_input_is_none() {
        assert!(parse(br#"{"name": "Broken "quoted" name", "brand": }"#).is_none());
        assert!(parse(b"").is_none());
    }
}
