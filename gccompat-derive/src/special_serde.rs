use proc_macro2::TokenStream;
use quote::quote;
use syn::{punctuated::Punctuated, *};

pub struct Target<'a> {
    ident: &'a Ident,
    generics: &'a Generics,
}

fn impl_for(t: Target) -> TokenStream {
    let name = t.ident;
    let g_serialize = generics_base(t.generics, None);
    let tg_serialize = generics_trim(&g_serialize);
    let des_lft: Lifetime = syn::parse2(quote! { 'de_from_derive }).expect("point A");
    let mut g_deserialize = generics_base(t.generics, Some(&des_lft));
    let tg_deserialize = generics_trim(&g_serialize);
    g_deserialize.params.insert(
        0,
        GenericParam::Lifetime(LifetimeDef {
            attrs: vec![],
            lifetime: des_lft.clone(),
            colon_token: None,
            bounds: Punctuated::new(),
        }),
    );

    quote! {
        impl #g_serialize ::serde::Serialize for #name #tg_serialize {
            fn serialize<Ser>(&self, serializer: Ser) -> ::std::prelude::v1::Result<Ser::Ok, Ser::Error>
            where
                Ser: serde::Serializer {
                ::libspecr::serialize_cached(serializer, self, Self::serialize)
            }
        }

        impl #g_deserialize serde::Deserialize<#des_lft> for #name #tg_deserialize {
            fn deserialize<Deser>(deserializer: Deser) -> ::std::prelude::v1::Result<Self, Deser::Error>
            where
                Deser: serde::Deserializer<#des_lft> {
                ::libspecr::deserialize_cached(deserializer, Self::deserialize)
            }
        }
    }
}

/// Generates `impl Serialize/Deserialize for _`-Item for a struct.
pub fn impl_for_struct(s: &ItemStruct) -> TokenStream {
    impl_for(Target {
        ident: &s.ident,
        generics: &s.generics,
    })
}

/// Generates `impl Serialize/Deserialize for _`-Item for an enum.
pub fn impl_for_enum(e: &ItemEnum) -> TokenStream {
    impl_for(Target {
        ident: &e.ident,
        generics: &e.generics,
    })
}

fn serde_bound(x: Option<&Lifetime>) -> TypeParamBound {
    match x {
        None => parse2(quote! { ::serde::Serialize }).unwrap(),
        Some(x) => parse2(quote! { ::serde::Deserialize< #x > }).unwrap(),
    }
}

// removes defaults from generics, and adds Serialize/Deserialize to the bounds.
// <T : Clone = ()> -> <T : Clone + Deserialize<'a>>
fn generics_base(g: &Generics, which: Option<&Lifetime>) -> Generics {
    let mut g = g.clone();
    g.params = g
        .params
        .iter()
        .map(|p| match p {
            GenericParam::Type(t) => {
                let mut t = t.clone();
                t.default = None;
                t.bounds.push(serde_bound(which));

                GenericParam::Type(t)
            }
            x => x.clone(),
        })
        .collect();

    g
}

// removes defaults and bounds from generics
// <T : Clone = ()> ==> <T>
fn generics_trim(g: &Generics) -> Generics {
    let mut g = g.clone();
    g.where_clause = None;
    g.params = g
        .params
        .iter()
        .map(|p| match p {
            GenericParam::Type(t) => {
                let mut t = t.clone();
                t.colon_token = None;
                t.bounds = Default::default();
                t.default = None;

                GenericParam::Type(t)
            }
            x => x.clone(),
        })
        .collect();

    g
}
