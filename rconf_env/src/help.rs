//! `--help` output: the environment variables a configuration reads.

use std::fmt::Write as _;

use crate::Config;

/// One environment variable read by a configuration, as listed by `--help`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EnvVar {
    /// Field id, e.g. `myconfig.redis.url`.
    pub field: &'static str,
    /// Variable name, e.g. `REDIS_URL`.
    pub env: &'static str,
    /// Accepted values, e.g. `u16`, `duration`, `Light|Dark`, `string,...` for lists.
    pub value: String,
    /// The `doc` of the field.
    pub doc: Option<&'static str>,
    /// The default, as written in the TOML file (`hidden` for secrets); `None` without one.
    pub default: Option<&'static str>,
    /// Loading fails when this variable is unset.
    pub required: bool,
    /// `secret = true`: the default is not shown.
    pub secret: bool,
}
impl EnvVar {
    #[doc(hidden)]
    #[must_use]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    pub fn new(
        field: &'static str,
        env: &'static str,
        value: String,
        doc: Option<&'static str>,
        default: Option<&'static str>,
        required: bool,
        secret: bool,
    ) -> Self {
        Self {
            field,
            env,
            value,
            doc,
            default: default.map(|d| if secret { "hidden" } else { d }),
            required,
            secret,
        }
    }
}

/// Renders the help text of `T`: a usage line and one row per environment variable.
#[must_use]
pub fn render<T: Config>() -> String {
    let program = std::env::args_os()
        .next()
        .and_then(|p| {
            std::path::Path::new(&p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "program".to_string());
    render_vars(&program, &T::env_vars())
}

fn render_vars(program: &str, vars: &[EnvVar]) -> String {
    let mut out = format!("Usage: {program}\n\nConfigured through environment variables.\n");
    if vars.is_empty() {
        out.push_str("\nNo environment variables.\n");
        return out;
    }
    out.push_str("\nEnvironment variables:\n");
    let names: Vec<String> = vars.iter().map(|v| v.env.to_string()).collect();
    let values: Vec<String> = vars.iter().map(|v| format!("<{}>", v.value)).collect();
    let name_width = names.iter().map(String::len).max().unwrap_or(0);
    let value_width = values.iter().map(|v| v.chars().count()).max().unwrap_or(0);
    for ((var, name), value) in vars.iter().zip(&names).zip(&values) {
        let mut details = var.doc.unwrap_or_default().to_string();
        if let Some(default) = var.default {
            let _ = write!(details, " [default: {default}]");
        }
        if var.required {
            details.push_str(" [required]");
        }
        let line = format!(
            "  {name:name_width$}  {value:value_width$}  {}",
            details.trim_start()
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_aligned_rows() {
        let vars = [
            EnvVar::new(
                "c.port",
                "PORT",
                "u16".into(),
                Some("Port"),
                Some("8080"),
                false,
                false,
            ),
            EnvVar::new(
                "c.url",
                "DATABASE_URL",
                "string".into(),
                None,
                None,
                true,
                false,
            ),
            EnvVar::new(
                "c.pwd",
                "PWD",
                "string".into(),
                None,
                Some("x"),
                false,
                true,
            ),
            EnvVar::new("c.key", "KEY", "string".into(), None, None, false, true),
        ];
        assert_eq!(
            render_vars("app", &vars),
            "Usage: app\n\nConfigured through environment variables.\n\n\
             Environment variables:\n  \
             PORT          <u16>     Port [default: 8080]\n  \
             DATABASE_URL  <string>  [required]\n  \
             PWD           <string>  [default: hidden]\n  \
             KEY           <string>\n"
        );
    }
}
