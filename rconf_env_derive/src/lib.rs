//! Proc macros of [rconf_env](https://docs.rs/rconf): `#[config]` and `#[derive(EnumValue)]`.
mod config_attr;
mod defaults;
mod duration;
mod enums;
mod fields;
mod iter_map;
mod nonzero;
mod url;

use proc_macro2::TokenStream;
use quote::quote;
use rconf_env_core::{ConfigSpec, GenericSpec, Spec};
use syn::parse_macro_input;

use crate::{config_attr::ConfigAttr, enums::generate_enum, fields::generate_single_struct};

/// Replaces an empty struct with one generated from a TOML file (default `config.toml`, relative
/// to the crate's `Cargo.toml`), loaded from environment variables and defaults.
///
/// Forms: `#[config]`, `#[config("file.toml")]`,
/// `#[config(path = "file.toml", export = true, help = true, derives = [serde::Serialize])]`.
/// `help = false` stops `parse()` from handling `--help` / `-h`.
#[proc_macro_attribute]
pub fn config(
    args: proc_macro::TokenStream,
    input: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    let config_attr = parse_macro_input!(args as ConfigAttr);
    let input_parsed = parse_macro_input!(input as syn::ItemStruct);
    let struct_name = &input_parsed.ident;
    let struct_def: String = struct_name.to_string().to_lowercase();
    let config_spec: ConfigSpec = ConfigSpec::from_file(&config_attr.full_path(), &struct_def)
        .unwrap_or_else(|e| panic!("Failed to parse Toml config: {e}"));

    let mut tokens = generate(&config_spec, struct_name, &config_attr);
    // Makes rustc track the TOML file, so editing it rebuilds the crate.
    let path = config_attr.full_path().display().to_string();
    tokens.extend(quote! { const _: &str = include_str!(#path); });
    tokens.into()
}

/// Implements `rconf_env::EnumValue` for a fieldless enum, so it can be used as an external enum
/// (`enum = "crate::LogLevel"`). Each variant is written as its name (`r#type` as `type`), or as
/// `#[rconf_env(name = "...")]`.
#[proc_macro_derive(EnumValue, attributes(rconf_env))]
pub fn derive_enum_value(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = parse_macro_input!(input as syn::DeriveInput);
    enums::derive_enum_value(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn generate(
    config_spec: &ConfigSpec,
    struct_name: &syn::Ident,
    config_attr: &ConfigAttr,
) -> TokenStream {
    let mut items = vec![generate_single_struct(
        struct_name,
        &config_spec.fields,
        &config_attr.extra_derives,
    )];
    collect_subtypes(&config_spec.fields, &mut items, &config_attr.extra_derives);

    let private_mod_name = syn::Ident::new(
        &struct_name.to_string().to_lowercase(),
        proc_macro2::Span::call_site(),
    );
    let help = config_attr.help;
    let export = config_attr
        .export
        .then(|| quote! { pub use #private_mod_name::*; });
    quote! {
        pub mod #private_mod_name {
            #(#items)*

            impl #struct_name {
                /// Loads the configuration from the process environment. On error, prints every
                /// problem to stderr and exits with status 2. Unless disabled with
                /// `#[config(help = false)]`, a `--help` / `-h` argument prints [`Self::help`]
                /// and exits with status 0.
                pub fn parse() -> Self {
                    rconf_env::__private::parse_or_exit(&rconf_env::Source::env(), #help)
                }

                /// The `--help` text: every environment variable with its accepted values, doc,
                /// default, and whether it is required.
                pub fn help() -> String {
                    rconf_env::help::render::<Self>()
                }

                /// Loads the configuration from the process environment.
                ///
                /// # Errors
                /// Every field that is missing or does not parse.
                pub fn try_parse() -> Result<Self, rconf_env::Error> {
                    <Self as rconf_env::Config>::from_source(&rconf_env::Source::env())
                }

                /// Loads the configuration from `vars` only (`(name, value)` pairs), ignoring the
                /// process environment. On error, prints every problem and exits with status 2.
                pub fn parse_from<I, K, V>(vars: I) -> Self
                where
                    I: IntoIterator<Item = (K, V)>,
                    K: Into<String>,
                    V: Into<String>,
                {
                    rconf_env::__private::parse_or_exit(&rconf_env::Source::from_iter(vars), false)
                }

                /// Loads the configuration from `vars` only (`(name, value)` pairs), ignoring the
                /// process environment.
                ///
                /// # Errors
                /// Every field that is missing or does not parse.
                pub fn try_parse_from<I, K, V>(vars: I) -> Result<Self, rconf_env::Error>
                where
                    I: IntoIterator<Item = (K, V)>,
                    K: Into<String>,
                    V: Into<String>,
                {
                    <Self as rconf_env::Config>::from_source(&rconf_env::Source::from_iter(vars))
                }
            }
        }

        pub use #private_mod_name::#struct_name;
        #export
    }
}

fn collect_subtypes(fields: &[Spec], items: &mut Vec<TokenStream>, extra_derives: &[syn::Path]) {
    for field in fields {
        match &field.variant {
            GenericSpec::SubtypeSpec(subtype_spec) => {
                let struct_ident =
                    syn::Ident::new(&field.field_type, proc_macro2::Span::call_site());
                items.push(generate_single_struct(
                    &struct_ident,
                    subtype_spec,
                    extra_derives,
                ));
                collect_subtypes(subtype_spec, items, extra_derives);
            }
            GenericSpec::EnumSpec(enum_spec) if !enum_spec.variants.is_empty() => {
                let enum_ident =
                    syn::Ident::new(&enum_spec.enum_name, proc_macro2::Span::call_site());
                items.push(generate_enum(&enum_ident, enum_spec, extra_derives));
            }
            _ => {}
        }
    }
}
