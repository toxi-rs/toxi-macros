//! Recognising field types by name.

use quote::quote;
use syn::Type;

pub(crate) fn is_string_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "String")
            .unwrap_or(false),
        _ => false,
    }
}

pub(crate) fn is_datetime_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "DateTime")
            .unwrap_or(false),
        _ => false,
    }
}

pub(crate) fn is_i64_type(ty: &Type) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == "i64")
            .unwrap_or(false),
        _ => false,
    }
}

pub(crate) fn is_option_datetime_type(ty: &Type) -> bool {
    let Type::Path(tp) = ty else {
        return false;
    };

    let Some(last) = tp.path.segments.last() else {
        return false;
    };

    if last.ident != "Option" {
        return false;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };

    if args.args.len() != 1 {
        return false;
    }

    let Some(syn::GenericArgument::Type(inner)) = args.args.first() else {
        return false;
    };

    is_datetime_type(inner)
}

pub(crate) fn is_option_i64_type(ty: &Type) -> bool {
    let Type::Path(tp) = ty else {
        return false;
    };

    let Some(last) = tp.path.segments.last() else {
        return false;
    };

    if last.ident != "Option" {
        return false;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return false;
    };

    if args.args.len() != 1 {
        return false;
    }

    let Some(syn::GenericArgument::Type(inner)) = args.args.first() else {
        return false;
    };

    is_i64_type(inner)
}

pub(crate) fn map_rust_type_to_column_type(ty: &Type) -> (proc_macro2::TokenStream, bool) {
    if let Some(inner) = get_option_inner(ty) {
        let (tokens, _) = map_rust_type_to_column_type(inner);
        return (tokens, true);
    }

    if is_i64_type(ty) {
        (quote!(BigInt), false)
    } else if is_type(ty, "i32") {
        (quote!(Int), false)
    } else if is_string_type(ty) {
        (quote!(Text), false)
    } else if is_type(ty, "bool") {
        (quote!(Boolean), false)
    } else if is_type(ty, "f64") {
        (quote!(Float), false)
    } else if is_type(ty, "DateTime") {
        (quote!(DateTime), false)
    } else if is_type(ty, "Value") {
        (quote!(Json), false)
    } else if is_type(ty, "Uuid") {
        (quote!(Uuid), false)
    } else {
        (quote!(Text), false)
    }
}

pub(crate) fn get_option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(tp) = ty else {
        return None;
    };

    let last = tp.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }

    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };

    if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
        Some(inner)
    } else {
        None
    }
}

pub(crate) fn is_type(ty: &Type, name: &str) -> bool {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident == name)
            .unwrap_or(false),
        _ => false,
    }
}
