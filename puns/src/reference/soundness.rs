// The chapter is docs/soundness.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [valid]: super::how_puns_decides#what-is-a-valid-value
//! [rule]: super::rules
//! [requirements]: super::how_puns_decides#requirements
//! [pair]: super::how_puns_decides#why-the-pair-decides
//! [aims]: super::aims
//! [aims#checking-an-aim]: super::aims#checking-an-aim
//! [api#bytes-for-a-pointee]: super::api#bytes-for-a-pointee
//! [api#in-a-constant]: super::api#in-a-constant
//! [api#no-eager-aim]: super::api#no-eager-aim
//! [how_puns_decides#bounds-of-the-analysis]: super::how_puns_decides#bounds-of-the-analysis
//! [kinds]: super::how_puns_decides#proven-checked-and-refused
//! [layouts#enums-and-their-tags]: super::layouts#enums-and-their-tags
//! [layouts#how-the-derive-names-a-type]: super::layouts#how-the-derive-names-a-type
//! [layouts#layout-independence]: super::layouts#layout-independence
//! [layouts#maybeuninit-and-phantomdata]: super::layouts#maybeuninit-and-phantomdata
//! [layouts#unions]: super::layouts#unions
//! [layouts#what-puns-assumes]: super::layouts#what-puns-assumes
//! [testing]: super::testing
//! [testing#compile-fail-tests]: super::testing#compile-fail-tests
//! [testing#miri]: super::testing#miri
//! [testing#the-derive-against-other-paths-and-rewritten-items]: super::testing#the-derive-against-other-paths-and-rewritten-items
//! [testing#the-model-check]: super::testing#the-model-check
//! [testing#the-record-of-verdicts]: super::testing#the-record-of-verdicts
//! [`aim_mut`]: aim_mut
//! [`InPlace`]: InPlace
//! [in-place-unsafe]: InPlace#values-made-by-unsafe-code
//! [`Pun`]: trait@Pun
//! [`zeroed`]: zeroed
//! [sample]: macro@Pun#enums-with-fields
//! [`core`]: core
//! [transmute]: core::mem::transmute#transmutation-between-pointers-and-integers
//! [nonzero layout]: core::num::NonZero#layout-1
//! [option representation]: core::option#representation
//! [result representation]: core::result#representation
//! [`ManuallyDrop`]: core::mem::ManuallyDrop
//! [maybe-uninit layout]: core::mem::MaybeUninit#layout-1
//! [maybe-uninit validity]: core::mem::MaybeUninit#validity
//! [phantom layout]: core::marker::PhantomData#layout-1
//! [`Discriminant`]: core::mem::Discriminant
#![doc = include_str!("../../docs/soundness.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
