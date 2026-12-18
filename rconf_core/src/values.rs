//! Value parsers shared by the macro (compile-time `default` checks) and the runtime loader, so a
//! default is accepted at build time exactly when the same string would be accepted from the
//! environment.

/// Parses a boolean: `true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off`, ignoring case and
/// surrounding whitespace.
///
/// # Errors
/// Any other value.
pub fn parse_bool(s: &str) -> Result<bool, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err("expected one of true, false, 1, 0, yes, no, on, off".to_string()),
    }
}

/// Splits a list value (`a,b,c`) into its trimmed elements. An empty string is an empty list.
pub fn split_list(s: &str) -> impl Iterator<Item = &str> {
    s.split(',')
        .map(str::trim)
        .filter(move |_| !s.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bools() {
        for t in ["true", "TRUE", " 1 ", "yes", "On"] {
            assert_eq!(parse_bool(t), Ok(true), "{t}");
        }
        for f in ["false", "False", "0", "no", "OFF"] {
            assert_eq!(parse_bool(f), Ok(false), "{f}");
        }
        assert!(parse_bool("maybe").is_err());
        assert!(parse_bool("").is_err());
    }

    #[test]
    fn lists() {
        assert_eq!(split_list("a, b ,c").collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(split_list("  ").count(), 0);
        assert_eq!(split_list("a,,b").collect::<Vec<_>>(), ["a", "", "b"]);
    }
}
