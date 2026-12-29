//! `#[api]`: describe a handler for toxi-openapi.
//!
//! The function is left exactly as written. Next to it goes a describe
//! function, registered under the function's type, which toxi-openapi
//! finds when it walks the router.

use proc_macro2::TokenStream;
use quote::{quote, ToTokens};
use syn::{FnArg, ItemFn, ReturnType, Type};

mod args;

use args::{reason, Args};

pub(crate) fn expand(attr: TokenStream, item: TokenStream, default_crate: TokenStream) -> TokenStream {
    let result = args::parse(attr).and_then(|args| {
        let func: ItemFn = syn::parse2(item.clone())?;
        build(&args, &func, default_crate)
    });
    match result {
        Ok(tokens) => tokens,
        Err(err) => {
            // keep the function so one bad attribute is one error, not many
            let err = err.to_compile_error();
            quote!(#item #err)
        }
    }
}

fn build(args: &Args, func: &ItemFn, default_crate: TokenStream) -> syn::Result<TokenStream> {
    let sig = &func.sig;
    if let Some(p) = sig.generics.type_params().next() {
        return Err(syn::Error::new_spanned(p, "#[api] cannot describe a generic handler"));
    }
    let krate = match &args.krate {
        Some(p) => p.to_token_stream(),
        None => default_crate,
    };
    let name = &sig.ident;

    let mut inputs = Vec::new();
    for arg in &sig.inputs {
        match arg {
            FnArg::Receiver(r) => {
                return Err(syn::Error::new_spanned(r, "#[api] goes on a free function"))
            }
            FnArg::Typed(t) => inputs.push((*t.ty).clone()),
        }
    }
    let output = output_type(sig);

    let (summary, description) = docs(func);
    let summary = args.summary.as_ref().map(|s| s.value()).or(summary);
    let description = args.description.as_ref().map(|s| s.value()).or(description);

    let mut body = Vec::new();
    if let Some(s) = summary {
        body.push(quote!(cx.summary(#s);));
    }
    if let Some(d) = description {
        body.push(quote!(cx.description(#d);));
    }
    for t in &args.tags {
        body.push(quote!(cx.tag(#t);));
    }
    if let Some(id) = &args.operation_id {
        body.push(quote!(cx.operation_id(#id);));
    }
    let probe = quote!(#krate::private::Probe);
    for ty in &inputs {
        body.push(if args.strict {
            quote!(<#ty as #krate::OperationInput>::describe(cx);)
        } else {
            quote!((&&&#probe::<#ty>::new()).describe_input(cx);)
        });
    }
    body.push(if args.strict {
        quote!(<#output as #krate::OperationOutput>::describe(cx);)
    } else {
        quote!((&&&#probe::<#output>::new()).describe_output(cx);)
    });
    for r in &args.responses {
        let status = &r.status;
        let desc = r
            .description
            .as_ref()
            .map(|d| d.value())
            .unwrap_or_else(|| reason(status).to_string());
        body.push(match (&r.body, args.strict) {
            (None, _) => quote!(cx.add_response(#status, #krate::Response::new(#desc));),
            (Some(ty), false) => quote!((&&#probe::<#ty>::new()).describe_body(cx, #status, #desc);),
            (Some(ty), true) => quote! {
                let schema = cx.output_schema::<#ty>();
                cx.add_response(#status, #krate::Response::json(#desc, schema));
            },
        });
    }
    // a declared 201 replaces the 200 the return type implied
    if args.responses.iter().any(|r| r.status.starts_with('2') && r.status != "200") {
        if !args.responses.iter().any(|r| r.status == "200") {
            body.push(quote!(#krate::private::drop_ok(cx);));
        }
    }
    for s in &args.security {
        body.push(quote!(cx.add_security(#s);));
    }
    if args.public {
        body.push(quote!(cx.public();));
    }
    if args.deprecated {
        body.push(quote!(cx.deprecated();));
    }
    if args.hidden {
        body.push(quote!(cx.hide();));
    }

    Ok(quote! {
        #func

        #[doc(hidden)]
        const _: () = {
            #[allow(unused_imports, clippy::needless_borrow)]
            fn __toxi_api_describe(cx: &mut #krate::private::DescribeCx<'_>) {
                use #krate::private::probes::*;
                #(#body)*
            }

            #krate::private::inventory::submit! {
                #krate::private::HandlerDoc::new(
                    || #krate::private::type_id_of(&#name),
                    __toxi_api_describe,
                )
            }
        };
    })
}

/// The return type, looking through `impl Future<Output = T>`.
fn output_type(sig: &syn::Signature) -> Type {
    let unit: Type = syn::parse_quote!(());
    let ty = match &sig.output {
        ReturnType::Default => return unit,
        ReturnType::Type(_, ty) => (**ty).clone(),
    };
    if sig.asyncness.is_some() {
        return ty;
    }
    let Type::ImplTrait(imp) = &ty else { return ty };
    for bound in &imp.bounds {
        let syn::TypeParamBound::Trait(t) = bound else { continue };
        let Some(seg) = t.path.segments.last() else { continue };
        let syn::PathArguments::AngleBracketed(a) = &seg.arguments else { continue };
        for arg in &a.args {
            if let syn::GenericArgument::AssocType(at) = arg {
                if at.ident == "Output" {
                    return at.ty.clone();
                }
            }
        }
    }
    unit
}

/// Summary and description from the doc comment: the first paragraph,
/// then the rest.
fn docs(func: &ItemFn) -> (Option<String>, Option<String>) {
    let mut lines = Vec::new();
    for attr in &func.attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value {
                let v = s.value();
                if v.trim().is_empty() {
                    lines.push(String::new());
                }
                for line in v.lines() {
                    lines.push(line.strip_prefix(' ').unwrap_or(line).trim_end().to_string());
                }
            }
        }
    }
    let text = lines.join("\n");
    let text = text.trim();
    if text.is_empty() {
        return (None, None);
    }
    let (first, rest) = text.split_once("\n\n").unwrap_or((text, ""));
    let summary = first.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    let rest = rest.trim();
    (Some(summary), (!rest.is_empty()).then(|| rest.to_string()))
}
