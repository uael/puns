// The chapter is docs/performance.md, read on GitHub as well. Rustdoc keeps the first
// definition of a link, so these, before it, make its links to items and chapters intra-doc.
//! [how_puns_decides#proven-checked-and-refused]: super::how_puns_decides#proven-checked-and-refused
//! [how_puns_decides#bounds-of-the-analysis]: super::how_puns_decides#bounds-of-the-analysis
//! [walks]: super::rules#walks
#![doc = include_str!("../../docs/performance.md")]

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
