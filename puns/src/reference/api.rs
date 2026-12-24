// The chapter is docs/api.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`aim_mut`]: aim_mut
//! [`as_bytes`]: as_bytes
//! [`from_bytes_mut`]: from_bytes_mut
//! [`from_bytes`]: from_bytes
//! [`from_head_mut`]: from_head_mut
//! [`from_head`]: from_head
//! [`from_tail_mut`]: from_tail_mut
//! [`from_tail`]: from_tail
//! [`head_mut`]: head_mut
//! [`head_ref`]: head_ref
//! [`head`]: head
//! [`num::u32le`]: num::u32le
//! [`pun_mut`]: pun_mut
//! [`pun_ref`]: pun_ref
//! [`pun`]: pun
//! [`tail_mut`]: tail_mut
//! [`tail_ref`]: tail_ref
//! [`tail`]: tail
//! [`try_pun_mut`]: try_pun_mut
//! [`try_pun_ref`]: try_pun_ref
//! [`try_pun`]: try_pun
//! [macro@Pun#compile-time-errors]: macro@Pun#compile-time-errors
//! [macro@Pun#views]: macro@Pun#views
//! [aims]: super::aims
//! [aims#bounds-of-a-check]: super::aims#bounds-of-a-check
//! [aims#reading-a-pointee]: super::aims#reading-a-pointee
//! [crate#going-further]: crate#going-further
//! [how_puns_decides#proven-checked-and-refused]: super::how_puns_decides#proven-checked-and-refused
//! [how_puns_decides#requirements]: super::how_puns_decides#requirements
//! [how_puns_decides#the-analysis]: super::how_puns_decides#the-analysis
//! [how_puns_decides#what-is-a-valid-value]: super::how_puns_decides#what-is-a-valid-value
//! [how_puns_decides#why-the-pair-decides]: super::how_puns_decides#why-the-pair-decides
//! [layouts#layout-independence]: super::layouts#layout-independence
//! [layouts#padding-and-extent]: super::layouts#padding-and-extent
//! [layouts#the-same-type]: super::layouts#the-same-type
//! [layouts#uninhabited-types]: super::layouts#uninhabited-types
//! [not_yet]: super::not_yet
//! [rust_version_and_targets#limits-of-rust]: super::rust_version_and_targets#limits-of-rust
//! [rust_version_and_targets#minimum-rust-version]: super::rust_version_and_targets#minimum-rust-version
//! [soundness#eager-aims]: super::soundness#eager-aims
//! [soundness#the-address-read-as-an-integer]: super::soundness#the-address-read-as-an-integer
#![doc = include_str!("../../docs/api.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
