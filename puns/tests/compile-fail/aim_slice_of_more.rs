//! The eager aims of an array prove those of a slice of its elements, but not of a longer slice.
#[allow(dead_code)]
#[path = "../support/aims.rs"]
mod aims;

use aims::Near;
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
struct TwoAndMore {
  two: [Near<u32>; 2],
  more: u32,
}

fn main() {
  let bytes = puns::as_bytes(&[12u32, 8, 0, 7]);
  let two: &TwoAndMore = puns::from_head(bytes).unwrap().0;
  let _: &[Near<u32>] = puns::pun_ref(two);
}
