// The chapter is docs/layouts.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`size_of_val`]: core::mem::size_of_val
//! [`mem::discriminant`]: core::mem::discriminant
//! [`transmute`]: core::mem::transmute
//! [offset_of layout]: macro@core::mem::offset_of#layout-is-subject-to-change
//! [`as_bytes`]: as_bytes
//! [`Dfa`]: layout::Dfa
//! [`from_head`]: from_head
//! [`head_mut`]: head_mut
//! [`layout::UNSTABLE`]: layout::UNSTABLE
//! [`num`]: num
//! [`Pun`]: trait@Pun
//! [`Scalar`]: trait@Scalar
//! [`Spec`]: layout::Spec
//! [`Spec::maybe_uninit`]: layout::Spec::maybe_uninit
//! [`Spec::stored_as`]: layout::Spec::stored_as
//! [`tail_mut`]: tail_mut
//! [`u8in`]: num::u8in
//! [aims#checking-an-aim]: super::aims#checking-an-aim
//! [api#initialized-bytes]: super::api#initialized-bytes
//! [how_puns_decides#proven-checked-and-refused]: super::how_puns_decides#proven-checked-and-refused
//! [macro@Pun#compile-time-errors]: macro@Pun#compile-time-errors
//! [how_puns_decides#the-analysis]: super::how_puns_decides#the-analysis
//! [rules]: super::rules
//! [soundness#how-rustc-places-fields]: super::soundness#how-rustc-places-fields
//! [soundness#the-padding-of-a-new-value]: super::soundness#the-padding-of-a-new-value
//! [soundness#the-tag-of-a-reprc-enum]: super::soundness#the-tag-of-a-reprc-enum
//! [soundness#what-deriving-pun-means]: super::soundness#what-deriving-pun-means
//! [soundness#what-rust-documents]: super::soundness#what-rust-documents
//! [soundness#what-the-derive-trusts]: super::soundness#what-the-derive-trusts
#![doc = include_str!("../../docs/layouts.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
