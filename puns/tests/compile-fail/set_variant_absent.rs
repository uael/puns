//! A tag is written for a variant that the type has, of an enum.
use core::mem::MaybeUninit;

fn main() {
  let mut value = MaybeUninit::<Option<bool>>::uninit();
  // SAFETY: `value` is valid for writes of its size.
  unsafe { puns::set_variant::<_, 2>(value.as_mut_ptr()) };
  let mut value = MaybeUninit::<u32>::uninit();
  // SAFETY: As above.
  unsafe { puns::set_variant::<_, 0>(value.as_mut_ptr()) };
}
