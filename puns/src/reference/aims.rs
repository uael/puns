// The chapter is docs/aims.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`aim_mut`]: aim_mut
//! [`AIM_PARTS`]: AIM_PARTS
//! [`AimOf`]: AimOf
//! [`Error::Limit`]: Error::Limit
//! [`Error::Validity`]: Error::Validity
//! [`from_bytes`]: from_bytes
//! [`from_bytes_mut`]: from_bytes_mut
//! [`from_head`]: from_head
//! [`from_tail`]: from_tail
//! [`InPlace`]: InPlace
//! [`Pointee`]: trait@Pointee
//! [`Thin`]: Thin
//! [layouts#the-same-type]: super::layouts#the-same-type
//! [macro@Pun#aims]: macro@Pun#aims
//! [macro@Pun#regions]: macro@Pun#regions
//! [rules]: super::rules
//! [rust_version_and_targets#limits-of-rust]: super::rust_version_and_targets#limits-of-rust
//! [soundness#eager-aims]: super::soundness#eager-aims
//! [trait-pun]: trait@Pun
#![doc = include_str!("../../docs/aims.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
