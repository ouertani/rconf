//! Errors reported when a configuration cannot be loaded.

use std::fmt;

/// Why one field could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// A required field (no `default`, not `optional`) whose env var is not set.
    Missing,
    /// The env var is set but its value does not parse into the field's type.
    Invalid {
        /// The raw value, or `None` for `secret = true` fields, whose value is never echoed.
        value: Option<String>,
        /// What the parser reported.
        reason: String,
    },
    /// The env var is set but is not valid Unicode.
    NotUnicode,
}

/// One field that could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    field: String,
    env: Option<String>,
    kind: ErrorKind,
}
impl FieldError {
    #[doc(hidden)]
    #[must_use]
    pub fn new(field: &str, env: Option<&str>, kind: ErrorKind) -> Self {
        Self {
            field: field.to_string(),
            env: env.map(str::to_string),
            kind,
        }
    }
    /// The field id, e.g. `myconfig.database.url`.
    #[must_use]
    pub fn field(&self) -> &str {
        &self.field
    }
    /// The environment variable the value was read from, if the field has one.
    #[must_use]
    pub fn env(&self) -> Option<&str> {
        self.env.as_deref()
    }
    /// What went wrong.
    #[must_use]
    pub const fn kind(&self) -> &ErrorKind {
        &self.kind
    }
}
impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let field = &self.field;
        match (&self.kind, &self.env) {
            (ErrorKind::Missing, Some(env)) => {
                write!(
                    f,
                    "missing value for `{field}`: set the environment variable `{env}`"
                )
            }
            (ErrorKind::Missing, None) => write!(f, "missing value for `{field}`"),
            (ErrorKind::Invalid { value, reason }, env) => {
                write!(f, "invalid value ")?;
                if let Some(value) = value {
                    write!(f, "`{value}` ")?;
                }
                write!(f, "for `{field}`")?;
                if let Some(env) = env {
                    write!(f, " (env `{env}`)")?;
                }
                write!(f, ": {reason}")
            }
            (ErrorKind::NotUnicode, env) => {
                write!(f, "invalid value for `{field}`")?;
                if let Some(env) = env {
                    write!(f, " (env `{env}`)")?;
                }
                write!(f, ": not valid Unicode")
            }
        }
    }
}

/// Every field that failed to load. Loading never stops at the first problem, so one run reports
/// all missing and malformed variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    errors: Vec<FieldError>,
}
impl Error {
    #[doc(hidden)]
    #[must_use]
    pub const fn new(errors: Vec<FieldError>) -> Self {
        Self { errors }
    }
    /// The individual field errors, in field order.
    #[must_use]
    pub fn errors(&self) -> &[FieldError] {
        &self.errors
    }
    /// Consumes the error, returning the field errors.
    #[must_use]
    pub fn into_errors(self) -> Vec<FieldError> {
        self.errors
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.errors.as_slice() {
            [one] => write!(f, "{one}"),
            many => {
                write!(f, "{} configuration errors:", many.len())?;
                for e in many {
                    write!(f, "\n  - {e}")?;
                }
                Ok(())
            }
        }
    }
}
impl std::error::Error for Error {}
