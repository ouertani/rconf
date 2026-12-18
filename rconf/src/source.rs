//! Where values come from: the process environment, or an explicit set of variables.

use std::collections::HashMap;

/// A set of environment variables to load a configuration from.
///
/// [`Source::env`] reads the process environment; [`Source::from_iter`] uses the given pairs
/// only, which keeps tests independent of the real environment. A variable set to the empty
/// string counts as unset.
#[derive(Debug, Clone)]
pub struct Source {
    vars: Option<HashMap<String, String>>,
}
impl Source {
    /// The process environment.
    #[must_use]
    pub const fn env() -> Self {
        Self { vars: None }
    }

    /// Exactly these variables, nothing from the process environment.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn from_iter<I, K, V>(vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            vars: Some(
                vars.into_iter()
                    .map(|(k, v)| (k.into(), v.into()))
                    .collect(),
            ),
        }
    }

    /// The value of `name`: `Ok(None)` when unset or empty, `Err(())` when not valid Unicode.
    pub(crate) fn get(&self, name: &str) -> Result<Option<String>, ()> {
        let value = match &self.vars {
            Some(vars) => vars.get(name).cloned(),
            None => match std::env::var(name) {
                Ok(v) => Some(v),
                Err(std::env::VarError::NotPresent) => None,
                Err(std::env::VarError::NotUnicode(_)) => return Err(()),
            },
        };
        Ok(value.filter(|v| !v.is_empty()))
    }
}
impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for Source {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self::from_iter(iter)
    }
}
