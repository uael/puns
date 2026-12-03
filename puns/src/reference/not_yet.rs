// The chapter is docs/not_yet.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [`Atomic`]: core::sync::atomic::Atomic
//! [`UnsafeCell`]: core::cell::UnsafeCell#memory-layout
//! [`from_head`]: from_head
//! [`from_tail`]: from_tail
//! [`head`]: head
//! [`num`]: num
//! [`Pun`]: trait@Pun
//! [`pun_ref`]: pun_ref
//! [`tail`]: tail
//! [api#writes-leave-a-valid-source]: super::api#writes-leave-a-valid-source
//! [how_puns_decides#proven-checked-and-refused]: super::how_puns_decides#proven-checked-and-refused
//! [layouts#padding-and-extent]: super::layouts#padding-and-extent
//! [layouts#what-puns-assumes]: super::layouts#what-puns-assumes
//! [macro@Pun#views]: macro@Pun#views
//! [rules#fields-in-a-rule]: super::rules#fields-in-a-rule
//! [rules#functions]: super::rules#functions
//! [rules#walks]: super::rules#walks
#![doc = include_str!("../../docs/not_yet.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
