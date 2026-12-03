// The chapter is docs/testing.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [aims]: super::aims
//! [layouts]: super::layouts
//! [layouts#what-puns-assumes]: super::layouts#what-puns-assumes
//! [soundness]: super::soundness
//! [soundness#errors-of-const-evaluation]: super::soundness#errors-of-const-evaluation
//! [soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: super::soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
//! [soundness#the-tag-of-an-enum-of-the-rust-representation]: super::soundness#the-tag-of-an-enum-of-the-rust-representation
//! [soundness#what-the-derive-trusts]: super::soundness#what-the-derive-trusts
#![doc = include_str!("../../docs/testing.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
