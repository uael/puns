//! A tag is written for a variant that a value can be, of an enum.
use core::{convert::Infallible, mem::MaybeUninit};

fn main() {
  let mut value = MaybeUninit::<Result<u32, Infallible>>::uninit();
  // SAFETY: `value` is valid for writes of its size.
  unsafe { puns::set_variant::<_, 1>(value.as_mut_ptr()) };
  let mut value = MaybeUninit::<Option<bool>>::uninit();
  // SAFETY: As above.
  unsafe { puns::set_variant::<_, 2>(value.as_mut_ptr()) };
  let mut value = MaybeUninit::<u32>::uninit();
  // SAFETY: As above.
  unsafe { puns::set_variant::<_, 0>(value.as_mut_ptr()) };
}
