// The chapter is docs/how_puns_decides.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`Error`]: Error
//! [`num`]: num
//! [`pun_ref`]: pun_ref
//! [`try_pun_ref`]: try_pun_ref
//! [aims]: super::aims
//! [aims#checking-an-aim]: super::aims#checking-an-aim
//! [aims#regions]: super::aims#regions
//! [api#compile-time-errors]: super::api#compile-time-errors
//! [crate]: crate
//! [layouts]: super::layouts
//! [layouts#padding-and-extent]: super::layouts#padding-and-extent
//! [layouts#patterns]: super::layouts#patterns
//! [layouts#unions]: super::layouts#unions
//! [macro@Pun#get]: macro@Pun#get
//! [not_yet]: super::not_yet
//! [num::u16bec]: num::u16bec
//! [num::u8in]: num::u8in
//! [rules]: super::rules
//! [rules#limits-of-the-evaluator]: super::rules#limits-of-the-evaluator
//! [rules#walks]: super::rules#walks
//! [rust_version_and_targets#limits-of-rust]: super::rust_version_and_targets#limits-of-rust
//! [soundness#eager-aims]: super::soundness#eager-aims
//! [soundness#what-deriving-pun-means]: super::soundness#what-deriving-pun-means
#![doc = include_str!("../../docs/how_puns_decides.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
