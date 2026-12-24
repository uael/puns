//! Types that point at one another, each at the next one through a pointer and through a list. The
//! instances of a check grow with the number of types, not with the paths between them. With an
//! instance for each path, a check of these 12 types reaches the default `recursion_limit`.
//!
//! This file is not built under Miri, which runs the same paths in `aims.rs`.
#![cfg(not(miri))]

use core::num::NonZero;

#[path = "support/aims.rs"]
#[expect(dead_code, reason = "of the types of the tests, this one uses the pointer")]
mod aims;

use aims::Near;
use puns::Pun;

/// Declares a ring of types: each points at the next one, and the last at the first.
macro_rules! ring {
  ($First:ident $($Rest:ident)*) => { ring!(@ $First; $First $($Rest)*); };
  (@ $First:ident; $This:ident $Next:ident $($Rest:ident)*) => {
    ring!(= $This $Next);
    ring!(@ $First; $Next $($Rest)*);
  };
  (@ $First:ident; $Last:ident) => { ring!(= $Last $First); };
  (= $This:ident $Next:ident) => {
    #[derive(Pun)]
    #[repr(C)]
    struct $This {
      kind: Option<NonZero<u32>>,
      next: Option<Near<$Next>>,
      list: Option<Near<[$Next]>>,
    }
  };
}

ring!(A B C D E F G H I J K L);

/// The words of a value: its number, and its two offsets.
const WORDS: usize = 3;

/// A chain of `n` values from an `A` on, each found through a pointer, then through a list of one,
/// in turn, the last with the offset `end` to the next one.
fn chain(n: usize, end: i32) -> Vec<i32> {
  let mut words = vec![];
  for i in 0..n {
    let (next, list) = if i % 2 == 0 { (1, 0) } else { (0, 1) };
    let is_end = i + 1 == n;
    // The next value is after this one, a list after its length.
    words.extend([1, if is_end { end } else { next * 8 }, if is_end { 0 } else { list * 4 }]);
    if list == 1 && !is_end {
      words.push(1);
    }
  }
  words
}

#[test]
fn a_chain_through_a_ring_of_types_is_checked() {
  let check = |words: &[i32]| puns::from_head::<A>(puns::as_bytes(words)).map(|_| ());
  for n in [1, 2, 11, 12, 13, 24, 25, 1_000] {
    let words = chain(n, 0);
    assert_eq!(check(&words), Ok(()), "{n} values");
    // The last pointer, two words before the end, leads past the bytes.
    let at = 4 * (words.len() - WORDS + 1);
    assert_eq!(check(&chain(n, 8)), Err(puns::Error::Validity { at }), "{n} values");
  }
}

/// Declares structs that each hold two of the next one, and the last a `bool`.
macro_rules! twice {
  ($This:ident $Next:ident $($Rest:ident)*) => {
    #[derive(Pun)]
    #[repr(C)]
    struct $This($Next, $Next);
    twice!($Next $($Rest)*);
  };
  ($Last:ident) => {
    #[derive(Pun)]
    #[repr(transparent)]
    struct $Last(bool);
  };
}

twice!(H0 H1 H2 H3 H4 H5 H6 H7 H8 H9 H10 H11 H12 H13);

/// A pointer to 2^13 `bool`s, each at a place of its own in the types.
#[derive(Pun)]
#[repr(transparent)]
struct ToNested(Near<H0>);

/// With an instance for each place, a check of these structs has 2^14 of them.
#[test]
fn a_type_has_one_check_wherever_it_is_in_a_pointee() {
  let mut words = vec![0i32; 1 + (1 << 13) / 4];
  words[0] = 4;
  assert!(puns::from_head::<ToNested>(puns::as_bytes(&words[..])).is_ok());
  *words.last_mut().unwrap() = 2i32.to_be();
  let at = 4 * words.len() - 1;
  assert_eq!(
    puns::from_head::<ToNested>(puns::as_bytes(&words[..])).err(),
    Some(puns::Error::Validity { at })
  );
}
