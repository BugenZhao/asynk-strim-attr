//! Proc macro implementation for `asynk-strim-attr`.
//!
//! The public facade crate owns the user-facing API. This crate only parses an
//! async function, removes its final yielder argument, and rewrites the body into
//! an `asynk_strim::{stream_fn, try_stream_fn}` closure.

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;
use syn::visit_mut::{self, VisitMut};
use syn::{
    AngleBracketedGenericArguments, FnArg, GenericArgument, GenericParam, Generics, Ident, ItemFn,
    Lifetime, LifetimeParam, Pat, PatIdent, PatType, PathArguments, Receiver, ReturnType, Stmt,
    Token, Type, TypePath, TypeReference, parse_macro_input, parse_quote,
};

enum StreamKind {
    Stream,
    TryStream,
}

/// The final yielder parameter, split into the pieces needed for expansion.
///
/// `pat` and `ty` preserve the user's closure parameter spelling. `item_ty` and
/// `error_ty` drive the generated `Stream::Item` type.
struct YielderInfo {
    pat: Pat,
    ty: Type,
    item_ty: Type,
    error_ty: Option<Type>,
}

/// Transform an async function ending in `Yielder<T>` into a function returning
/// `impl Stream<Item = T>`.
///
/// The yielder parameter is removed from the public function signature and
/// reintroduced as the `stream_fn` closure parameter.
#[proc_macro_attribute]
pub fn stream(args: TokenStream, input: TokenStream) -> TokenStream {
    expand_attribute(args, input, StreamKind::Stream)
}

/// Transform an async function ending in `TryYielder<T, E>` into a function
/// returning `impl Stream<Item = Result<T, E>>`.
///
/// The source function must return a `Result`-like type whose success value is
/// `()`, such as `Result<(), E>` or a crate-local result alias.
#[proc_macro_attribute]
pub fn try_stream(args: TokenStream, input: TokenStream) -> TokenStream {
    expand_attribute(args, input, StreamKind::TryStream)
}

fn expand_attribute(args: TokenStream, input: TokenStream, kind: StreamKind) -> TokenStream {
    if !args.is_empty() {
        return syn::Error::new(Span::call_site(), "attribute arguments are not supported")
            .to_compile_error()
            .into();
    }

    let item = parse_macro_input!(input as ItemFn);
    expand_item_fn(item, kind)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_item_fn(mut item: ItemFn, kind: StreamKind) -> syn::Result<TokenStream2> {
    validate_signature(&item, &kind)?;

    // Opaque `impl Stream` return types must name every borrow captured by the
    // stream. Elided argument lifetimes would otherwise stay invisible, so make
    // them explicit before building the returned `impl Stream + 'a + '_stream0`.
    unelide_lifetimes(&mut item.sig.generics, &mut item.sig.inputs);
    let yielder = extract_yielder(&mut item.sig.inputs, &kind)?;
    let body_return_ty = validate_return_type(&item.sig.output, &kind)?;

    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = item;
    let syn::Signature {
        unsafety,
        abi,
        fn_token,
        ident,
        generics,
        inputs,
        ..
    } = sig;

    let (arguments, mut prefix_stmts) = expand_argument_patterns(inputs);
    let mut body_stmts = block.stmts;
    prefix_stmts.append(&mut body_stmts);

    let crate_path = facade_crate_path();
    let private = quote!(#crate_path::__private);
    let lifetimes: Vec<_> = generics.lifetimes().map(|lt| &lt.lifetime).collect();
    let where_clause = &generics.where_clause;
    let yielder_pat = &yielder.pat;
    let yielder_ty = &yielder.ty;
    let body = match (&kind, body_return_ty) {
        (StreamKind::Stream, _) => quote! {
            #(#prefix_stmts)*
        },
        (StreamKind::TryStream, Some(body_return_ty)) => quote! {
            let __asynk_strim_result: #body_return_ty = async move {
                #(#prefix_stmts)*
            }
            .await;
            __asynk_strim_result
        },
        (StreamKind::TryStream, None) => unreachable!("try streams must have a return type"),
    };

    let yielder_item_ty = &yielder.item_ty;
    let (fn_path, item_ty) = match kind {
        StreamKind::Stream => (
            quote!(#private::asynk_strim::stream_fn),
            quote!(#yielder_item_ty),
        ),
        StreamKind::TryStream => {
            let error_ty = yielder
                .error_ty
                .as_ref()
                .expect("try stream yielder must have an error type");
            (
                quote!(#private::asynk_strim::try_stream_fn),
                quote!(::core::result::Result<#yielder_item_ty, #error_ty>),
            )
        }
    };

    Ok(quote! {
        #(#attrs)*
        #vis #unsafety #abi #fn_token #ident #generics(#(#arguments),*)
            -> impl #private::futures_core::Stream<Item = #item_ty> #(+ #lifetimes)*
        #where_clause
        {
            // After macro expansion the yielder no longer appears in the
            // public signature. Keep its exact type mentioned so imports used
            // only by the yielder type are still considered used.
            let _ = ::core::marker::PhantomData::<fn(#yielder_ty)>;
            #fn_path(move |#yielder_pat| async move {
                #body
            })
        }
    })
}

fn validate_signature(item: &ItemFn, kind: &StreamKind) -> syn::Result<()> {
    if item.sig.asyncness.is_none() {
        return Err(syn::Error::new(
            item.sig.fn_token.span,
            "stream attribute may only be used on async functions",
        ));
    }
    if let Some(constness) = &item.sig.constness {
        return Err(syn::Error::new(
            constness.span(),
            "stream functions may not be const",
        ));
    }
    if let Some(variadic) = &item.sig.variadic {
        return Err(syn::Error::new(
            variadic.span(),
            "stream functions may not be variadic",
        ));
    }
    for input in &item.sig.inputs {
        if matches!(input, FnArg::Receiver(_)) {
            return Err(syn::Error::new(
                input.span(),
                "methods with self receivers are not supported in v1",
            ));
        }
    }

    match kind {
        StreamKind::Stream => Ok(()),
        StreamKind::TryStream => Ok(()),
    }
}

fn extract_yielder(
    inputs: &mut Punctuated<FnArg, Token![,]>,
    kind: &StreamKind,
) -> syn::Result<YielderInfo> {
    let last = inputs.pop().ok_or_else(|| {
        syn::Error::new(
            Span::call_site(),
            "stream function must end with a yielder parameter",
        )
    })?;
    let pair = last.into_value();
    let FnArg::Typed(PatType { pat, ty, .. }) = pair else {
        return Err(syn::Error::new(
            pair.span(),
            "stream yielder must be a typed function parameter",
        ));
    };

    if !matches!(&*pat, Pat::Ident(_)) {
        return Err(syn::Error::new(
            pat.span(),
            "stream yielder parameter must be an identifier pattern",
        ));
    }

    let yielder = parse_yielder_type(&ty, kind)?;
    Ok(YielderInfo {
        pat: *pat,
        ty: *ty,
        item_ty: yielder.item_ty,
        error_ty: yielder.error_ty,
    })
}

fn parse_yielder_type(ty: &Type, kind: &StreamKind) -> syn::Result<YielderInfo> {
    let Type::Path(TypePath { path, .. }) = ty else {
        return Err(syn::Error::new(
            ty.span(),
            "last parameter must be Yielder<T> or TryYielder<T, E>",
        ));
    };
    let Some(segment) = path.segments.last() else {
        return Err(syn::Error::new(
            path.span(),
            "last parameter must be Yielder<T> or TryYielder<T, E>",
        ));
    };

    match kind {
        StreamKind::Stream if segment.ident != "Yielder" => {
            return Err(syn::Error::new(
                segment.ident.span(),
                "#[stream] requires the last parameter to be Yielder<T>",
            ));
        }
        StreamKind::TryStream if segment.ident != "TryYielder" => {
            return Err(syn::Error::new(
                segment.ident.span(),
                "#[try_stream] requires the last parameter to be TryYielder<T, E>",
            ));
        }
        _ => {}
    }

    let PathArguments::AngleBracketed(AngleBracketedGenericArguments { args, .. }) =
        &segment.arguments
    else {
        return Err(syn::Error::new(
            segment.arguments.span(),
            "yielder parameter must include type arguments",
        ));
    };

    match kind {
        StreamKind::Stream => {
            if args.len() != 1 {
                return Err(syn::Error::new(
                    args.span(),
                    "Yielder must have exactly one type argument",
                ));
            }
            let item_ty = generic_type_arg(args.first().unwrap())?;
            Ok(YielderInfo {
                pat: parse_quote!(__unused_yielder),
                ty: ty.clone(),
                item_ty,
                error_ty: None,
            })
        }
        StreamKind::TryStream => {
            if args.len() != 2 {
                return Err(syn::Error::new(
                    args.span(),
                    "TryYielder must have exactly two type arguments",
                ));
            }
            let mut iter = args.iter();
            let item_ty = generic_type_arg(iter.next().unwrap())?;
            let error_ty = generic_type_arg(iter.next().unwrap())?;
            Ok(YielderInfo {
                pat: parse_quote!(__unused_yielder),
                ty: ty.clone(),
                item_ty,
                error_ty: Some(error_ty),
            })
        }
    }
}

fn generic_type_arg(arg: &GenericArgument) -> syn::Result<Type> {
    match arg {
        GenericArgument::Type(ty) => Ok(ty.clone()),
        _ => Err(syn::Error::new(arg.span(), "expected a type argument")),
    }
}

fn validate_return_type(ret: &ReturnType, kind: &StreamKind) -> syn::Result<Option<Type>> {
    match kind {
        StreamKind::Stream => match ret {
            ReturnType::Default => Ok(None),
            ReturnType::Type(_, ty) if is_unit_type(ty) => Ok(None),
            ReturnType::Type(_, ty) => Err(syn::Error::new(
                ty.span(),
                "#[stream] functions must return ()",
            )),
        },
        StreamKind::TryStream => {
            let ReturnType::Type(_, ty) = ret else {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "#[try_stream] functions must declare a Result-like return type",
                ));
            };
            Ok(Some((**ty).clone()))
        }
    }
}

fn is_unit_type(ty: &Type) -> bool {
    matches!(ty, Type::Tuple(tuple) if tuple.elems.is_empty())
}

/// Preserve non-trivial public argument patterns without putting patterns in
/// the generated closure capture list.
///
/// `async fn f((a, b): Pair, y: Yielder<_>)` becomes public
/// `fn f(mut __arg0: Pair)`, then starts the async body with
/// `let (a, b) = __arg0;`.
fn expand_argument_patterns(inputs: Punctuated<FnArg, Token![,]>) -> (Vec<FnArg>, Vec<Stmt>) {
    let mut arguments = Vec::with_capacity(inputs.len());
    let mut statements = Vec::new();

    for (idx, argument) in inputs.into_iter().enumerate() {
        match argument {
            FnArg::Typed(PatType {
                attrs,
                pat,
                colon_token,
                ty,
            }) => {
                let captured_naturally = matches!(
                    &*pat,
                    Pat::Ident(PatIdent {
                        by_ref: None,
                        subpat: None,
                        ..
                    })
                );
                if captured_naturally {
                    arguments.push(FnArg::Typed(PatType {
                        attrs,
                        pat,
                        colon_token,
                        ty,
                    }));
                    continue;
                }

                let ident = format_ident!("__arg{idx}", span = Span::mixed_site());
                let pat_for_let = pat.clone();
                statements.push(parse_quote!(let #pat_for_let = #ident;));
                let temp_pat = Box::new(Pat::Ident(PatIdent {
                    attrs: Vec::new(),
                    by_ref: None,
                    mutability: Some(Token![mut](Span::mixed_site())),
                    ident,
                    subpat: None,
                }));
                arguments.push(FnArg::Typed(PatType {
                    attrs,
                    pat: temp_pat,
                    colon_token,
                    ty,
                }));
            }
            FnArg::Receiver(receiver) => arguments.push(FnArg::Receiver(receiver)),
        }
    }

    (arguments, statements)
}

fn facade_crate_path() -> TokenStream2 {
    match crate_name("asynk-strim-attr") {
        // The facade crate aliases itself as `asynk_strim_attr`, which also
        // keeps doctest wrappers working. Plain `crate::__private` is not
        // reliable there because the macro expands inside a generated crate.
        Ok(FoundCrate::Itself) => quote!(::asynk_strim_attr),
        Ok(FoundCrate::Name(name)) => {
            let ident = Ident::new(&name.replace('-', "_"), Span::call_site());
            quote!(::#ident)
        }
        Err(_) => quote!(::asynk_strim_attr),
    }
}

/// Replace omitted argument lifetimes (`&T`) and placeholder lifetimes (`'_`)
/// with generated named lifetimes.
///
/// This mirrors the strategy used by `futures-async-stream`: first make every
/// captured borrow visible in the function generics, then append those lifetimes
/// to the generated opaque stream type.
fn unelide_lifetimes(generics: &mut Generics, args: &mut Punctuated<FnArg, Token![,]>) {
    let mut visitor = UnelideLifetimes::new(generics);
    for arg in args.iter_mut() {
        visitor.visit_fn_arg_mut(arg);
    }
}

struct UnelideLifetimes<'a> {
    generics: &'a mut Punctuated<GenericParam, Token![,]>,
    lifetime_index: usize,
    lifetime_name: String,
    count: u32,
}

impl<'a> UnelideLifetimes<'a> {
    fn new(generics: &'a mut Generics) -> Self {
        let lifetime_index = generics.lifetimes().count();
        let lifetime_name = determine_lifetime_name(generics);
        Self {
            generics: &mut generics.params,
            lifetime_index,
            lifetime_name,
            count: 0,
        }
    }

    fn visit_opt_lifetime(&mut self, lifetime: &mut Option<Lifetime>) {
        match lifetime {
            None => *lifetime = Some(self.next_lifetime()),
            Some(lifetime) => self.visit_lifetime(lifetime),
        }
    }

    fn visit_lifetime(&mut self, lifetime: &mut Lifetime) {
        if lifetime.ident == "_" {
            *lifetime = self.next_lifetime();
        }
    }

    fn next_lifetime(&mut self) -> Lifetime {
        let lifetime_name = format!("{}{}", self.lifetime_name, self.count);
        let lifetime = Lifetime::new(&lifetime_name, Span::call_site());
        let idx = self.lifetime_index + self.count as usize;
        self.generics
            .insert(idx, LifetimeParam::new(lifetime.clone()).into());
        self.count += 1;
        lifetime
    }
}

impl VisitMut for UnelideLifetimes<'_> {
    fn visit_receiver_mut(&mut self, receiver: &mut Receiver) {
        if let Some((_, lifetime)) = &mut receiver.reference {
            self.visit_opt_lifetime(lifetime);
        } else {
            visit_mut::visit_type_mut(self, &mut receiver.ty);
        }
    }

    fn visit_type_reference_mut(&mut self, ty: &mut TypeReference) {
        self.visit_opt_lifetime(&mut ty.lifetime);
        visit_mut::visit_type_reference_mut(self, ty);
    }

    fn visit_generic_argument_mut(&mut self, arg: &mut GenericArgument) {
        if let GenericArgument::Lifetime(lifetime) = arg {
            self.visit_lifetime(lifetime);
        }
        visit_mut::visit_generic_argument_mut(self, arg);
    }
}

fn determine_lifetime_name(generics: &mut Generics) -> String {
    struct CollectLifetimes(Vec<String>);

    impl VisitMut for CollectLifetimes {
        fn visit_lifetime_param_mut(&mut self, def: &mut LifetimeParam) {
            self.0.push(def.lifetime.to_string());
        }
    }

    let mut lifetime_name = String::from("'_stream");
    let mut lifetimes = CollectLifetimes(Vec::new());
    lifetimes.visit_generics_mut(generics);

    while lifetimes
        .0
        .iter()
        .any(|name| name.starts_with(&lifetime_name))
    {
        lifetime_name.push('_');
    }
    lifetime_name
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::ToTokens as _;

    #[test]
    fn parses_try_yielder_type() {
        let ty: Type = syn::parse_quote!(TryYielder<u32, Error>);
        let yielder = parse_yielder_type(&ty, &StreamKind::TryStream).unwrap();
        assert_eq!(yielder.item_ty.to_token_stream().to_string(), "u32");
        assert_eq!(
            yielder.error_ty.unwrap().to_token_stream().to_string(),
            "Error"
        );
    }

    #[test]
    fn rejects_wrong_yielder_kind() {
        let ty: Type = syn::parse_quote!(TryYielder<u32, Error>);
        let Err(error) = parse_yielder_type(&ty, &StreamKind::Stream) else {
            panic!("expected wrong yielder kind to fail");
        };
        assert!(
            error
                .to_string()
                .contains("#[stream] requires the last parameter")
        );
    }

    #[test]
    fn unelides_nested_lifetimes() {
        let mut item: ItemFn = syn::parse_quote! {
            async fn refs(x: &str, y: Wrapper<'_, &str>, mut out: TryYielder<&str, ()>) -> Result<(), ()> {
                Ok(())
            }
        };
        unelide_lifetimes(&mut item.sig.generics, &mut item.sig.inputs);
        let lifetimes: Vec<_> = item
            .sig
            .generics
            .lifetimes()
            .map(|lt| lt.lifetime.to_string())
            .collect();
        assert_eq!(
            lifetimes,
            vec!["'_stream0", "'_stream1", "'_stream2", "'_stream3"]
        );
    }

    #[test]
    fn preserves_try_return_type_for_type_checking() {
        let ret: ReturnType = syn::parse_quote!(-> crate::Result<()>);
        let body_return_ty = validate_return_type(&ret, &StreamKind::TryStream)
            .unwrap()
            .unwrap();
        assert_eq!(
            body_return_ty.to_token_stream().to_string(),
            "crate :: Result < () >"
        );
    }
}
