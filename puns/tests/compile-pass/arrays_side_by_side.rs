//! A struct is read as a text whatever the number of arrays that stand side by side in it.
use puns::{Pun, num::u8in};

type Two = [u8in<0, 0x7f>; 2];

#[derive(Pun)]
#[repr(C)]
struct Four(Two, Two, Two, Two);

#[derive(Pun)]
#[repr(C)]
struct Forty(Four, Four, Four, Four, Four, Four, Four, Four, Four, Four);

fn main() {
  let columns: &Forty = puns::from_bytes(&[b'a'; 80]).unwrap();
  let text: &str = puns::pun_ref(columns);
  assert_eq!(text, "a".repeat(80));
}
