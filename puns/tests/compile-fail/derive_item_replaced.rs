//! An attribute below `#[derive(Pun)]` puts an item of another kind in place of the one that the
//! derive read, with the same names and types. A `Struct` made of its `byte` would give a `bool` of
//! 3, and so would `Union`, whose field of size 0 lets it take any byte. The derive matches each
//! item with a pattern that an item of the other kinds refuses, and does not compile.
use puns::Pun;

#[derive(Pun)]
#[rewrite::replace_with(
  #[derive(Clone, Copy)]
  #[repr(C)]
  union Struct {
    on: bool,
    byte: u8,
  }
)]
#[repr(C)]
struct Struct {
  on: bool,
}

#[derive(Pun)]
#[rewrite::replace_with(
  #[derive(Clone, Copy)]
  #[repr(C)]
  struct Union {
    unit: (),
    on: bool,
  }
)]
#[repr(C)]
union Union {
  unit: (),
  on: bool,
}

#[derive(Pun)]
#[rewrite::replace_with(
  #[derive(Clone, Copy)]
  #[repr(transparent)]
  struct Enum(u8);

  impl Enum {
    const OFF: Self = Self(0);
    const ON: Self = Self(1);
  }
)]
#[repr(u8)]
enum Enum {
  OFF = 0,
  ON = 1,
}

fn main() {
  let _ = puns::pun::<Struct, bool>(Struct { byte: 3 });
  let _ = puns::pun::<u8, Union>(3).on;
  let _ = puns::pun::<Enum, bool>(Enum(3));
}
