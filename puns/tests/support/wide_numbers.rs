//! Numbers in the bytes that are too great for a narrow `usize`: each would be a valid one if it were
//! cut to 16 or to 32 bits, and is refused on every target. The tests of `tests/wide_numbers.rs` read
//! them, and `puns-model/sixteen` in `const` for a target of 16 bits. So every type here has an
//! alignment of 1, since a `const` cannot tell whether an address is aligned.

use puns::{
  InPlace, Pun, from_bytes, from_head,
  num::{i32le, i64le, u16le, u32le, u64le},
};

/// Returns nines after the bytes of a number.
const fn image<const N: usize>(number: [u8; N]) -> [u8; 32] {
  let mut image = [9; 32];
  let mut i = 0;
  while i < N {
    image[i] = number[i];
    i += 1;
  }
  image
}

/// Declares structs that point at a byte, by its offset from their start.
macro_rules! aims {
  ($($At:ident $Offset:ty, $Int:ty: $($cut:expr),*;)*) => {
    $(#[derive(Pun)]
    #[repr(C)]
    struct $At {
      #[pun(pointer(to: u8))]
      off: InPlace<$Offset>,
    })*

    /// An offset of 8 is valid, and none that is 8 once it is cut.
    pub const fn offsets_are_not_cut() {
      $({
        let offsets: &[$Int] = &[8, $($cut),*];
        let mut i = 0;
        while i < offsets.len() {
          let image = image(offsets[i].to_le_bytes());
          assert!(from_head::<$At>(&image).is_ok() == (i == 0));
          i += 1;
        }
      })*
    }
  };
}

aims! {
  AtU32 u32le, u32: 0x1_0008, 0x8000_0008, 0xffff_0008;
  AtI32 i32le, i32: 0x1_0008, 8 - 0x1_0000, i32::MIN + 8;
  AtU64 u64le, u64: 0x1_0008, (1 << 32) + 8, (1 << 63) + 8;
  AtI64 i64le, i64: 0x1_0008, 8 - 0x1_0000, (1 << 32) + 8, i64::MIN + 8;
}

/// Declares structs that point at a list 9 bytes after their start, by its length.
macro_rules! lists {
  ($($List:ident $T:ty, $Length:ty, $Int:ty: $valid:expr, $($cut:expr),*;)*) => {
    $(#[derive(Pun)]
    #[repr(C)]
    struct $List {
      len: $Length,
      #[pun(pointer(to: [$T], len = len as u128))]
      off: InPlace<u8>,
    })*

    /// The bytes that a length gives are not cut either, as those of 2^15 + 2 elements of 2 bytes.
    pub const fn lengths_are_not_cut() {
      $({
        let lengths: &[$Int] = &[$valid, $($cut),*];
        let mut i = 0;
        while i < lengths.len() {
          let image = image(lengths[i].to_le_bytes());
          assert!(from_head::<$List>(&image).is_ok() == (i == 0));
          i += 1;
        }
      })*
    }
  };
}

lists! {
  BytesU32 u8, u32le, u32: 2, 0x1_0002, 0x8000_0002;
  BytesI32 u8, i32le, i32: 2, 0x1_0002, 2 - 0x1_0000, i32::MIN + 2;
  ShortsU32 u16le, u32le, u32: 2, 0x8002, 0x1_0002, 0x8000_0002;
  LongsU16 u64le, u16le, u16: 1, 0x2001, 0x4001, 0x8001;
  LongsU32 u64le, u32le, u32: 1, 0x2001, 0x1_0001, 0x2000_0001;
  LongsU64 u64le, u64le, u64: 1, 0x2001, (1 << 32) + 1, (1 << 61) + 1;
}

#[derive(Pun)]
#[repr(C)]
struct Tail {
  len: u32le,
  #[pun(len = len)]
  tail: [u16le],
}

#[derive(Pun)]
#[repr(C)]
#[pun(size = size)]
struct Extent {
  size: u32le,
  rest: [u8],
}

#[derive(Pun)]
#[repr(C)]
struct Region {
  first: u32le,
  #[pun(regions(one = first, two = 4, value))]
  rest: [u8],
}

#[derive(Pun)]
#[repr(C)]
#[pun(assert(le(at, 1) == 9))]
struct Reads {
  at: u32le,
  rest: u32le,
}

/// A length, a size, the size of a region and an offset that a rule reads.
pub const fn numbers_of_rules_are_not_cut() {
  // What is cut away, 2^15 elements of 2 bytes included.
  let (cuts, mut i) = ([0u32, 0x8000, 0x1_0000, 0x8000_0000, 0xffff_0000], 0);
  while i < cuts.len() {
    let tail = image((cuts[i] + 2).to_le_bytes());
    assert!(from_head::<Tail>(&tail).is_ok() == (i == 0));
    assert!(from_bytes::<Tail>(tail.split_at(8).0).is_ok() == (i == 0));
    let size = image((cuts[i] + 8).to_le_bytes());
    assert!(from_head::<Extent>(&size).is_ok() == (i == 0));
    assert!(from_bytes::<Extent>(size.split_at(8).0).is_ok() == (i == 0));
    let four = image((cuts[i] + 4).to_le_bytes());
    assert!(from_head::<Region>(&four).is_ok() == (i == 0));
    assert!(from_head::<Reads>(&four).is_ok() == (i == 0));
    i += 1;
  }
}
