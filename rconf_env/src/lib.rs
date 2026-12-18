// Licensed under the MIT license
// (see LICENSE or <http://opensource.org/licenses/MIT>) All files in the project carrying such
//! > rconf_env generates typed configuration structs from a TOML file and loads them from environment
//! > variables, falling back to defaults. It is the env/default/type subset of
//! > [rclap](https://crates.io/crates/rclap), without clap: no command-line arguments, no
//! > subcommands, no `--help`.
//!
//! # Quick Start
//!
//! ## 1- Create a TOML File
//!
//! ```toml
//! port = { type = "int", default = "8080", env = "PORT" }
//! ip = { default = "localhost", env = "IP" }
//! ```
//!
//! ## 2- Apply the Macro
//!
//! ```text
//! #[rconf_env::config]
//! struct MyConfig;
//! ```
//!
//! ## 3- Load and Use
//!
//! ```text
//! fn main() {
//!     let config = MyConfig::parse(); // exits with status 2 and a message on error
//!     println!("{}", config.port);
//! }
//! ```
//!
//! For each field the value is taken from its `env` variable when that is set and non-empty,
//! else from `default`. A field with neither is `None` if `optional = true`, an empty `Vec` for
//! arrays, and an error otherwise. [`Error`] lists every bad field at once.
//!
//! # Generated API
//!
//! | Method | Reads | On error |
//! |--------|-------|----------|
//! | `parse()` | process env | prints the error, exits with status 2 |
//! | `try_parse()` | process env | `Err(rconf_env::Error)` |
//! | `parse_from(vars)` | the given `(name, value)` pairs only | prints, exits |
//! | `try_parse_from(vars)` | the given pairs only | `Err(rconf_env::Error)` |
//! | `iter_map()` | — | — |
//!
//! `parse_from` / `try_parse_from` never look at the process environment, so tests need no
//! `std::env::set_var`.
//!
//! # Feature Flags
//!
//! - `secrecy`: `secret = true` fields use [`secrecy`](https://docs.rs/secrecy)-backed wrappers.
//! - `url`: `type = "url"` fields (parsed into [`Url`], a re-export of `url::Url`).
//! - `chrono` / `jiff`: `type = "duration"` with `backend = "chrono"` / `"jiff"`. See
//!   [`duration`].
//! - `serde`: serde support for the secret wrappers and re-exported types.

pub use rconf_env_derive::{EnumValue, config};
#[doc(hidden)]
pub mod __private;
pub mod duration;
mod error;
pub mod help;
mod source;
mod traits;
pub use error::{Error, ErrorKind, FieldError};
pub use help::EnvVar;
pub use source::Source;
pub use traits::{Config, EnumValue};

/// Re-exported for `type = "duration", backend = "chrono"` fields (`rconf_env::chrono::TimeDelta`).
#[cfg(feature = "chrono")]
pub use chrono;
/// Re-exported for `type = "duration", backend = "jiff"` fields (`rconf_env::jiff::SignedDuration`).
#[cfg(feature = "jiff")]
pub use jiff;
/// Type generated for `type = "url"` fields (requires the `url` feature).
#[cfg(feature = "url")]
pub use url::Url;
#[cfg(feature = "secrecy")]
pub mod secrecy;
#[cfg(feature = "secrecy")]
pub use secrecy::*;

#[cfg(not(feature = "secrecy"))]
pub mod secret;
#[cfg(not(feature = "secrecy"))]
pub use secret::StringSecret;
#[cfg(not(feature = "secrecy"))]
pub use secret::*;
