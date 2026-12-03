// The chapter is docs/rust_version_and_targets.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`TransmuteFrom`]: trait@core::mem::TransmuteFrom
//! [`ptr::metadata`]: core::ptr::metadata
//! [offset_of]: macro@core::mem::offset_of
//! [`size_of_val_raw`]: core::mem::size_of_val_raw
//! [`align_of_val_raw`]: core::mem::align_of_val_raw
//! [`layout::Crc`]: layout::Crc
//! [soundness#what-the-derive-trusts]: super::soundness#what-the-derive-trusts
//! [testing#miri]: super::testing#miri
//! [`Error`]: Error
//! [`from_bytes`]: from_bytes
//! [`num`]: num
//! [how_puns_decides#bounds-of-the-analysis]: super::how_puns_decides#bounds-of-the-analysis
//! [layouts#the-same-type]: super::layouts#the-same-type
//! [macro@Pun#enums-with-fields]: macro@Pun#enums-with-fields
//! [macro@Pun#get]: macro@Pun#get
//! [rules]: super::rules
#![doc = include_str!("../../docs/rust_version_and_targets.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
