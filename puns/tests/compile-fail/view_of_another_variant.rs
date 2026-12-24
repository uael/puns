//! Each variant of a view holds one shared reference. An enum with another variant is told so, and not
//! that a reference is not `Pun`.

#[derive(puns::Pun)]
enum Unit<'a> {
  Word(&'a u32),
  Unknown,
}

#[derive(puns::Pun)]
enum Two<'a> {
  Word(&'a u32),
  Raw(&'a [u8], usize),
}

#[derive(puns::Pun)]
enum Mutable<'a> {
  Raw(&'a mut [u8]),
  Word(&'a u32),
}

fn main() {}
