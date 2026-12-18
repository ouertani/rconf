//! Struct generation: one plain struct per config table, plus its `rconf_env::Config` impl that loads
//! every field from env vars and defaults.
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use rconf_env_core::{EnumField, GenericSpec, PATH_BUF, Spec, URL, nonzero_int};

use crate::{
    defaults::{check_default, default_value, element_string},
    duration, enums,
    iter_map::iter_map_entries,
    nonzero,
    url::check_url_feature,
};

pub(crate) fn generate_single_struct(
    struct_ident: &syn::Ident,
    fields: &[Spec],
    extra_derives: &[syn::Path],
) -> TokenStream {
    for field in fields {
        check_url_feature(field);
        duration::check_field(field);
        nonzero::check_field(field);
        check_reachable(field);
    }
    let definitions = fields.iter().map(definition);
    let loads = fields.iter().map(load);
    let inits = fields.iter().map(init);
    let iter_map = iter_map_entries(fields);
    let env_vars = fields.iter().map(env_var);
    let extra_derives =
        (!extra_derives.is_empty()).then(|| quote! { #[derive(#(#extra_derives),*)] });

    quote! {
        #[derive(Debug, Clone, PartialEq)]
        #extra_derives
        pub struct #struct_ident {
            #(#definitions)*
        }

        impl #struct_ident {
            /// All values as `field -> value` strings; sections use dotted keys (`redis.url`).
            pub fn iter_map(&self) -> std::collections::HashMap<String, String> {
                let mut map = std::collections::HashMap::new();
                #(#iter_map)*
                map
            }
        }

        impl rconf_env::Config for #struct_ident {
            fn from_source(source: &rconf_env::Source) -> Result<Self, rconf_env::Error> {
                let mut errors: Vec<rconf_env::FieldError> = Vec::new();
                #(#loads)*
                if !errors.is_empty() {
                    return Err(rconf_env::Error::new(errors));
                }
                Ok(Self {
                    #(#inits)*
                })
            }

            fn iter_map(&self) -> std::collections::HashMap<String, String> {
                Self::iter_map(self)
            }

            fn env_vars() -> Vec<rconf_env::EnvVar> {
                let mut vars: Vec<rconf_env::EnvVar> = Vec::new();
                #(#env_vars)*
                vars
            }
        }
    }
}

/// A required single value with no `env` and no `default` could never be loaded.
fn check_reachable(field: &Spec) {
    let (env, has_default, is_vec) = match &field.variant {
        GenericSpec::FieldSpec(f) => (&f.env, f.default.is_some(), false),
        GenericSpec::EnumSpec(e) => (
            &e.env,
            e.default.is_some() || e.vec_default.is_some(),
            e.is_vec,
        ),
        _ => return,
    };
    assert!(
        field.optional || is_vec || env.is_some() || has_default,
        "Field `{}` has neither `env` nor `default`, so it can never be set: \
         add one of them or `optional = true`",
        field.id
    );
}

fn ident(field: &Spec) -> syn::Ident {
    syn::Ident::new(&field.name, proc_macro2::Span::call_site())
}

fn local(field: &Spec) -> syn::Ident {
    format_ident!("__rconf_{}", field.name)
}

/// The field's Rust type, without the `Option` of `optional = true`.
fn rust_type(field: &Spec) -> TokenStream {
    let ty: TokenStream = field.field_type.parse().expect("Invalid type in config");
    if field.secret && field.field_type == "String" {
        quote! { rconf_env::StringSecret }
    } else if field.secret {
        quote! { rconf_env::Secret<#ty> }
    } else {
        ty
    }
}

fn definition(field: &Spec) -> TokenStream {
    let name = ident(field);
    let ty = rust_type(field);
    let doc = field.doc.as_ref().map(|d| quote! { #[doc = #d] });
    let ty = if field.optional {
        quote! { Option<#ty> }
    } else {
        ty
    };
    quote! {
        #doc
        pub #name: #ty,
    }
}

/// Parser of one element: `fn(&str) -> Result<T, impl Display>`.
fn element_parser(elem_type: &str) -> TokenStream {
    if elem_type == "bool" {
        return quote! { rconf_env::__private::parse_bool };
    }
    if let Some(parse) = duration::parse_fn(elem_type) {
        return parse;
    }
    let ty: TokenStream = elem_type.parse().expect("Invalid type in config");
    quote! { rconf_env::__private::parse_from_str::<#ty> }
}

fn vec_element(field_type: &str) -> &str {
    field_type
        .strip_prefix("Vec<")
        .and_then(|t| t.strip_suffix('>'))
        .unwrap_or(field_type)
}

fn field_info(field: &Spec, env: Option<&String>, required: bool) -> TokenStream {
    let id = &field.id;
    let env = env.map_or_else(|| quote! { None }, |e| quote! { Some(#e) });
    let secret = field.secret;
    quote! {
        &rconf_env::__private::Field { id: #id, env: #env, secret: #secret, required: #required }
    }
}

/// `let __rconf_x: Option<T> = ...;` reading one field.
fn load(field: &Spec) -> TokenStream {
    let var = local(field);
    let ty = rust_type(field);
    match &field.variant {
        GenericSpec::FieldSpec(f) => {
            let mut parser = element_parser(&field.field_type);
            if field.secret {
                parser = quote! { |s: &str| (#parser)(s).map(Into::into) };
            }
            let mut target_check = None;
            let default = f.default.as_ref().map_or_else(
                || quote! { None },
                |d| {
                    check_default(field, &field.field_type, d);
                    target_check = nonzero::target_check(field, d);
                    let value = default_value(field, d, &parser);
                    quote! { Some(|| #value) }
                },
            );
            let info = field_info(field, f.env.as_ref(), !field.optional);
            quote! {
                #target_check
                let #var: Option<#ty> =
                    rconf_env::__private::scalar(source, &mut errors, #info, #parser, #default);
            }
        }
        GenericSpec::VecSpec(f) => {
            let elem = vec_element(&field.field_type);
            let parser = element_parser(elem);
            let mut target_checks = Vec::new();
            let default = f.default.as_ref().map_or_else(
                || quote! { None },
                |d| {
                    let values: Vec<TokenStream> = d
                        .as_array()
                        .expect("array default checked by rconf_env_core")
                        .iter()
                        .map(|v| {
                            let v = element_string(field, v);
                            check_default(field, elem, &v);
                            target_checks.extend(nonzero::target_check(field, &v));
                            default_value(field, &v, &parser)
                        })
                        .collect();
                    if values.is_empty() {
                        quote! { Some(Vec::new) }
                    } else {
                        quote! { Some(|| vec![#(#values),*]) }
                    }
                },
            );
            let info = field_info(field, f.env.as_ref(), false);
            quote! {
                #(#target_checks)*
                let #var: Option<#ty> =
                    rconf_env::__private::list(source, &mut errors, #info, #parser, #default);
            }
        }
        GenericSpec::EnumSpec(e) => load_enum(field, e),
        GenericSpec::SubtypeSpec(_) | GenericSpec::ExternalSpec(_) => quote! {
            let #var: Option<#ty> = rconf_env::__private::nested::<#ty>(source, &mut errors);
        },
    }
}

fn load_enum(field: &Spec, e: &EnumField) -> TokenStream {
    let var = local(field);
    let ty = rust_type(field);
    let parser = enums::parser(e);
    if e.is_vec {
        let default = e.vec_default.as_ref().map_or_else(
            || quote! { None },
            |defaults| {
                let values = defaults.iter().map(|d| enums::variant_expr(field, e, d));
                quote! { Some(|| vec![#(#values),*]) }
            },
        );
        let info = field_info(field, e.env.as_ref(), false);
        quote! {
            let #var: Option<#ty> =
                rconf_env::__private::list(source, &mut errors, #info, #parser, #default);
        }
    } else {
        let default = e.default.as_ref().map_or_else(
            || quote! { None },
            |d| {
                let value = enums::variant_expr(field, e, d);
                quote! { Some(|| #value) }
            },
        );
        let info = field_info(field, e.env.as_ref(), !field.optional);
        quote! {
            let #var: Option<#ty> =
                rconf_env::__private::scalar(source, &mut errors, #info, #parser, #default);
        }
    }
}

/// `name: value,` in the struct literal, once no error was reported.
fn init(field: &Spec) -> TokenStream {
    let name = ident(field);
    let var = local(field);
    let is_vec = match &field.variant {
        GenericSpec::VecSpec(_) => true,
        GenericSpec::EnumSpec(e) => e.is_vec,
        _ => false,
    };
    if field.optional {
        quote! { #name: #var, }
    } else if is_vec {
        // An unset array with no default is empty, not an error.
        quote! { #name: #var.unwrap_or_default(), }
    } else {
        quote! { #name: #var.expect("rconf_env: a missing value is reported as an error"), }
    }
}

/// User-facing name of a scalar type: `string`, `path`, `url`, `duration`, `nonzero_u32`, `u16`.
fn type_label(ty: &str) -> String {
    if ty == "String" {
        return "string".to_string();
    }
    if ty == PATH_BUF {
        return "path".to_string();
    }
    if ty == URL {
        return "url".to_string();
    }
    if duration::parse_fn(ty).is_some() {
        return "duration".to_string();
    }
    if let Some(int) = nonzero_int(ty) {
        return format!("nonzero_{int}");
    }
    ty.to_string()
}

/// `vars.push(...)` describing a field's env var for `--help`; sections add their own vars.
fn env_var(field: &Spec) -> TokenStream {
    let id = &field.id;
    let doc = field
        .doc
        .as_ref()
        .map_or_else(|| quote! { None }, |d| quote! { Some(#d) });
    let secret = field.secret;
    let (env, value, default, required) = match &field.variant {
        GenericSpec::SubtypeSpec(_) | GenericSpec::ExternalSpec(_) => {
            let ty = rust_type(field);
            return quote! { vars.extend(<#ty as rconf_env::Config>::env_vars()); };
        }
        GenericSpec::FieldSpec(f) => {
            let label = type_label(&field.field_type);
            (
                &f.env,
                quote! { #label.to_string() },
                f.default.clone(),
                !field.optional && f.default.is_none(),
            )
        }
        GenericSpec::VecSpec(f) => {
            let label = format!("{},...", type_label(vec_element(&field.field_type)));
            let default = f.default.as_ref().and_then(|d| d.as_array()).map(|d| {
                d.iter()
                    .map(|v| element_string(field, v))
                    .collect::<Vec<_>>()
                    .join(",")
            });
            (&f.env, quote! { #label.to_string() }, default, false)
        }
        GenericSpec::EnumSpec(e) => {
            let ty = enums::enum_type(e);
            let names = quote! { rconf_env::__private::enum_values::<#ty>() };
            let value = if e.is_vec {
                quote! { format!("{},...", #names) }
            } else {
                names
            };
            // External enum defaults name the Rust variant: show `type` for `r#type`.
            let unraw = |d: &String| d.trim_start_matches("r#").to_string();
            let default = if e.is_vec {
                e.vec_default
                    .as_ref()
                    .map(|d| d.iter().map(unraw).collect::<Vec<_>>().join(","))
            } else {
                e.default.as_ref().map(unraw)
            };
            let required = !field.optional && !e.is_vec && default.is_none();
            (&e.env, value, default, required)
        }
    };
    let Some(env) = env else {
        // Fields without `env` cannot be changed, so `--help` does not list them.
        return quote! {};
    };
    let default = default.map_or_else(|| quote! { None }, |d| quote! { Some(#d) });
    quote! {
        vars.push(rconf_env::EnvVar::new(#id, #env, #value, #doc, #default, #required, #secret));
    }
}
