//! A10: generated TOML string values escape Windows backslashes and quotes.

use super::toml_escape;

/// Minimal round-trip check for a TOML basic string: parse backslash escapes.
fn toml_unquote(value: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                let code = u32::from_str_radix(&hex, 16).map_err(|e| e.to_string())?;
                out.push(char::from_u32(code).ok_or_else(|| "bad unicode".to_owned())?);
            }
            Some(other) => return Err(format!("invalid TOML escape \\{other}")),
            None => return Err("trailing backslash".to_owned()),
        }
    }
    Ok(out)
}

#[test]
fn generated_manifest_round_trips_windows_and_quoted_paths() {
    let windows = r"C:\Users\dev\Zelo\crates\zelo";
    let escaped = toml_escape(windows);
    assert!(
        !escaped.contains('\\') || escaped.contains("\\\\"),
        "backslashes are escaped: {escaped}"
    );
    assert_eq!(toml_unquote(&escaped), Ok(windows.to_owned()));

    let quoted = r#"/tmp/weird "checkout"/crates/zelo"#;
    let escaped_quoted = toml_escape(quoted);
    assert!(
        escaped_quoted.contains("\\\""),
        "quotes are escaped: {escaped_quoted}"
    );
    assert_eq!(toml_unquote(&escaped_quoted), Ok(quoted.to_owned()));

    let line = format!("zelo = {{ path = \"{escaped}\", default-features = false }}");
    assert!(
        line.chars().all(|c| !c.is_control()),
        "generated manifest line stays one line: {line}"
    );

    assert_eq!(toml_escape("line\nbreak"), "line\\nbreak");
    assert_eq!(toml_escape("tab\there"), "tab\\there");
}
