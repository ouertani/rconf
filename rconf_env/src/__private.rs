//! Helpers called by the generated code. Not public API.

use std::fmt::Display;

use crate::{EnumValue, ErrorKind, FieldError, Source};

pub use crate::{Config, Error};

/// Static description of a field.
pub struct Field {
    pub id: &'static str,
    pub env: Option<&'static str>,
    pub secret: bool,
    /// Report `Missing` when there is no value and no default.
    pub required: bool,
}
impl Field {
    fn invalid(&self, value: &str, reason: impl Display) -> FieldError {
        let value = (!self.secret).then(|| value.to_string());
        FieldError::new(
            self.id,
            self.env,
            ErrorKind::Invalid {
                value,
                reason: reason.to_string(),
            },
        )
    }

    /// The raw env value; `None` when unset, or after recording an error.
    fn raw(&self, source: &Source, errors: &mut Vec<FieldError>) -> Result<Option<String>, ()> {
        let Some(env) = self.env else {
            return Ok(None);
        };
        source.get(env).map_err(|()| {
            errors.push(FieldError::new(self.id, self.env, ErrorKind::NotUnicode));
        })
    }

    fn resolve<T>(
        &self,
        parsed: Result<Option<T>, ()>,
        default: Option<fn() -> T>,
        errors: &mut Vec<FieldError>,
    ) -> Option<T> {
        match parsed {
            Ok(Some(v)) => Some(v),
            Err(()) => None,
            Ok(None) => {
                let v = default.map(|d| d());
                if v.is_none() && self.required {
                    errors.push(FieldError::new(self.id, self.env, ErrorKind::Missing));
                }
                v
            }
        }
    }
}

/// A single-value field.
pub fn scalar<T, E: Display>(
    source: &Source,
    errors: &mut Vec<FieldError>,
    field: &Field,
    parse: impl Fn(&str) -> Result<T, E>,
    default: Option<fn() -> T>,
) -> Option<T> {
    let parsed = field.raw(source, errors).and_then(|raw| {
        raw.map(|raw| parse(&raw).map_err(|e| errors.push(field.invalid(&raw, e))))
            .transpose()
    });
    field.resolve(parsed, default, errors)
}

/// A list field: the env value is comma-separated, each element trimmed.
pub fn list<T, E: Display>(
    source: &Source,
    errors: &mut Vec<FieldError>,
    field: &Field,
    parse: impl Fn(&str) -> Result<T, E>,
    default: Option<fn() -> Vec<T>>,
) -> Option<Vec<T>> {
    let parsed = field.raw(source, errors).and_then(|raw| {
        raw.map(|raw| {
            rconf_env_core::values::split_list(&raw)
                .map(&parse)
                .collect::<Result<Vec<T>, E>>()
                .map_err(|e| errors.push(field.invalid(&raw, e)))
        })
        .transpose()
    });
    field.resolve(parsed, default, errors)
}

/// A nested config struct; its errors are added to `errors`.
pub fn nested<T: Config>(source: &Source, errors: &mut Vec<FieldError>) -> Option<T> {
    T::from_source(source)
        .map_err(|e| errors.extend(e.into_errors()))
        .ok()
}

/// Parses a default that the macro already validated.
pub fn default<T, E: Display>(id: &str, value: &str, parse: impl Fn(&str) -> Result<T, E>) -> T {
    parse(value).unwrap_or_else(|e| panic!("invalid default `{value}` for `{id}`: {e}"))
}

pub fn parse_bool(s: &str) -> Result<bool, String> {
    rconf_env_core::values::parse_bool(s)
}

/// `FromStr`, reporting the error as a string.
pub fn parse_from_str<T: std::str::FromStr>(s: &str) -> Result<T, String>
where
    T::Err: Display,
{
    s.parse::<T>().map_err(|e| e.to_string())
}

/// An enum value, listing the accepted names on error.
pub fn parse_enum<T: EnumValue>(s: &str, ignore_case: bool) -> Result<T, String> {
    T::from_name(s, ignore_case).ok_or_else(|| {
        let names: Vec<&str> = T::variants().iter().map(EnumValue::name).collect();
        format!("expected one of {}", names.join(", "))
    })
}

/// Formats an enum value for `iter_map()`.
pub fn enum_name<T: EnumValue>(v: &T) -> String {
    v.name().to_string()
}

/// Loads `T`, exiting with status 2 and the error on stderr on failure (like a CLI parser would).
/// With `help`, a `--help` / `-h` argument prints the help and exits with status 0 first.
pub fn parse_or_exit<T: Config>(source: &Source, help: bool) -> T {
    if help && help_requested(std::env::args_os().skip(1)) {
        print!("{}", crate::help::render::<T>());
        std::process::exit(0)
    }
    T::from_source(source).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        if help {
            eprintln!("\nFor more information, try '--help'.");
        }
        std::process::exit(2)
    })
}

fn help_requested(mut args: impl Iterator<Item = std::ffi::OsString>) -> bool {
    args.any(|a| a == "--help" || a == "-h")
}

/// `A|B|C`: the accepted names of an enum, for `--help`.
pub fn enum_values<T: EnumValue>() -> String {
    let names: Vec<&str> = T::variants().iter().map(EnumValue::name).collect();
    names.join("|")
}

pub use crate::EnvVar;

#[cfg(test)]
mod tests {
    use super::help_requested;

    #[test]
    fn detects_help_flags() {
        let args = |a: &[&str]| a.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        assert!(help_requested(args(&["--help"]).into_iter()));
        assert!(help_requested(args(&["x", "-h"]).into_iter()));
        assert!(!help_requested(args(&["--helpme", "h"]).into_iter()));
        assert!(!help_requested(args(&[]).into_iter()));
    }
}
