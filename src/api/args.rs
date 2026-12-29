//! Parsing `#[api(...)]`.

use syn::parse::{ParseStream, Parser};
use syn::punctuated::Punctuated;
use syn::{parenthesized, LitInt, LitStr, Path, Token, Type};

#[derive(Default)]
pub(crate) struct Args {
    pub tags: Vec<LitStr>,
    pub operation_id: Option<LitStr>,
    pub summary: Option<LitStr>,
    pub description: Option<LitStr>,
    pub responses: Vec<Resp>,
    pub security: Vec<LitStr>,
    pub public: bool,
    pub deprecated: bool,
    pub hidden: bool,
    pub strict: bool,
    pub krate: Option<Path>,
}

pub(crate) struct Resp {
    pub status: String,
    pub description: Option<LitStr>,
    pub body: Option<Type>,
}

fn strings(input: ParseStream) -> syn::Result<Vec<LitStr>> {
    let content;
    parenthesized!(content in input);
    Ok(Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?
        .into_iter()
        .collect())
}

fn status(input: ParseStream) -> syn::Result<String> {
    if input.peek(LitInt) {
        let n: LitInt = input.parse()?;
        let code: u16 = n.base10_parse()?;
        if !(100..=599).contains(&code) {
            return Err(syn::Error::new(n.span(), "a status is 100 to 599"));
        }
        Ok(code.to_string())
    } else {
        // "default", "4XX"
        Ok(input.parse::<LitStr>()?.value())
    }
}

// response(404), response(404, "gone"), response(201, "made", body = User),
// response(status = 409, description = "taken", body = Conflict)
fn response(input: ParseStream) -> syn::Result<Resp> {
    let content;
    parenthesized!(content in input);
    let mut resp = Resp {
        status: String::new(),
        description: None,
        body: None,
    };
    if !content.peek(syn::Ident) {
        resp.status = status(&content)?;
        if content.peek(Token![,]) && content.peek2(LitStr) {
            content.parse::<Token![,]>()?;
            resp.description = Some(content.parse()?);
        }
    }
    let mut first = resp.status.is_empty();
    while !content.is_empty() {
        if !std::mem::take(&mut first) {
            content.parse::<Token![,]>()?;
            if content.is_empty() {
                break;
            }
        }
        let key: syn::Ident = content.parse()?;
        content.parse::<Token![=]>()?;
        match key.to_string().as_str() {
            "status" => resp.status = status(&content)?,
            "description" => resp.description = Some(content.parse()?),
            "body" => resp.body = Some(content.parse()?),
            _ => return Err(syn::Error::new(key.span(), "expected status, description or body")),
        }
    }
    if resp.status.is_empty() {
        return Err(content.error("a response needs a status"));
    }
    Ok(resp)
}

pub(crate) fn parse(tokens: proc_macro2::TokenStream) -> syn::Result<Args> {
    let mut args = Args::default();
    let parser = syn::meta::parser(|meta| {
        let p = &meta.path;
        if p.is_ident("tag") {
            args.tags.push(meta.value()?.parse()?);
        } else if p.is_ident("tags") {
            args.tags.extend(strings(meta.input)?);
        } else if p.is_ident("operation_id") {
            args.operation_id = Some(meta.value()?.parse()?);
        } else if p.is_ident("summary") {
            args.summary = Some(meta.value()?.parse()?);
        } else if p.is_ident("description") {
            args.description = Some(meta.value()?.parse()?);
        } else if p.is_ident("response") {
            args.responses.push(response(meta.input)?);
        } else if p.is_ident("security") {
            if meta.input.peek(Token![=]) {
                args.security.push(meta.value()?.parse()?);
            } else {
                args.security.extend(strings(meta.input)?);
            }
        } else if p.is_ident("public") {
            args.public = true;
        } else if p.is_ident("deprecated") {
            args.deprecated = true;
        } else if p.is_ident("hidden") {
            args.hidden = true;
        } else if p.is_ident("strict") {
            args.strict = true;
        } else if p.is_ident("crate") {
            args.krate = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(
                "expected tag, tags, operation_id, summary, description, response, \
                 security, public, deprecated, hidden, strict or crate",
            ));
        }
        Ok(())
    });
    parser.parse2(tokens)?;
    Ok(args)
}

/// The reason phrase, for a response given without a description.
pub(crate) fn reason(status: &str) -> &'static str {
    match status {
        "200" => "OK",
        "201" => "Created",
        "202" => "Accepted",
        "204" => "No Content",
        "301" => "Moved Permanently",
        "302" => "Found",
        "304" => "Not Modified",
        "400" => "Bad Request",
        "401" => "Unauthorized",
        "403" => "Forbidden",
        "404" => "Not Found",
        "409" => "Conflict",
        "410" => "Gone",
        "413" => "Content Too Large",
        "415" => "Unsupported Media Type",
        "422" => "Unprocessable Content",
        "429" => "Too Many Requests",
        "500" => "Internal Server Error",
        "503" => "Service Unavailable",
        "default" => "Error",
        _ => "Response",
    }
}
