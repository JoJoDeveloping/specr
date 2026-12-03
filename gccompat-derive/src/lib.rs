use proc_macro::TokenStream as TokenStream1;
use quote::ToTokens;
use syn::*;

mod gccompat;
mod special_serde;

#[proc_macro_derive(GcCompat)]
pub fn gccompat_derive(input: TokenStream1) -> TokenStream1 { 
    let i: syn::Item = parse(input).unwrap();
    match &i {
        Item::Struct(s) => gccompat::impl_for_struct(s).to_token_stream().into(),
        Item::Enum(e) => gccompat::impl_for_enum(e).to_token_stream().into(),
        _ => panic!("#[derive(GcCompat)] applied to invalid item!"),
    }
}

#[proc_macro_derive(SpecialSerde)]
pub fn special_serde_derive(input: TokenStream1) -> TokenStream1 { 
    let i: syn::Item = parse(input).unwrap();
    match &i {
        Item::Struct(s) => special_serde::impl_for_struct(s).into(),
        Item::Enum(e) => special_serde::impl_for_enum(e).into(),
        _ => panic!("#[derive(SpecialSerde)] applied to invalid item!"),
    }
}


