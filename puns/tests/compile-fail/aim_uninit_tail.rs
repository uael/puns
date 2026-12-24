//! The check of an eager aim reads its target in the bytes of the source, which must all be
//! initialized, those of an unsized tail included: `aim_padded_source.rs` has a source with padding.
use core::mem::MaybeUninit;

use puns::{InPlace, Pun};

#[derive(Pun)]
#[repr(C)]
struct Source<T: ?Sized> {
  offset: u32,
  tail: T,
}

#[derive(Pun)]
#[repr(C)]
struct Target {
  #[pun(pointer(shared on: bool))]
  offset: InPlace<u32>,
  tail: [MaybeUninit<u8>],
}

fn main() {
  let source = Source { offset: 4, tail: [MaybeUninit::<u8>::uninit(); 4] };
  let source: &Source<[MaybeUninit<u8>]> = &source;
  let _ = puns::try_pun_ref::<Source<[MaybeUninit<u8>]>, Target>(source);
}
