//! `iter_map()`: flattens a config struct into `HashMap<String, String>`.
use proc_macro2::TokenStream;
use quote::quote;
use rconf_env_core::{GenericSpec, PATH_BUF, Spec};

use crate::duration;

/// One `map.insert(...)` (or loop, for sections) per field.
pub(crate) fn iter_map_entries(fields: &[Spec]) -> Vec<TokenStream> {
    fields.iter().map(entry).collect()
}

fn entry(field: &Spec) -> TokenStream {
    let field_name = syn::Ident::new(&field.name, proc_macro2::Span::call_site());
    let key = &field.name;
    // `Option<T>` / `Option<Vec<T>>`: iterate the inner value so `v` is a `&T` either way.
    let values = if field.optional {
        quote! { self.#field_name.iter().flatten() }
    } else {
        quote! { self.#field_name.iter() }
    };
    match &field.variant {
        // Flatten sections recursively.
        GenericSpec::SubtypeSpec(_) | GenericSpec::ExternalSpec(_) => quote! {
            for (k, v) in self.#field_name.iter_map() {
                map.insert(format!("{}.{}", #key, k), v);
            }
        },
        // Arrays: join with commas, the same form the env var takes.
        GenericSpec::VecSpec(_) => {
            let elem = field
                .field_type
                .strip_prefix("Vec<")
                .and_then(|t| t.strip_suffix('>'))
                .unwrap_or(&field.field_type);
            let item = value_to_string(elem, &quote! { v });
            quote! {
                map.insert(
                    #key.to_string(),
                    #values.map(|v| #item).collect::<Vec<_>>().join(","),
                );
            }
        }
        GenericSpec::EnumSpec(e) if e.is_vec => quote! {
            map.insert(
                #key.to_string(),
                #values
                    .map(rconf_env::__private::enum_name)
                    .collect::<Vec<_>>()
                    .join(","),
            );
        },
        GenericSpec::EnumSpec(_) if field.optional => quote! {
            map.insert(
                #key.to_string(),
                self.#field_name
                    .as_ref()
                    .map(rconf_env::__private::enum_name)
                    .unwrap_or_default(),
            );
        },
        GenericSpec::EnumSpec(_) => quote! {
            map.insert(#key.to_string(), rconf_env::__private::enum_name(&self.#field_name));
        },
        // Secrets are written in clear: `iter_map()` is for inspection of the loaded values.
        GenericSpec::FieldSpec(_) => {
            let value = if field.secret {
                quote! { v.expose_secret() }
            } else {
                quote! { v }
            };
            let item = value_to_string(&field.field_type, &value);
            if field.optional {
                quote! {
                    map.insert(
                        #key.to_string(),
                        self.#field_name.as_ref().map(|v| #item).unwrap_or_default(),
                    );
                }
            } else {
                quote! {
                    let v = &self.#field_name;
                    map.insert(#key.to_string(), #item);
                }
            }
        }
    }
}

/// `String` form of one value of type `elem_type`; `value` is a reference to it.
/// `PathBuf` has no `Display` (uses `Path::display`); durations use the `rconf_env` formatter so the
/// output parses back (`1h30m`).
fn value_to_string(elem_type: &str, value: &TokenStream) -> TokenStream {
    if elem_type == PATH_BUF {
        quote! { (#value).display().to_string() }
    } else if let Some(format) = duration::format_expr(elem_type, value) {
        format
    } else {
        quote! { (#value).to_string() }
    }
}
