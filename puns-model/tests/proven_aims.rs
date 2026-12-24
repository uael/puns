//! The model check of what proves the eager aims of a value. The types have two bytes and up to two
//! aims: of the same byte or not, in either order, in one struct or nested, shared or not. For each
//! pair of them:
//!
//! - Where `pun_ref` compiles, the check of the target accepts each value of the source.
//! - A view of the two finds the variant that `from_head` accepts first.
//!
//! This file is not built under Miri: it checks verdicts, and the tests of `puns` on aims
//! (`puns/tests/aims.rs`) reach the unsafe paths under Miri.
#![cfg(not(miri))]
// Not for Miri: verdicts, whose unsafe paths `puns/tests/aims.rs` reaches.

use puns::{InPlace, Pun, hook};

#[derive(Pun)]
#[repr(C)]
struct Plain(u8, u8);

#[derive(Pun)]
#[repr(C)]
struct First {
  #[pun(pointer(a: u8 = off1))]
  off1: InPlace<u8>,
  off2: u8,
}

#[derive(Pun)]
#[repr(C)]
struct Second {
  off1: u8,
  #[pun(pointer(b: u8 = off2))]
  off2: InPlace<u8>,
}

#[derive(Pun)]
#[repr(C)]
struct Ab {
  #[pun(pointer(a: u8 = off1))]
  off1: InPlace<u8>,
  #[pun(pointer(b: u8 = off2))]
  off2: InPlace<u8>,
}

/// The aims of `Ab` in the other order.
#[derive(Pun)]
#[repr(C)]
struct Ba {
  #[pun(pointer(b: u8 = off2))]
  off1: InPlace<u8>,
  #[pun(pointer(a: u8 = off1))]
  off2: InPlace<u8>,
}

/// Two aims at one byte, which no value has.
#[derive(Pun)]
#[repr(C)]
struct Twice {
  #[pun(pointer(a: u8 = off1))]
  off1: InPlace<u8>,
  #[pun(pointer(b: u8 = off1))]
  off2: InPlace<u8>,
}

/// `Ab` with a first aim that may lead anywhere.
#[derive(Pun)]
#[repr(C)]
struct Lent {
  #[pun(pointer(shared a: u8 = off1))]
  off1: InPlace<u8>,
  #[pun(pointer(b: u8 = off2))]
  off2: InPlace<u8>,
}

/// An aim at the second byte, around those of its field.
#[derive(Pun)]
#[repr(C)]
struct Around<T: Pun> {
  #[pun(pointer(b: u8 = le(1, 1)))]
  at: InPlace<()>,
  inner: T,
}

type AroundFirst = Around<First>;
type AroundSecond = Around<Second>;

/// A byte at its distance from here.
#[derive(Pun)]
#[repr(C)]
struct To {
  #[pun(pointer(u8 = off))]
  off: InPlace<u8>,
}

#[derive(Pun)]
#[repr(C)]
struct Parts<A: Pun, B: Pun>(A, B);

type Both = Parts<To, To>;
type ToFirst = Parts<To, u8>;

/// The bytes of a value of each type, then those that its aims may lead to.
fn images() -> impl Iterator<Item = [u8; 5]> {
  (0..36).map(|index| [index % 6, index / 6, 7, 8, 9])
}

/// Returns whether `pun_ref` from `S` to `D` compiles, and fails if the check of `D` refuses a value
/// of `S` then.
fn proven<S: Pun, D: Pun>(names: &str) -> bool {
  let proven = const { hook::verdict::<S, D>().pun_ref };
  for bytes in images().filter(|bytes| proven && puns::from_head::<S>(bytes).is_ok()) {
    assert!(puns::from_head::<D>(&bytes).is_ok(), "{names} is proven, but not of {bytes:?}");
  }
  proven
}

/// Checks a pair of types, and gives whether the first proves the second.
macro_rules! pair {
  ($source:ident $target:ident) => {{
    #[derive(Pun)]
    enum View<'a> {
      One(&'a $source),
      Two(&'a $target),
    }
    let names = concat!(stringify!($source), " to ", stringify!($target));
    for bytes in images() {
      let got = match View::from_head(&bytes) {
        Ok((View::One($source { .. }), _)) => Some(1),
        Ok((View::Two($target { .. }), _)) => Some(2),
        Err(_) => None,
      };
      let one = puns::from_head::<$source>(&bytes).is_ok().then_some(1);
      let two = puns::from_head::<$target>(&bytes).is_ok().then_some(2);
      assert_eq!(got, one.or(two), "a view of {names}, of {bytes:?}");
    }
    proven::<$source, $target>(names)
  }};
}

/// Checks each type of the first list with each of the second.
macro_rules! pairs {
  ([$($source:ident)*] $targets:tt) => {
    [$(pairs!($source $targets)),*]
  };
  ($source:ident [$($target:ident)*]) => {
    [$(pair!($source $target)),*]
  };
}

#[test]
fn a_proof_keeps_the_pointees_of_a_value_apart_and_in_order() {
  let proven = pairs!(
    [Plain First Second Ab Ba Twice Lent AroundFirst AroundSecond Both ToFirst]
    [Plain First Second Ab Ba Twice Lent AroundFirst AroundSecond Both ToFirst]
  );
  for (index, row) in proven.iter().enumerate() {
    assert!(row[index], "the type {index} does not prove itself: {proven:?}");
  }
}

/// A check claims in the order of the declaration, and `rustc` puts the wider field first.
#[cfg(feature = "unstable")]
#[test]
fn a_proof_keeps_the_order_of_the_claims_where_rustc_moves_a_field() {
  #[derive(Pun)]
  #[repr(C)]
  struct Wide {
    #[pun(pointer(u8 = off))]
    off: InPlace<u32>,
  }

  #[derive(Pun)]
  struct Moved {
    first: To,
    second: Wide,
  }

  #[derive(Pun)]
  #[repr(C)]
  struct Kept {
    second: Wide,
    first: To,
  }

  assert!(!hook::verdict::<Moved, Kept>().pun_ref);
  assert!(hook::verdict::<Moved, Moved>().pun_ref);
  assert!(hook::verdict::<Kept, Kept>().pun_ref);
}
