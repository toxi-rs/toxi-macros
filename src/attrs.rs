//! `#[model(...)]` on the struct: table name and primary key.

use syn::spanned::Spanned;
use syn::{DeriveInput, LitStr};

pub(crate) fn parse_model_attributes(input: &DeriveInput) -> syn::Result<(String, Vec<String>)> {
    let mut table_name = None;
    let mut table_alias = None;
    let mut primary_keys = Vec::new();

    for attr in &input.attrs {
        if !attr.path().is_ident("model") {
            continue;
        }
        // A bare `#[model]` carries nothing to read.
        if matches!(attr.meta, syn::Meta::Path(_)) {
            continue;
        }

        // Hand-rolled rather than `parse_nested_meta`, which refuses a bare
        // literal and so cannot see the second half of
        // `primary_key = "a", "b"`.
        let parse = |stream: syn::parse::ParseStream| -> syn::Result<()> {
            let mut after_primary_key = false;

            while !stream.is_empty() {
                if stream.peek(LitStr) {
                    let lit: LitStr = stream.parse()?;
                    if !after_primary_key {
                        return Err(syn::Error::new(
                            lit.span(),
                            "a bare string in #[model(...)] only follows `primary_key = \"...\"`",
                        ));
                    }
                    primary_keys.push(lit.value());
                } else {
                    let key: syn::Ident = stream.parse()?;
                    after_primary_key = false;

                    if key == "table_name" {
                        if table_name.is_some() {
                            return Err(syn::Error::new(key.span(), "duplicate `table_name` in #[model(...)]"));
                        }
                        stream.parse::<syn::Token![=]>()?;
                        table_name = Some(stream.parse::<LitStr>()?.value());
                    } else if key == "table" {
                        if table_alias.is_some() {
                            return Err(syn::Error::new(key.span(), "duplicate `table` in #[model(...)]"));
                        }
                        stream.parse::<syn::Token![=]>()?;
                        table_alias = Some(stream.parse::<LitStr>()?.value());
                    } else if key == "primary_key" {
                        stream.parse::<syn::Token![=]>()?;
                        primary_keys.push(stream.parse::<LitStr>()?.value());
                        after_primary_key = true;
                    } else {
                        return Err(syn::Error::new(
                            key.span(),
                            "unsupported model attribute; expected `table_name = \"...\"`, `table = \"...\"`, or `primary_key = \"...\"`",
                        ));
                    }
                }

                if stream.is_empty() {
                    break;
                }
                stream.parse::<syn::Token![,]>()?;
            }

            Ok(())
        };

        attr.parse_args_with(parse)?;
    }

    if table_name.is_some() && table_alias.is_some() {
        return Err(syn::Error::new(
            input.span(),
            "use either `table_name` or `table` in #[model(...)], not both",
        ));
    }

    let final_table_name = table_name.or(table_alias).unwrap_or_else(|| {
        let name = &input.ident;
        format!("{}s", name.to_string().to_lowercase())
    });

    Ok((final_table_name, primary_keys))
}

#[allow(dead_code)]
fn parse_table_name(input: &DeriveInput) -> syn::Result<Option<String>> {
    let mut table_name = None;
    let mut table_alias = None;

    for attr in &input.attrs {
        if !attr.path().is_ident("model") {
            continue;
        }

        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("table_name") {
                if table_name.is_some() {
                    return Err(meta.error("duplicate `table_name` in #[model(...)]"));
                }
                let lit: LitStr = meta.value()?.parse()?;
                table_name = Some(lit.value());
                return Ok(());
            }

            if meta.path.is_ident("table") {
                if table_alias.is_some() {
                    return Err(meta.error("duplicate `table` in #[model(...)]"));
                }
                let lit: LitStr = meta.value()?.parse()?;
                table_alias = Some(lit.value());
                return Ok(());
            }

            Err(meta.error(
                "unsupported model attribute; expected `table_name = \"...\"` or `table = \"...\"`",
            ))
        })?;
    }

    if table_name.is_some() && table_alias.is_some() {
        return Err(syn::Error::new(
            input.span(),
            "use either `table_name` or `table` in #[model(...)], not both",
        ));
    }

    if table_name.is_none() {
        table_name = table_alias;
    }

    Ok(table_name)
}
