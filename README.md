# rconf_env

![Rust](https://img.shields.io/badge/rust-stable-brightgreen.svg)
[![Version](https://img.shields.io/crates/v/rconf_env.svg)](https://crates.io/crates/rconf_env)
[![Docs.rs](https://docs.rs/rconf_env/badge.svg)](https://docs.rs/rconf_env)

> rconf_env generates typed configuration structs from a TOML file and loads them from **environment variables** with **defaults**. It is the env/default/type subset of [rclap](https://github.com/ouertani/rclap), without clap: no command-line arguments, no subcommands, no clap dependency. `--help` lists the environment variables.

---

## How it works

1- **Create a TOML file** (`config.toml` next to your `Cargo.toml`) listing each setting's type, default and environment variable:

```toml
ip = { default = "localhost", env = "IP" }
port = { type = "u16", default = "8080", env = "PORT" }
style = { enum = "Style", variants = ["Light", "Dark", "System"], default = "Light", env = "STYLE" }
colors = { type = "[char]", default = ['R', 'G', 'B'], env = "COLORS" }
debug = { type = "bool", optional = true, env = "DEBUG" }

[database]
url = { default = "localhost:5432", env = "DB_URL" }
pool_size = { type = "nonzero_u32", default = "10", env = "DB_POOL_SIZE" }
```

2- **Apply the macro** to an empty struct:

```rust,ignore
#[rconf_env::config]
struct MyConfig;
```

3- **Load it**:

```rust,ignore
fn main() {
    let config = MyConfig::parse(); // on error: prints every problem, exits with status 2
    println!("{}:{}", config.ip, config.port);
}
```

For every field the value comes from its `env` variable when that is set and not empty, otherwise from `default`. With neither, the field is `None` if `optional = true`, an empty `Vec` for arrays, and an error otherwise.

---

## Generated API

| Method | Reads | On error |
|--------|-------|----------|
| `MyConfig::parse()` | process environment (`--help` / `-h` prints the help, exits 0) | prints the errors, exits with status 2 |
| `MyConfig::try_parse()` | process environment | `Err(rconf_env::Error)` |
| `MyConfig::parse_from(vars)` | only the given `(name, value)` pairs | prints, exits |
| `MyConfig::try_parse_from(vars)` | only the given pairs | `Err(rconf_env::Error)` |
| `MyConfig::help()` | — | the `--help` text as a `String` |
| `config.iter_map()` | — | `HashMap<String, String>` of every value, dotted keys for sections |

Every generated struct (including `[section]` structs) implements `rconf_env::Config` (`from_source`, `iter_map`, `env_vars`).

`parse_from` / `try_parse_from` never read the process environment, so tests need no `std::env::set_var` (which is `unsafe` in edition 2024) and no `#[serial]`:

```rust,ignore
let config = MyConfig::try_parse_from([("PORT", "9000")])?;
assert_eq!(config.port, 9000);
```

### `--help`

`parse()` checks the program arguments for `--help` or `-h`. If either is there, it prints every environment variable the config reads and exits with status 0:

```text
$ my-app --help
Usage: my-app

Configured through environment variables.

Environment variables:
  IP       <string>      connection URL [default: localhost]
  PORT     <usize>       Server port number [default: 8080]
  STYLE    <Light|Dark>  [default: Light]
  NAMES    <string,...>  [default: name 1,name 2]
  DB_URL   <string>      [required]
  API_KEY  <string>      [default: hidden]
```

Variables of `[section]`s and nested configs are included. Fields without `env` are left out, since they cannot be changed. Defaults of `secret = true` fields are shown as `hidden`. On a load error, `parse()` adds `For more information, try '--help'.`

If your app parses its own arguments, use `#[config(help = false)]` so `parse()` ignores them. `MyConfig::help()` still returns the text, and `<MyConfig as rconf_env::Config>::env_vars()` gives the same data as a list.

### Errors

Loading does not stop at the first bad variable. `rconf_env::Error` lists every field that is missing or does not parse:

```text
error: 2 configuration errors:
  - invalid value `abc` for `myconfig.port` (env `PORT`): invalid digit found in string
  - missing value for `myconfig.url`: set the environment variable `URL`
```

Values of `secret = true` fields are never echoed in errors.

---

## Configuration Settings

| Setting   | Description    |
|-----------|----------------|
| **type**  | `int` (=`i64`), `float` (=`f64`), `bool`, `string`, `path`, `url` (=`rconf_env::Url`), `duration`, `char`, `i8`…`i64`, `u8`…`u64`, `isize`, `usize`, `f32`, `f64`, `nonzero_<int>`, `[T]` for arrays. Without `type`: `String`, or a struct for a `[section]` |
| **env**   | Environment variable to read the value from |
| **default** | Value used when the env var is unset or empty. A string (`default = "8080"`); arrays take a TOML array |
| **doc**   | Doc comment on the generated field |
| **optional** | The field is `Option<T>` |
| **enum**  | Inline enum name (with `variants`) or external enum path (`crate::LogLevel`); `[Name]` for a `Vec` of enums |
| **variants** | Accepted values of an inline enum; Rust variants are their UpperCamelCase form |
| **case_sensitive** | Enum fields: `false` accepts any casing (default `true`) |
| **backend** | Duration fields: `std` (default), `chrono` or `jiff` |
| **secret** | Wrap the value in `rconf_env::Secret<T>` / `rconf_env::StringSecret` (masked in `Debug`/`Display`) |

The file is checked at compile time: an unknown key (with a did-you-mean hint), a value of the wrong TOML type, a `default` that the runtime parser would reject (`"300"` for a `u8`, `"5"` for a duration, `"0"` for a `nonzero_*`), or a required field with neither `env` nor `default` fails the build with a message naming the field. Editing the TOML file rebuilds the crate.

### Value syntax

- **bool**: `true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off`, any case.
- **arrays**: comma-separated, each element trimmed: `COLORS=R,G,B`, `NAMES=a, b`.
- **duration**: `5s`, `250ms`, `1h30m`, `1h 30m` (units `ns`, `us`/`µs`, `ms`, `s`, `m`, `h`, `d`). `std` durations cannot be negative; `chrono`/`jiff` accept `-250ms`. `iter_map()` writes them back in the same syntax. Needs the `chrono`/`jiff` feature for those backends.
- **url**: parsed into `rconf_env::Url` (feature `url`); `iter_map()` shows the normalized form.
- **nonzero_<int>**: `std::num::NonZero*`; `0` is an error.

### Enums

```toml
mode = { enum = "AuthMode", variants = ["connection_string", "workload_identity"], default = "workload_identity", env = "AUTH_MODE" }
level = { enum = "crate::LogLevel", default = "Info", env = "LOG_LEVEL", case_sensitive = false }
levels = { enum = "[crate::LogLevel]", default = ["Info", "Warn"], env = "LEVELS" }
```

Inline enums are generated (`AuthMode::WorkloadIdentity`) and accept the variant strings verbatim. External enums implement `rconf_env::EnumValue`, most easily by deriving it (this replaces `clap::ValueEnum`):

```rust,ignore
#[derive(Debug, Clone, PartialEq, rconf_env::EnumValue)]
enum LogLevel {
    Info,
    Warn,
    #[rconf_env(name = "error")]
    Error,
}
```

A variant is written as its identifier (`r#type` as `type`) unless `#[rconf_env(name = "...")]` says otherwise. For an external enum, `default` names the Rust variant (`default = "r#type"`).

### Sections and nested configs

A `[section]` generates a struct named `<Section>Config` (`[lag_tracker]` → `LagTrackerConfig`). Env var names are not prefixed: each field names its own `env`. To embed another `#[config]` struct, use its path as the type:

```toml
second = { type = "crate::MySecondConfig" }
```

### Macro attributes

`#[config]` (reads `config.toml`), `#[config("file.toml")]`, or `#[config(path = "file.toml", export = true, help = true, derives = [serde::Serialize, serde::Deserialize])]`. Generated structs always derive `Debug, Clone, PartialEq`; inline enums `Debug, Clone, PartialEq, Eq, PartialOrd, Ord`. `derives` adds traits to all of them.

---

## Features

```toml
[dependencies]
rconf_env = { version = "0.2", features = ["url", "chrono", "jiff", "serde", "secrecy"] }
```

| Feature | Enables |
|---------|---------|
| `url` | `type = "url"` |
| `chrono` / `jiff` | `backend = "chrono"` / `"jiff"` durations |
| `serde` | serde impls for the secret wrappers and re-exported types |
| `secrecy` | `secret = true` backed by the `secrecy` crate |

---

## Differences from rclap

| rclap | rconf_env |
|-------|-------|
| `long`, `short` keys, `--flag` arguments | not supported (an unknown key at compile time) |
| `--help` lists flags and env vars | `--help` lists env vars only (`help = false` to turn it off) |
| depends on `clap`; external enums derive `clap::ValueEnum` | no clap; external enums derive `rconf_env::EnumValue` |
| `parse_from(args)` takes CLI arguments | `parse_from(vars)` takes `(name, value)` env pairs |
| clap stops at the first error | every bad field reported at once |
| a field with no `env`/`default` is a required `--flag` | it is a compile error (it could never be set) |

The [example folder](./example) contains working samples and the integration tests.
