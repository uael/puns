//! An eager aim is proven by the same aim at the same place of the source, of a pointee of the same
//! type: a `u128lec<V>` of another `V` is another type, whatever bits of `V` differ. Were `0` and
//! `1 << 64` one type, `pun_ref` would return a `u128lec<{ 1 << 64 }>` of the bytes of 0, which `pun`
//! makes a `NonZero<u128>`.
use puns::{InPlace, Pun, num::u128lec};

#[derive(Pun)]
#[repr(C)]
struct HoldsZero {
  #[pun(pointer(value: u128lec<0> = off))]
  off: InPlace<u8>,
}

#[derive(Pun)]
#[repr(C)]
struct HoldsHigh {
  #[pun(pointer(value: u128lec<{ 1 << 64 }> = off))]
  off: InPlace<u8>,
}

fn main() {
  let mut bytes = [0; 17];
  bytes[0] = 1;
  let (zero, _) = puns::from_head::<HoldsZero>(&bytes).unwrap();
  let _: &HoldsHigh = puns::pun_ref(zero);
}
