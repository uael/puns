use puns::Pun;

/// The array that `len` counts is in the last field as declared, wherever the compiler puts the
/// field of no byte.
#[derive(Pun)]
#[repr(C)]
struct Counted {
  n: u8,
  #[pun(len = n)]
  list: ((), [u8; 2]),
}

fn main() {
  assert!(puns::from_bytes::<Counted>(&[2, 7, 8]).is_ok());
  assert!(puns::from_bytes::<Counted>(&[1, 7, 8]).is_err());
}
