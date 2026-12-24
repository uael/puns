//! The niche of an `Option` is found wherever `rustc` puts it: after any number of scalars that
//! have a smaller one, in a field that `valid(..)` restricts, and in an enum of one variant.
use core::{convert::Infallible, num::NonZero};

use puns::Pun;

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
struct Flags(bool, bool, bool, bool);

/// The niche is in the 17th scalar.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
struct Late(Flags, Flags, Flags, Flags, char);

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
struct Digit(#[pun(valid(1..=5))] NonZero<u8>);

fn main() {
  let late = |bytes: [u8; 20]| puns::try_pun::<_, Option<Late>>(bytes);
  let no = Flags(false, false, false, false);
  let mut bytes = [0; 20];
  assert_eq!(late(bytes), Ok(Some(Late(no, no, no, no, '\0'))));
  bytes[16..].copy_from_slice(&0x11_0000u32.to_ne_bytes());
  assert_eq!(late(bytes), Ok(None));

  let digit = |byte: u8| puns::try_pun::<_, Option<Digit>>(byte);
  assert_eq!(digit(0), Ok(None));
  assert_eq!(digit(3), Ok(Some(Digit(NonZero::new(3).unwrap()))));
  assert!(digit(6).is_err());

  let one = |byte: u8| puns::try_pun::<_, Option<Result<bool, Infallible>>>(byte);
  assert_eq!([one(0), one(1), one(2)], [Ok(Some(Ok(false))), Ok(Some(Ok(true))), Ok(None)]);
  assert!(one(3).is_err());
}
