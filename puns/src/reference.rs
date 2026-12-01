//! The chapters of the reference, the files of `docs/` in the repository, in reading order:
//!
//! 1. [How `puns` decides](how_puns_decides)
//! 2. [The API](api)
//! 3. [In practice](in_practice)
//! 4. [Compile-time errors](errors)
//! 5. [Unspecified layouts and the `unstable` feature](layouts)
//! 6. [The language of rules](rules)
//! 7. [Aims](aims)
//! 8. [Limits, and what is not done yet](limits)
//! 9. [Measured performance](performance)
//! 10. [Soundness](soundness)
//! 11. [Testing](testing)
//! 12. [What the derive trusts](trust)
//! 13. [What `puns` relies on](what_puns_relies_on)
//! 14. [Rust version and targets](rust_version_and_targets)

pub mod aims;
pub mod api;
pub mod errors;
pub mod how_puns_decides;
pub mod in_practice;
pub mod layouts;
pub mod limits;
pub mod performance;
pub mod rules;
pub mod rust_version_and_targets;
pub mod soundness;
pub mod testing;
pub mod trust;
pub mod what_puns_relies_on;

// The items of the crate, which the links of this chapter name. Only rustdoc reads them.
#[cfg(doc)]
use crate::*;
