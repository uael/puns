//! A byte of a union: which of its fields the bytes hold depends on the other byte too.
use core::mem::MaybeUninit;

#[derive(puns::Pun, Clone, Copy)]
#[repr(C)]
union Word {
  whole: u16,
  bytes: [u8; 2],
}

fn main() {
  let _ = puns::head_mut::<Word, MaybeUninit<u8>>(&mut Word { whole: 1 });
}
