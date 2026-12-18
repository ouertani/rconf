//! `default = ...` handling: compile-time validation of defaults and the generated default
//! closures. A default is checked with the same rules the runtime applies to env values, so a
//! build only succeeds when every default would load.
use proc_macro2::TokenStream;
use quote::quote;
use rconf_env_core::{Spec, TomlValue, URL, values::parse_bool};

use crate::{duration, nonzero, url::check_url_default};

/// Rejects a default the runtime parser for `elem_type` would refuse, naming the field.
pub(crate) fn check_default(field: &Spec, elem_type: &str, value: &str) {
    let invalid = |reason: &dyn std::fmt::Display| -> ! {
        panic!(
            "Invalid default `{value}` in field `{}` ({elem_type}): {reason}",
            field.id
        )
    };
    macro_rules! check {
        ($($name:literal => $ty:ty),* $(,)?) => {
            match elem_type {
                $($name => {
                    if let Err(e) = value.parse::<$ty>() {
                        invalid(&e);
                    }
                })*
                _ => {}
            }
        };
    }
    check!(
        "i8" => i8, "i16" => i16, "i32" => i32, "i64" => i64, "isize" => i64,
        "u8" => u8, "u16" => u16, "u32" => u32, "u64" => u64, "usize" => u64,
        "f32" => f32, "f64" => f64, "char" => char,
    );
    if elem_type == "bool"
        && let Err(e) = parse_bool(value)
    {
        invalid(&e);
    }
    if elem_type == URL {
        check_url_default(value, &field.id);
    }
    duration::check_default(field, value);
    nonzero::check_default(field, value);
}

/// The string form of one element of an array default: TOML integers, floats and booleans are
/// written as the runtime would read them from an env var.
pub(crate) fn element_string(field: &Spec, v: &TomlValue) -> String {
    match v {
        TomlValue::String(s) => s.clone(),
        TomlValue::Integer(i) => i.to_string(),
        TomlValue::Float(f) => f.to_string(),
        TomlValue::Boolean(b) => b.to_string(),
        other => panic!(
            "Invalid default element `{other}` in field `{}`: expected a string, number or boolean",
            field.id
        ),
    }
}

/// `rconf_env::__private::default(id, "value", parser)`: one validated default value.
pub(crate) fn default_value(field: &Spec, value: &str, parser: &TokenStream) -> TokenStream {
    let id = &field.id;
    quote! { rconf_env::__private::default(#id, #value, #parser) }
}
