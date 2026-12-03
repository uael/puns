// The chapter is docs/aims.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`AIM_PARTS`]: AIM_PARTS
//! [`AimOf`]: AimOf
//! [`aim_mut`]: aim_mut
//! [`Error::Limit`]: Error::Limit
//! [`Error::Validity`]: Error::Validity
//! [`from_bytes`]: from_bytes
//! [`from_head`]: from_head
//! [`from_tail`]: from_tail
//! [`InPlace`]: InPlace
//! [`layout::Check`]: layout::Check
//! [`layout::Extent`]: layout::Extent
//! [`layout::Start`]: layout::Start
//! [`Pointee`]: trait@Pointee
//! [trait-pun]: trait@Pun
//! [`Thin`]: Thin
//! [layouts#the-same-type]: super::layouts#the-same-type
//! [macro@Pun#aims]: macro@Pun#aims
//! [macro@Pun#regions]: macro@Pun#regions
//! [rules]: super::rules
//! [soundness#eager-aims]: super::soundness#eager-aims
//! [soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: super::soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
#![doc = include_str!("../../docs/aims.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
