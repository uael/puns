//! What `puns` reads where `usize` has 16 bits. Rust has no `std` for such a target, so the tests
//! cannot run there. A build of this crate for one, such as `msp430-none-elf`, evaluates these reads
//! in `const`, with a `usize` of that target, and fails if one of them is wrong.

#![no_std]

use puns::{
  InPlace, Pun, Thin, from_head,
  num::{i32le, u16le},
};

#[path = "../../../puns/tests/support/wide_numbers.rs"]
mod wide_numbers;

/// A list behind its length, by its offset from the start of the struct.
#[derive(Pun)]
#[repr(C)]
struct List {
  #[pun(pointer(items: Thin<[u16le], u8>))]
  off: InPlace<i32le>,
}

const _: () = {
  wide_numbers::offsets_are_not_cut();
  wide_numbers::lengths_are_not_cut();
  wide_numbers::numbers_of_rules_are_not_cut();
  // The length at 5, then two elements.
  let Ok((list, _)) = from_head::<List>(&[5, 0, 0, 0, 9, 2, 1, 0, 2, 0]) else { panic!("a list") };
  let items = list.items();
  assert!(items.len() == 2 && items[0].get() == 1 && items[1].get() == 2);
};
