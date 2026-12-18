//! Every test loads through `try_parse_from` / `parse_from`, which never read the process
//! environment, so tests are deterministic and can run in parallel.
use std::{num::NonZero, path::PathBuf, time::Duration};

use rconf_env::{Config, ErrorKind, config};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, rconf_env::EnumValue)]
enum MyEnum {
    A,
    B,
    C,
}
// Variants are Rust keywords, so referencing them in a default requires raw identifiers.
#[expect(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, rconf_env::EnumValue)]
enum Keyword {
    r#type,
    r#match,
}
#[config(path = "second_config.toml", derives = [serde::Serialize, serde::Deserialize])]
struct MySecondConfig;

const NO_VARS: [(&str, &str); 0] = [];

#[test]
fn defaults_without_env() {
    #[config]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.ip, "localhost");
    assert_eq!(config.port, 8080);
    assert_eq!(config.enum1, Enum1::A);
    assert_eq!(config.enum2, MyEnum::C);
    assert_eq!(config.enum3, None);
    assert_eq!(config.names, ["name 1", "name 2"]);
    assert_eq!(config.s.port, 9080);
    assert_eq!(config.s.array, ['A', 'B', 'C']);
}

#[test]
fn env_overrides_defaults() {
    #[config]
    struct MyConfig;
    let config = MyConfig::try_parse_from([
        ("IP", "0.0.0.0"),
        ("PORT", "9000"),
        ("ENUM1", "B"),
        ("ENUM2", "A"),
        ("ENUM3", "F"),
        ("NAMES", "x, y ,z"),
        // Variables of a nested `#[config]` struct come from the same source.
        ("ABC", "X,Y"),
        ("AB", "7"),
    ])
    .unwrap();
    assert_eq!(config.ip, "0.0.0.0");
    assert_eq!(config.port, 9000);
    assert_eq!(config.enum1, Enum1::B);
    assert_eq!(config.enum2, MyEnum::A);
    assert_eq!(config.enum3, Some(Enum3::F));
    assert_eq!(config.names, ["x", "y", "z"]);
    assert_eq!(config.s.array, ['X', 'Y']);
    assert_eq!(config.s.array2, [7]);
}

#[test]
fn empty_env_counts_as_unset() {
    #[config]
    struct MyConfig;
    let config = MyConfig::try_parse_from([("PORT", ""), ("NAMES", "")]).unwrap();
    assert_eq!(config.port, 8080);
    assert_eq!(config.names, ["name 1", "name 2"]);
}

#[test]
fn all_errors_are_reported() {
    #[config]
    struct MyConfig;
    let err =
        MyConfig::try_parse_from([("PORT", "abc"), ("ENUM1", "Z"), ("AB", "1,x")]).unwrap_err();
    let fields: Vec<_> = err.errors().iter().map(|e| e.field()).collect();
    assert_eq!(
        fields,
        ["myconfig.port", "myconfig.enum1", "mysecondconfig.array2"]
    );
    assert_eq!(err.errors()[0].env(), Some("PORT"));
    assert_eq!(
        err.to_string(),
        "3 configuration errors:\n  \
         - invalid value `abc` for `myconfig.port` (env `PORT`): invalid digit found in string\n  \
         - invalid value `Z` for `myconfig.enum1` (env `ENUM1`): expected one of A, B, C\n  \
         - invalid value `1,x` for `mysecondconfig.array2` (env `AB`): invalid digit found in string"
    );
}

#[test]
fn missing_required_value() {
    #[config("config_not_provided.toml")]
    struct MyConfig;
    let err = MyConfig::try_parse_from(NO_VARS).unwrap_err();
    assert_eq!(err.errors().len(), 1);
    assert_eq!(err.errors()[0].kind(), &ErrorKind::Missing);
    assert_eq!(
        err.to_string(),
        "missing value for `myconfig.url`: set the environment variable `URL`"
    );
    let config = MyConfig::try_parse_from([("URL", "http://x")]).unwrap();
    assert_eq!(config.url, "http://x");
    assert_eq!(config.port, 8080);
}

#[test]
fn option() {
    #[config("option.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.op_with_default, Some(2));
    assert_eq!(config.op_without_default, None);
    assert_eq!(config.port, 9080);
    let map = config.iter_map();
    assert_eq!(map["op_with_default"], "2");
    assert_eq!(map["op_without_default"], "");
}

#[test]
fn multi_types() {
    #[config("multi_types.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.small_int, 80);
    assert_eq!(config.int, 8000);
    assert!((config.float - 90.80).abs() < f64::EPSILON);
    assert!(config.boolean);
    assert_eq!(config.string, "string_value");
    assert_eq!(config.path, PathBuf::from("."));
}

#[test]
fn bool_values() {
    #[config("multi_types.toml")]
    struct MyConfig;
    for (raw, expected) in [
        ("false", false),
        ("0", false),
        ("OFF", false),
        ("yes", true),
    ] {
        let config = MyConfig::try_parse_from([("BOOLEAN", raw)]).unwrap();
        assert_eq!(config.boolean, expected, "{raw}");
    }
    let err = MyConfig::try_parse_from([("BOOLEAN", "maybe")]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid value `maybe` for `myconfig.boolean` (env `BOOLEAN`): \
         expected one of true, false, 1, 0, yes, no, on, off"
    );
}

#[test]
fn sections() {
    #[config("config_with_inner.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from([("REDIS_POOL_SIZE", "32")]).unwrap();
    assert_eq!(config.redis.url, "redis://localhost:6379");
    assert_eq!(config.redis.pool_size, 32);
    let map = config.iter_map();
    assert_eq!(map["redis.pool_size"], "32");
    assert_eq!(map["redis.url"], "redis://localhost:6379");

    let err = MyConfig::try_parse_from([("REDIS_POOL_SIZE", "many")]).unwrap_err();
    assert_eq!(err.errors()[0].field(), "myconfig.redis.pool_size");
    // Sections implement `rconf_env::Config` too.
    let redis = RedisConfig::from_source(&rconf_env::Source::from_iter([("REDIS_URL", "r")]));
    assert_eq!(redis.unwrap().url, "r");
}

#[test]
fn sized_types() {
    #[config("sized_types.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.small_i32, -12_i32);
    assert_eq!(config.small_u32, 12_u32);
    assert_eq!(config.big_i64, -8000_i64);
    assert_eq!(config.big_u64, 8000_u64);
    assert_eq!(config.tiny_i8, -8_i8);
    assert_eq!(config.tiny_u8, 8_u8);
    assert_eq!(config.mid_i16, -16_i16);
    assert_eq!(config.mid_u16, 16_u16);
    assert!((config.small_f32 - 1.5_f32).abs() < f32::EPSILON);
    assert_eq!(config.isized, -4_isize);
    assert_eq!(config.usized, 4_usize);
    assert_eq!(config.vec_i32, [1, -2, 3]);
    assert_eq!(config.vec_u64, [1, 2, 3]);
    assert_eq!(config.vec_f32, [1.5, 2.5]);
}

#[test]
fn enum_case_sensitivity() {
    #[config(path = "enum_case.toml", export = true)]
    struct MyConfig;
    let config = MyConfig::try_parse_from([("INSENSITIVE", "DARK"), ("EXTERNAL", "b")]).unwrap();
    assert_eq!(config.sensitive, Sensitive::Light);
    assert_eq!(config.insensitive, Insensitive::Dark);
    assert_eq!(config.external, MyEnum::B);

    let err = MyConfig::try_parse_from([("SENSITIVE", "dark")]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid value `dark` for `myconfig.sensitive` (env `SENSITIVE`): expected one of Light, Dark"
    );
}

#[test]
fn vec_enum() {
    #[config(path = "vec_enum.toml", export = true)]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.colors, [Color::Red, Color::Green]);
    assert_eq!(config.insensitive, [Shade::Light]);
    assert_eq!(config.external, [MyEnum::A, MyEnum::C]);
    assert_eq!(config.maybe, None);
    let map = config.iter_map();
    assert_eq!(map["colors"], "Red,Green");
    assert_eq!(map["external"], "A,C");
    assert_eq!(map["maybe"], "");

    let config = MyConfig::try_parse_from([
        ("COLORS", "Blue,Red"),
        ("SHADES", "dark, LIGHT"),
        ("MAYBE", "High"),
    ])
    .unwrap();
    assert_eq!(config.colors, [Color::Blue, Color::Red]);
    assert_eq!(config.insensitive, [Shade::Dark, Shade::Light]);
    assert_eq!(config.maybe, Some(vec![Level::High]));
}

#[test]
fn external_enum_raw_ident() {
    #[config(path = "raw_enum.toml", export = true)]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.single, Keyword::r#type);
    assert_eq!(config.many, [Keyword::r#match, Keyword::r#type]);
    // The env name of a raw identifier drops the `r#`.
    let config = MyConfig::try_parse_from([("SINGLE", "match")]).unwrap();
    assert_eq!(config.single, Keyword::r#match);
    assert_eq!(config.iter_map()["many"], "match,type");
}

#[test]
fn section_fields_named_like_settings() {
    #[config(path = "section_keys.toml", export = true)]
    struct MyConfig;
    let config = MyConfig::try_parse_from([("DB_CASE_SENSITIVE", "false")]).unwrap();
    assert_eq!(config.database.variants, "primary");
    assert!(!config.database.case_sensitive);
}

#[test]
fn snake_case_section_type_name() {
    #[config(path = "snake_section.toml", export = true)]
    struct MyConfig;
    let config: MyConfig = MyConfig::try_parse_from(NO_VARS).unwrap();
    let tracker: &LagTrackerConfig = &config.lag_tracker;
    assert_eq!(tracker.interval, 30);
}

#[test]
fn snake_case_enum_variants() {
    #[config(path = "snake_enum.toml", derives = [serde::Serialize, serde::Deserialize])]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.mode, AuthMode::WorkloadIdentity);
    assert_eq!(config.format, LogFormat::Json);
    assert_eq!(config.units, [Unit::Hours, Unit::Weeks]);
    assert_eq!(config.mode.to_string(), "workload_identity");

    let config = MyConfig::try_parse_from([
        ("AUTH_MODE", "connection_string"),
        ("LOG_FORMAT", "TEXT"),
        ("UNITS", "days"),
    ])
    .unwrap();
    assert_eq!(config.mode, AuthMode::ConnectionString);
    assert_eq!(config.format, LogFormat::Text);
    assert_eq!(config.units, [Unit::Days]);
    let map = config.iter_map();
    assert_eq!(map["mode"], "connection_string");
    assert_eq!(map["format"], "text");
}

#[test]
fn url_types() {
    #[config("url_types.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.endpoint.as_str(), "http://localhost:4317/");
    assert_eq!(config.jwks_url, None);
    assert_eq!(config.mirrors.len(), 2);
    assert!(config.no_mirrors.is_empty());
    assert_eq!(config.schema_registry.url.port(), Some(8081));
    assert_eq!(config.iter_map()["endpoint"], "http://localhost:4317/");

    let config = MyConfig::try_parse_from([("JWKS_URL", "https://auth/keys")]).unwrap();
    assert_eq!(config.jwks_url.unwrap().host_str(), Some("auth"));

    let err = MyConfig::try_parse_from([("OTLP_ENDPOINT", "not a url")]).unwrap_err();
    assert_eq!(err.errors()[0].field(), "myconfig.endpoint");
}

#[test]
fn vec_defaults() {
    #[config("vec_defaults.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert!(config.no_strings.is_empty());
    assert!(config.no_ints.is_empty());
    assert!(config.no_paths.is_empty());
    assert_eq!(config.maybe_names, None);
    assert_eq!(config.paths, [PathBuf::from("/tmp"), PathBuf::from("a/b")]);
    assert_eq!(config.iter_map()["paths"], "/tmp,a/b");

    let config = MyConfig::try_parse_from([("PATHS", "/a")]).unwrap();
    assert_eq!(config.paths, [PathBuf::from("/a")]);
}

#[test]
fn duration_types() {
    #[config("duration_types.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(5));
    assert_eq!(config.poll, Duration::from_secs(90));
    assert_eq!(config.ttl, rconf_env::chrono::TimeDelta::hours(1));
    assert_eq!(
        config.skew,
        rconf_env::chrono::TimeDelta::milliseconds(-250)
    );
    assert_eq!(config.grace, rconf_env::jiff::SignedDuration::from_mins(90));
    assert_eq!(config.idle, None);
    assert_eq!(
        config.backoff,
        [
            Duration::from_millis(100),
            Duration::from_secs(1),
            Duration::from_secs(10)
        ]
    );
    assert!(config.windows.is_empty());
    assert_eq!(config.retry_delays, None);
    assert_eq!(
        config.http.read_timeout,
        rconf_env::chrono::TimeDelta::seconds(30)
    );
    let map = config.iter_map();
    assert_eq!(map["poll"], "1m30s");
    assert_eq!(map["skew"], "-250ms");
    assert_eq!(map["backoff"], "100ms,1s,10s");

    let config =
        MyConfig::try_parse_from([("TIMEOUT", "1h 30m"), ("IDLE", "2m"), ("BACKOFF", "1s")])
            .unwrap();
    assert_eq!(config.timeout, Duration::from_secs(5400));
    assert_eq!(config.idle, Some(Duration::from_secs(120)));
    assert_eq!(config.backoff, [Duration::from_secs(1)]);

    let err = MyConfig::try_parse_from([("TIMEOUT", "-1s")]).unwrap_err();
    assert!(err.to_string().contains("negative durations"), "{err}");
}

#[test]
fn nonzero_types() {
    #[config("nonzero_types.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.workers.get(), 4_usize);
    assert_eq!(config.offset.get(), -1_i32);
    assert_eq!(config.retries, None);
    assert_eq!(config.shards, [1, 2, 4].map(|n| NonZero::new(n).unwrap()));
    assert_eq!(config.ids[0].get(), u64::MAX);
    assert_eq!(config.redis.pool_size.get(), 8_u32);
    assert_eq!(config.lag_tracker.size.get(), 1024);
    assert_eq!(config.graphql.page_size.get(), 100);

    let err = MyConfig::try_parse_from([("WORKERS", "0")]).unwrap_err();
    assert_eq!(err.errors()[0].field(), "myconfig.workers");
}

#[test]
fn secrets_are_masked() {
    #[config("config_with_secret.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from(NO_VARS).unwrap();
    assert_eq!(config.pwd.expose_secret(), "changeme");
    assert_eq!(*config.pwd_int.expose_secret(), 123);
    assert_eq!(config.pwd.to_string(), "*");
    let debug = format!("{config:?}");
    assert!(!debug.contains("changeme"), "{debug}");
    assert_eq!(config.iter_map()["pwd"], "changeme");
}

#[test]
fn secret_values_are_not_echoed_in_errors() {
    #[config("secret_env.toml")]
    struct MyConfig;
    let config = MyConfig::try_parse_from([("TOKEN", "s3cr3t")]).unwrap();
    assert_eq!(config.token.expose_secret(), "s3cr3t");
    assert_eq!(*config.pin.expose_secret(), 0);
    let err = MyConfig::try_parse_from([("TOKEN", "t"), ("PIN", "s3cr3t")]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "invalid value for `myconfig.pin` (env `PIN`): invalid digit found in string"
    );
}

#[test]
fn serde_derives() {
    fn assert_serde<T: serde::Serialize + for<'de> serde::Deserialize<'de>>() {}
    assert_serde::<MySecondConfig>();
}

/// The help text without its first line (`Usage: <test binary name>`).
fn help_body(help: &str) -> &str {
    help.split_once('\n').unwrap().1
}

#[test]
fn help_lists_env_vars() {
    #[config]
    struct MyConfig;
    assert_eq!(
        help_body(&MyConfig::help()),
        "\nConfigured through environment variables.\n\n\
         Environment variables:\n  \
         IP     <string>      connection URL [default: localhost]\n  \
         PORT   <usize>       Server port number [default: 8080]\n  \
         ENUM1  <A|B|C>       An example enum [default: A]\n  \
         ENUM2  <A|B|C>       An example enum [default: C]\n  \
         ENUM3  <D|E|F>       An example enum\n  \
         ABC    <char,...>    [default: A,B,C]\n  \
         AB     <i64,...>     [default: 1,2,3]\n  \
         NAMES  <string,...>  [default: name 1,name 2]\n"
    );
}

#[test]
fn help_marks_required_sections_and_secrets() {
    #[config("config_not_provided.toml")]
    struct Required;
    assert!(Required::help().contains("  URL   <string>  [required]\n"));

    #[config("config_with_inner.toml")]
    struct Inner;
    let help = Inner::help();
    assert!(help.contains("REDIS_POOL_SIZE  <i64>     Connection pool size [default: 10]\n"));

    #[config("secret_env.toml")]
    struct Secrets;
    assert_eq!(
        help_body(&Secrets::help()),
        "\nConfigured through environment variables.\n\n\
         Environment variables:\n  \
         TOKEN  <string>  API token [required]\n  \
         PIN    <u32>     [default: hidden]\n"
    );
}

#[test]
fn help_types_and_enum_lists() {
    #[config("duration_types.toml")]
    struct Durations;
    let help = Durations::help();
    assert!(
        help.contains("TIMEOUT  <duration>      Request timeout [default: 5s]\n"),
        "{help}"
    );
    assert!(
        help.contains("BACKOFF  <duration,...>  [default: 100ms,1s,10s]\n"),
        "{help}"
    );

    #[config(path = "raw_enum.toml", help = false)]
    struct Raw;
    let help = Raw::help();
    assert!(
        help.contains("SINGLE  <type|match>      [default: type]\n"),
        "{help}"
    );
    assert!(
        help.contains("MANY    <type|match,...>  [default: match,type]\n"),
        "{help}"
    );

    #[config("multi_types.toml")]
    struct NoneSet;
    let env_vars = <NoneSet as Config>::env_vars();
    assert_eq!(env_vars.len(), 1);
    assert_eq!(env_vars[0].env, "BOOLEAN");
    assert_eq!(env_vars[0].field, "noneset.boolean");
}
