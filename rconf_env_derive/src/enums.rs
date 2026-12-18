//! Enum fields: inline enum generation, the `rconf_env::EnumValue` impl, `#[derive(EnumValue)]`, and
//! the parser / default expressions of `enum = ...` fields.
use proc_macro2::TokenStream;
use quote::quote;
use rconf_env_core::{EnumField, Spec};

/// `impl rconf_env::EnumValue` for a fieldless enum, from `(variant, accepted name)` pairs.
fn enum_value_impl(enum_ident: &syn::Ident, variants: &[(syn::Ident, String)]) -> TokenStream {
    let all = variants.iter().map(|(v, _)| quote! { Self::#v });
    let names = variants
        .iter()
        .map(|(v, name)| quote! { Self::#v => #name, });
    quote! {
        impl rconf_env::EnumValue for #enum_ident {
            fn variants() -> &'static [Self] {
                &[#(#all),*]
            }
            fn name(&self) -> &'static str {
                match self {
                    #(#names)*
                }
            }
        }
    }
}

/// Generates an inline enum (`enum = "Name"` + `variants`) with its `EnumValue` and `Display`.
pub(crate) fn generate_enum(
    enum_ident: &syn::Ident,
    enum_spec: &EnumField,
    extra_derives: &[syn::Path],
) -> TokenStream {
    let variants: Vec<(syn::Ident, String)> = enum_spec
        .variants
        .iter()
        .map(|name| {
            let ident = EnumField::variant_ident(name);
            let ident = syn::parse_str(&ident).unwrap_or_else(|_| {
                panic!(
                    "Invalid enum variant `{name}` in `{enum_ident}`: `{ident}` is not a valid Rust identifier"
                )
            });
            (ident, name.clone())
        })
        .collect();
    // Serde keeps the TOML spelling too when the enum derives Serialize/Deserialize.
    let has_serde = extra_derives.iter().any(|p| {
        p.segments
            .last()
            .is_some_and(|s| s.ident == "Serialize" || s.ident == "Deserialize")
    });
    let definitions = variants.iter().map(|(ident, name)| {
        let serde_rename = has_serde.then(|| quote! { #[serde(rename = #name)] });
        quote! {
            #serde_rename
            #ident,
        }
    });
    let extra_derives_attr =
        (!extra_derives.is_empty()).then(|| quote! { #[derive(#(#extra_derives),*)] });
    let enum_value = enum_value_impl(enum_ident, &variants);

    quote! {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
        #extra_derives_attr
        pub enum #enum_ident {
            #(#definitions)*
        }
        #enum_value
        impl std::fmt::Display for #enum_ident {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(rconf_env::EnumValue::name(self))
            }
        }
    }
}

/// `#[derive(EnumValue)]`: fieldless enums only. A variant is written as its identifier
/// (`r#type` as `type`) unless `#[rconf_env(name = "...")]` says otherwise.
pub(crate) fn derive_enum_value(input: &syn::DeriveInput) -> syn::Result<TokenStream> {
    let syn::Data::Enum(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "EnumValue can only be derived for enums",
        ));
    };
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "EnumValue cannot be derived for generic enums",
        ));
    }
    let mut variants = Vec::new();
    for v in &data.variants {
        if !matches!(v.fields, syn::Fields::Unit) {
            return Err(syn::Error::new_spanned(
                v,
                "EnumValue variants cannot have fields",
            ));
        }
        let mut name = syn::ext::IdentExt::unraw(&v.ident).to_string();
        for attr in v.attrs.iter().filter(|a| a.path().is_ident("rconf_env")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    name = meta.value()?.parse::<syn::LitStr>()?.value();
                    Ok(())
                } else {
                    Err(meta.error("unknown rconf_env attribute, expected `name = \"...\"`"))
                }
            })?;
        }
        variants.push((v.ident.clone(), name));
    }
    Ok(enum_value_impl(&input.ident, &variants))
}

/// The enum type of a field, e.g. `Color` or `crate::LogLevel`.
pub(crate) fn enum_type(e: &EnumField) -> TokenStream {
    e.enum_name.parse().expect("Invalid enum path")
}

/// `|s| rconf_env::__private::parse_enum::<E>(s, ignore_case)`.
pub(crate) fn parser(e: &EnumField) -> TokenStream {
    let ty = enum_type(e);
    let ignore_case = !e.case_sensitive;
    quote! { |s: &str| rconf_env::__private::parse_enum::<#ty>(s, #ignore_case) }
}

/// `E::Variant` for a default; external enums name the Rust variant (`r#type`).
pub(crate) fn variant_expr(field: &Spec, e: &EnumField, value: &str) -> TokenStream {
    let ty = enum_type(e);
    let ident = e.default_ident(value).unwrap_or_else(|| {
        panic!(
            "Invalid enum variant `{value}` in default of `{}`",
            field.id
        )
    });
    // `parse_str` (unlike `Ident::new`) accepts raw identifiers such as `r#type`.
    let variant: syn::Ident = syn::parse_str(&ident).unwrap_or_else(|_| {
        panic!(
            "Invalid enum variant `{value}` in default of `{}`",
            field.id
        )
    });
    quote! { #ty::#variant }
}
