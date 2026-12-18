# AGENTS.md

Cargo workspace (`resolver = "3"`, edition 2024, toolchain pinned in `rust-toolchain.toml`). Members: `rconf_env`, `rconf_env_core`, `rconf_env_derive`, `example`. rconf_env is the env/default/type subset of rclap (`../rclap`) without clap: no CLI args, no subcommands.

## Architecture

- `rconf_env_core/` — pure TOML→`ConfigSpec` parsing (`ast.rs`, `lib.rs`, `utils.rs`), the duration syntax (`duration.rs`) and value parsers shared by compile-time checks and the runtime (`values.rs`: `parse_bool`, `split_list`). No macros. Unit tests inline.
- `rconf_env_derive/` — proc macros `#[config(...)]` and `#[derive(EnumValue)]`: `lib.rs` (entry points, module wrapper, `parse`/`try_parse`/`parse_from`/`try_parse_from`/`help`, `include_str!` so TOML edits rebuild), `config_attr.rs`, `fields.rs` (struct + `rconf_env::Config` impl: one `let __rconf_<field>` load per field, then the struct literal), `defaults.rs` (compile-time default validation), `enums.rs` (inline enums, `EnumValue` impl/derive), `iter_map.rs`, `duration.rs`, `nonzero.rs`, `url.rs`.
- `rconf_env/` — runtime facade: re-exports the macros; `Source` (process env or explicit pairs; empty = unset), `Error`/`FieldError`/`ErrorKind` (all field errors collected), traits `Config` (`from_source`, `iter_map`, `env_vars`) and `EnumValue`, `help.rs` (`EnvVar`, `--help` rendering; `parse()` handles `--help`/`-h` unless `#[config(help = false)]`), `duration` parsers, `Secret`/`StringSecret` (`secrecy` feature swaps in `secrecy`-backed types). `__private.rs` holds the helpers generated code calls (`scalar`, `list`, `nested`, `default`, `parse_*`) — not public API.
- `example/` (`publish = false`) — demo binary (`src/main.rs`) and integration tests (`tests/basic.rs`) over the `*.toml` fixtures in the crate root.

## Conventions

- TOML field keys (`FIELD_KEYS` in `rconf_env_core/src/utils.rs`): `type`, `default`, `doc`, `env`, `optional`, `secret`, `enum`, `variants`, `case_sensitive`, `backend`. `long`/`short` are deliberately unknown keys.
- Load rule: non-empty env var → else `default` → else `None` (optional) / empty `Vec` (arrays) / `ErrorKind::Missing`. A required scalar/enum with neither `env` nor `default` panics at compile time.
- Every `default` is validated at compile time with the same parser the runtime uses for env values, then parsed at runtime via `rconf_env::__private::default` (cannot fail). Enum defaults are emitted as `Enum::Variant` expressions instead.
- Secret values are never put in error messages (`ErrorKind::Invalid { value: None, .. }`).
- Tests use `try_parse_from([...])`, never `std::env::set_var` (unsafe in edition 2024, racy across parallel tests).

## Verify (mirrors CI)

`cargo make` (`Makefile.toml`): `ci` (lint + build + tests), `lint` (fmt, `cargo sort`, taplo, typos, clippy), `fix`, `clippy-features`. Aliases `cargo lf` / `lc` / `lt`.

```sh
cargo test --workspace
cargo test --workspace --features secrecy
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features secrecy -- -D warnings
cargo fmt --check
```

## Gotchas

- Generated fields follow TOML file order (`toml` `preserve_order`; top level read as `toml::Table`). Don't reintroduce a `HashMap` there.
- Codegen failures surface as compile-time panics (`Unknown key …`, `Invalid default …`, `Field … can never be set`).
- Clippy runs with `-D warnings` — fix, don't suppress.
