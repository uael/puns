// The chapter is docs/layouts.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`as_bytes`]: as_bytes
//! [`Dfa`]: layout::Dfa
//! [`from_head`]: from_head
//! [`head_mut`]: head_mut
//! [`layout::UNSTABLE`]: layout::UNSTABLE
//! [`num`]: num
//! [`Pun`]: trait@Pun
//! [`pun_mut`]: pun_mut
//! [`Scalar`]: trait@Scalar
//! [`Spec`]: layout::Spec
//! [`Spec::maybe_uninit`]: layout::Spec::maybe_uninit
//! [`Spec::stored_as`]: layout::Spec::stored_as
//! [`tail_mut`]: tail_mut
//! [`u8in`]: num::u8in
//! [aims#checking-an-aim]: super::aims#checking-an-aim
//! [api#initialized-bytes]: super::api#initialized-bytes
//! [how_puns_decides#parts-that-share-a-check]: super::how_puns_decides#parts-that-share-a-check
//! [how_puns_decides#requirements]: super::how_puns_decides#requirements
//! [how_puns_decides#the-analysis]: super::how_puns_decides#the-analysis
//! [macro@Pun#compile-time-errors]: macro@Pun#compile-time-errors
//! [rules]: super::rules
//! [rules#reading-the-bytes-of-the-value]: super::rules#reading-the-bytes-of-the-value
//! [soundness#how-rustc-places-fields]: super::soundness#how-rustc-places-fields
//! [soundness#the-tag-of-a-reprc-enum]: super::soundness#the-tag-of-a-reprc-enum
//! [soundness#the-tag-of-an-enum-of-the-rust-representation]: super::soundness#the-tag-of-an-enum-of-the-rust-representation
//! [soundness#what-deriving-pun-means]: super::soundness#what-deriving-pun-means
//! [soundness#what-rust-documents]: super::soundness#what-rust-documents
//! [soundness#what-the-derive-trusts]: super::soundness#what-the-derive-trusts
#![doc = include_str!("../../docs/layouts.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
