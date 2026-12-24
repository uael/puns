use puns::{InPlace, Pun, from_bytes, from_head};

/// Which byte is `low` depends on the order that the compiler gives to the fields.
#[derive(Pun)]
#[pun(assert(low < high))]
struct Range {
  low: u8,
  high: u8,
}

#[derive(Pun)]
#[repr(C)]
struct One {
  range: Range,
}

#[derive(Pun)]
#[repr(C)]
struct To {
  #[pun(pointer(u8 = off))]
  off: InPlace<u8>,
}

/// Which pointee is first depends on it too.
#[derive(Pun)]
struct Two {
  x: To,
  y: To,
}

fn main() {
  let _: Result<&One, _> = from_bytes(&[1, 2]);
  let _: Result<&[Range], _> = from_bytes(&[1, 2]);
  let _: Result<(&Two, _), _> = from_head(&[2, 2, 7, 8]);
}
