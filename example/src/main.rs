use rconf_env::config;

#[config(derives = [serde::Serialize, serde::Deserialize])]
struct MyConfig;
#[config(path = "second_config.toml", derives = [serde::Serialize, serde::Deserialize])]
struct MySecondConfig;
#[config("config_with_secret.toml")]
struct MyConfigWithSecret;

fn main() {
    // Reads the process environment, e.g. `PORT=9000 IP=0.0.0.0 cargo run -p example`.
    let config = MyConfig::parse();
    println!("Config: {config:#?}");
    let mut map: Vec<_> = config.iter_map().into_iter().collect();
    map.sort();
    for (key, value) in &map {
        println!("{key} = {value}");
    }
    let secret_config = MyConfigWithSecret::parse();
    println!("Secret Config: {secret_config:#?}");
    println!(
        "pwd: {} >>> {}",
        secret_config.pwd,
        secret_config.pwd.expose_secret()
    );
    println!(
        "pwd_int: {} >>> {}",
        secret_config.pwd_int,
        secret_config.pwd_int.expose_secret()
    );
}

/// An external enum, referenced as `enum = "crate::MyEnum"` in `config.toml`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    rconf_env::EnumValue,
    serde::Serialize,
    serde::Deserialize,
)]
enum MyEnum {
    A,
    B,
    C,
}
