//! A discriminant that a macro writes may name, where the derive evaluates it again, an item that
//! the derive declares there, though the derive sees no such name in the enum. Here `__PunTag` is
//! `Two` in the module, whose own `N` is 2, so `A` is 2 in the enum. The tag that the derive
//! declares there has only the `N` of the trait, 1. The tag of a sample of each variant must be the
//! one that the derive declares.
use puns::Pun;

struct Two;

impl Two {
  const N: u8 = 2;
}

trait Num {
  const N: u8 = 1;
}

impl<T> Num for T {}

#[allow(non_camel_case_types)]
type __PunTag = Two;

macro_rules! two {
  () => {
    <__PunTag>::N
  };
}

#[derive(Pun)]
#[repr(u8)]
#[allow(dead_code)]
enum F {
  A(bool) = two!(),
  B(u8),
}

fn main() {
  let _ = puns::try_pun_ref::<[u8; 2], F>(&[2, 7]);
}
