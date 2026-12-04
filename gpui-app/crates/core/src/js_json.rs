//! A tiny ordered JSON value plus a writer with a fixed output format:
//! insertion-ordered keys, two-space indent, `[]` / `{}` for empty containers, and
//! shortest round-trip number formatting (`600`, never serde_json's `600.0`). Used
//! wherever a file must stay byte-identical to files written by earlier versions
//! of the app.

use crate::util::js_number_to_string;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Insertion-ordered object.
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    /// Builds an object from `(key, value)` pairs, keeping the given order.
    pub fn obj<K: Into<String>>(pairs: impl IntoIterator<Item = (K, Json)>) -> Json {
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    /// Pretty-printed text in the fixed format described in the module docs.
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        write_value(self, 0, &mut out);
        out
    }
}

fn push_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_value(v: &Json, depth: usize, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        // NaN and +-Infinity are written as null.
        Json::Num(n) if !n.is_finite() => out.push_str("null"),
        Json::Num(n) => out.push_str(&js_number_to_string(*n)),
        Json::Str(s) => write_string(s, out),
        Json::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                push_indent(depth + 1, out);
                write_value(item, depth + 1, out);
            }
            out.push('\n');
            push_indent(depth, out);
            out.push(']');
        }
        Json::Obj(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, item)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                push_indent(depth + 1, out);
                write_string(k, out);
                out.push_str(": ");
                write_value(item, depth + 1, out);
            }
            out.push('\n');
            push_indent(depth, out);
            out.push('}');
        }
    }
}

/// String escaping that keeps existing files byte-identical: `"` `\` and the C0
/// controls are escaped; DEL, U+2028 and U+2029 are written raw. (Lone surrogates cannot occur in a Rust `str`.)
fn write_string(s: &str, out: &mut String) {
    out.push('"');
    // Nothing to escape (every other character is written raw): copy in one go.
    if !s.bytes().any(|b| b < 0x20 || b == b'"' || b == b'\\') {
        out.push_str(s);
        out.push('"');
        return;
    }
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_have_no_fractional_part() {
        assert_eq!(Json::Num(600.0).to_pretty_string(), "600");
        assert_eq!(Json::Num(-0.0).to_pretty_string(), "0");
        assert_eq!(Json::Num(1.5).to_pretty_string(), "1.5");
        assert_eq!(Json::Num(f64::NAN).to_pretty_string(), "null");
    }

    #[test]
    fn pretty_prints_like_json_stringify_indent_2() {
        let v = Json::obj([
            ("a", Json::Num(1.0)),
            ("b", Json::Arr(vec![])),
            ("c", Json::obj(Vec::<(String, Json)>::new())),
            (
                "d",
                Json::Arr(vec![Json::Bool(true), Json::Null, Json::str("x")]),
            ),
            ("e", Json::obj([("f", Json::Num(0.5))])),
        ]);
        let want = "{\n  \"a\": 1,\n  \"b\": [],\n  \"c\": {},\n  \"d\": [\n    true,\n    null,\n    \"x\"\n  ],\n  \"e\": {\n    \"f\": 0.5\n  }\n}";
        assert_eq!(v.to_pretty_string(), want);
    }

    #[test]
    fn strings_are_escaped_like_json_stringify() {
        assert_eq!(
            Json::str("a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}\u{2028}é😀").to_pretty_string(),
            "\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\u{7f}\u{2028}é😀\""
        );
    }

    #[test]
    fn output_is_parseable_by_serde_json() {
        let v = Json::obj([("k\"ey", Json::str("va\nl")), ("n", Json::Num(1e21))]);
        let parsed: serde_json::Value =
            serde_json::from_str(&v.to_pretty_string()).unwrap_or_default();
        assert_eq!(parsed["k\"ey"], "va\nl");
        assert_eq!(parsed["n"], 1e21);
    }
}
