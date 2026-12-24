use puns::{InPlace, Pun, pun_ref};

#[derive(Pun)]
#[repr(C)]
struct Once {
  #[pun(pointer(a: u8 = off1))]
  off1: InPlace<u8>,
  off2: u8,
}

/// Two aims that lead to one byte.
#[derive(Pun)]
#[repr(C)]
struct Twice {
  #[pun(pointer(a: u8 = off1))]
  off1: InPlace<u8>,
  #[pun(pointer(b: u8 = off1))]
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

#[derive(Pun)]
#[repr(C)]
struct Inner {
  #[pun(pointer(a: u8 = le(0, 1)))]
  off: InPlace<u8>,
}

/// An aim of its own around the one of its field, which lead to one byte.
#[derive(Pun)]
#[repr(C)]
struct Outer {
  #[pun(pointer(b: u8 = le(0, 1)))]
  at: InPlace<()>,
  inner: Inner,
}

/// An aim that takes no byte.
#[derive(Pun)]
#[repr(C)]
struct Zero {
  #[pun(pointer(a: u8 = 1))]
  at: InPlace<()>,
}

#[derive(Pun)]
#[repr(C)]
struct Zeros(Zero, Zero);

// The pointees of a value are in the order of its aims and share no byte. The source has each of
// these aims, but not the pointees in that order.
fn main() {
  let _: fn(&Once) -> &Twice = pun_ref;
  let _: fn(&Ab) -> &Ba = pun_ref;
  let _: fn(&Inner) -> &Outer = pun_ref;
  let _: fn(&Zero) -> &Zeros = pun_ref;
}
