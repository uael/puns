//! A pointer is always eager, so `pointer(..)` takes neither `eager` nor `lazy`, before a name or
//! before a type, and its pointee has the metadata of a Rust pointer: `len = ..`, not a size.

use puns::{InPlace, Pun};

#[derive(Pun)]
#[repr(C)]
struct Lazy {
  #[pun(pointer(lazy next: u8 = at as u128))]
  at: u8,
}

#[derive(Pun)]
#[repr(C)]
struct Eager {
  #[pun(pointer(eager [u8] = at as u128, len = 1))]
  at: InPlace<u8>,
}

#[derive(Pun)]
#[repr(C)]
struct Bytes {
  #[pun(pointer([u8] = at as u128, size = ..))]
  at: InPlace<u8>,
}

fn main() {}
