// The chapter is docs/how_puns_decides.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`Error`]: Error
//! [`num`]: num
//! [`pun_ref`]: pun_ref
//! [`try_pun_ref`]: try_pun_ref
//! [core::mem::transmute]: core::mem::transmute
//! [crate]: crate
//! [num::u16bec]: num::u16bec
//! [num::u8in]: num::u8in
//! [properly aligned]: core::ptr#alignment
//! [aims]: super::aims
//! [aims#regions]: super::aims#regions
//! [api#compile-time-errors]: super::api#compile-time-errors
//! [layouts]: super::layouts
//! [layouts#padding-and-extent]: super::layouts#padding-and-extent
//! [layouts#unions]: super::layouts#unions
//! [not_yet]: super::not_yet
//! [rules]: super::rules
//! [rules#limits-of-the-evaluator]: super::rules#limits-of-the-evaluator
//! [rules#walks]: super::rules#walks
//! [rust_version_and_targets#limits-of-rust]: super::rust_version_and_targets#limits-of-rust
//! [soundness#eager-aims]: super::soundness#eager-aims
//! [soundness#what-deriving-pun-means]: super::soundness#what-deriving-pun-means
//! [macro@Pun#get]: macro@Pun#get
#![doc = include_str!("../../docs/how_puns_decides.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
