//! `#[derive(FromRow)]` that reaches sqlx through `::toxi::db::sqlx`, so
//! the user's crate needs no sqlx dependency of its own.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr};

#[derive(Default)]
struct FieldOpts {
    rename: Option<String>,
    default: bool,
    skip: bool,
}

fn field_opts(field: &syn::Field) -> syn::Result<FieldOpts> {
    let mut opts = FieldOpts::default();
    for attr in field.attrs.iter().filter(|a| a.path().is_ident("sqlx")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("rename") {
                opts.rename = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("default") {
                opts.default = true;
            } else if meta.path.is_ident("skip") {
                opts.skip = true;
            } else {
                return Err(meta.error(
                    "toxi's FromRow takes `rename = \"..\"`, `default` and `skip`; \
                     for anything else derive `sqlx::FromRow` instead",
                ));
            }
            Ok(())
        })?;
    }
    Ok(opts)
}

pub fn derive_from_row_impl(input: &DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    let fields = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(named) => &named.named,
            _ => {
                return Err(syn::Error::new_spanned(name, "FromRow needs a struct with named fields"))
            }
        },
        _ => return Err(syn::Error::new_spanned(name, "FromRow needs a struct with named fields")),
    };
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "toxi's FromRow does not take generic structs; derive `sqlx::FromRow` instead",
        ));
    }

    let sqlx = quote!(::toxi::db::sqlx);
    let mut bounds = Vec::new();
    let mut inits = Vec::new();
    for field in fields {
        let ident = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let opts = field_opts(field)?;
        if opts.skip {
            inits.push(quote!(#ident: ::core::default::Default::default()));
            continue;
        }
        let column = opts.rename.unwrap_or_else(|| {
            let s = ident.to_string();
            s.strip_prefix("r#").map(str::to_owned).unwrap_or(s)
        });
        bounds.push(quote!(#ty: #sqlx::Decode<'r, R::Database> + #sqlx::Type<R::Database>));
        let get = quote!(#sqlx::Row::try_get::<#ty, _>(row, #column));
        if opts.default {
            inits.push(quote!(#ident: match #get {
                ::core::result::Result::Err(#sqlx::Error::ColumnNotFound(_)) => {
                    ::core::default::Default::default()
                }
                other => other?,
            }));
        } else {
            inits.push(quote!(#ident: #get?));
        }
    }

    Ok(quote! {
        impl<'r, R> #sqlx::FromRow<'r, R> for #name
        where
            R: #sqlx::Row,
            &'r str: #sqlx::ColumnIndex<R>,
            #(#bounds,)*
        {
            fn from_row(row: &'r R) -> ::core::result::Result<Self, #sqlx::Error> {
                ::core::result::Result::Ok(Self { #(#inits,)* })
            }
        }
    })
}
