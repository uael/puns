//! The length at the end of the `M` of a `Thin<T, M>` may have fields of no byte after it.
use core::marker::PhantomData;

use puns::{InPlace, Pun, Thin};

#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct Length {
  bytes: u8,
  _unit: PhantomData<u16>,
}

#[derive(Pun)]
#[repr(C)]
struct Title {
  #[pun(pointer(text: Thin<str, Length> = off))]
  off: InPlace<u8>,
}

fn main() {
  let (title, _) = puns::from_head::<Title>(&[1, 2, b'h', b'i']).unwrap();
  assert_eq!(title.text(), "hi");
}
