//! `type = "duration"` support: per-backend parser / formatter, feature gating, and
//! compile-time validation of defaults.
use proc_macro2::TokenStream;
use quote::quote;
use rconf_env_core::{
    CHRONO_DURATION, DURATION, JIFF_DURATION, Spec,
    duration::{self, parse_for},
};

struct Backend {
    /// Name used in `backend = "..."` and, for chrono/jiff, the `rconf_env` feature.
    name: &'static str,
    parse: &'static str,
    format: &'static str,
    enabled: bool,
    /// Range / sign rules, shared with the runtime parsers.
    kind: duration::Backend,
}

/// The backend of a duration field (`T` or `Vec<T>`), or `None` for any other type.
fn backend(field_type: &str) -> Option<Backend> {
    let elem = field_type
        .strip_prefix("Vec<")
        .and_then(|t| t.strip_suffix('>'))
        .unwrap_or(field_type);
    let backend = if elem == DURATION {
        Backend {
            name: "std",
            parse: "rconf_env::duration::parse_std",
            format: "rconf_env::duration::format_std",
            enabled: true,
            kind: duration::Backend::Std,
        }
    } else if elem == CHRONO_DURATION {
        Backend {
            name: "chrono",
            parse: "rconf_env::duration::parse_chrono",
            format: "rconf_env::duration::format_chrono",
            enabled: cfg!(feature = "chrono"),
            kind: duration::Backend::Chrono,
        }
    } else if elem == JIFF_DURATION {
        Backend {
            name: "jiff",
            parse: "rconf_env::duration::parse_jiff",
            format: "rconf_env::duration::format_jiff",
            enabled: cfg!(feature = "jiff"),
            kind: duration::Backend::Jiff,
        }
    } else {
        return None;
    };
    Some(backend)
}

/// chrono/jiff durations need the matching `rconf_env` feature; secrets are not supported because
/// the value parser yields the bare duration type.
pub(crate) fn check_field(field: &Spec) {
    let Some(b) = backend(&field.field_type) else {
        return;
    };
    assert!(
        b.enabled,
        "Field `{}` uses `backend = \"{}\"`, which requires the `{}` feature: \
         rconf_env = {{ version = \"...\", features = [\"{}\"] }}",
        field.id, b.name, b.name, b.name
    );
    assert!(
        !field.secret,
        "Field `{}`: `secret = true` is not supported for `type = \"duration\"`",
        field.id
    );
}

/// `rconf_env::duration::parse_*` for a duration element type, `None` otherwise.
pub(crate) fn parse_fn(elem_type: &str) -> Option<TokenStream> {
    let b = backend(elem_type)?;
    Some(b.parse.parse().unwrap())
}

/// `rconf_env::duration::format_*(value)` for a duration element type, `None` otherwise.
/// `value` must be a reference to the duration.
pub(crate) fn format_expr(elem_type: &str, value: &TokenStream) -> Option<TokenStream> {
    let b = backend(elem_type)?;
    let format: TokenStream = b.format.parse().unwrap();
    Some(quote! { #format(#value) })
}

/// Rejects a default that is malformed or outside the backend's range at compile time, with the
/// same check (`rconf_env_core::duration::parse_for`) the runtime parser applies.
pub(crate) fn check_default(field: &Spec, value: &str) {
    let Some(b) = backend(&field.field_type) else {
        return;
    };
    if let Err(e) = parse_for(value, b.kind) {
        panic!("Invalid duration default in field `{}`: {e}", field.id);
    }
}
