//! The checks in `const`s of the frames test of `puns-model` (`tests/frames.rs`).
//!
//! Each constant checks data of one shape, of a depth, after as many frames of evaluation of its
//! own as `PUNS_FRAMES_PADS` gives it: the test finds the most that leave the check within the 128
//! frames that Rust allows by default, so how many the check takes. Without the variable, the
//! constants check nothing, so that the types build where the test reads them.
//!
//! Each constant checks with `from_head`, through which a check takes as many frames before the
//! value at the top as through the other functions that check bytes (`Plan::front`,
//! `Plan::try_cast` and `Plan::back` are each the one function between them and `validate`).
//!
//! The types are of alignment 1, the only one of which a check in a `const` takes pointees. Each
//! value points at a list of values of its type, `off` bytes from its start, of `n` values: the
//! list of the value below it, or an empty list in the last one, which then has the same deepest
//! calls as the others. `Chain` is a chain of links instead, whose end is deeper than a link.
//!
//! The depths of each shape go past the values that a check nests in place. `Worst` has only those
//! that the test needs, since its checks take most of the time of a build.

use core::marker::PhantomData;

use puns::{InPlace, Pun, Thin};

/// The pads of the constants, in their order, separated by commas: 0 for those that it does not
/// give.
const PADS: &str = match option_env!("PUNS_FRAMES_PADS") {
  Some(pads) => pads,
  None => "",
};

/// Returns the pad of the constant `case` in `PADS`.
const fn pad(case: usize) -> usize {
  let bytes = PADS.as_bytes();
  let (mut i, mut at, mut value) = (0, 0, 0);
  while i < bytes.len() {
    if bytes[i] == b',' {
      if at == case {
        return value;
      }
      (at, value) = (at + 1, 0);
    } else {
      value = value * 10 + (bytes[i] - b'0') as usize;
    }
    i += 1;
  }
  if at == case { value } else { 0 }
}

/// The bytes of the data of a constant, which is shorter.
type Bytes = [u8; 256];

/// Defines `$check(case, depth)`, which checks the data of `$bytes(depth)` as a `$ty` after the
/// frames of `pad(case)` calls of `$padded`.
macro_rules! shape {
  ($check:ident, $padded:ident, $ty:ty, $bytes:ident) => {
    #[doc = concat!("Checks `", stringify!($bytes), "(depth)` as a `", stringify!($ty), "`.")]
    const fn $check(case: usize, depth: usize) {
      if !PADS.is_empty() {
        $padded(pad(case), &$bytes(depth));
      }
    }

    /// Takes a frame for each of `pad`, then checks `bytes`.
    const fn $padded(pad: usize, bytes: &Bytes) {
      if pad > 0 {
        return $padded(pad - 1, bytes);
      }
      assert!(puns::from_head::<$ty>(bytes).is_ok(), "not valid");
    }
  };
}

/// The list of `n` values of `T`, `off` bytes from the start of this struct.
#[derive(Pun)]
#[pun(bound(T: Pun))]
#[repr(C)]
pub struct Kids<T> {
  #[pun(pointer([T] = off as u128, len = n as u128))]
  pub off: InPlace<u8>,
  pub n: u8,
  pub _t: PhantomData<T>,
}

/// A value whose aim is its own rule, at its first field.
#[derive(Pun)]
#[repr(C)]
pub struct Nest {
  #[pun(pointer([Nest] = off as u128, len = n as u128))]
  pub off: InPlace<u8>,
  pub n: u8,
}

/// Values of 2 bytes: each points 2 bytes ahead, at 1 value, the last at none.
const fn nest_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    (bytes[2 * i], bytes[2 * i + 1]) = (2, (i < depth) as u8);
    i += 1;
  }
  bytes
}

shape!(nest, nest_padded, Nest, nest_bytes);

/// A value whose list is its third field, a struct.
#[derive(Pun)]
#[repr(C)]
pub struct Fields {
  pub a: u8,
  pub b: u8,
  pub kids: Kids<Fields>,
}

/// Values of 4 bytes, whose lists are 2 bytes after the start of `Kids`.
const fn fields_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    (bytes[4 * i + 2], bytes[4 * i + 3]) = (2, (i < depth) as u8);
    i += 1;
  }
  bytes
}

shape!(fields, fields_padded, Fields, fields_bytes);

/// A value whose list is in its last variant of four, which the check finds after the others, in
/// the order of `Pun::Variants`.
#[derive(Pun)]
#[repr(u8)]
pub enum Variants {
  A(u8),
  B(u8, u8),
  C,
  Kids(Kids<Variants>),
}

/// Values of 3 bytes: the tag of `Kids`, then its list 2 bytes after it.
const fn variants_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    (bytes[3 * i], bytes[3 * i + 1], bytes[3 * i + 2]) = (3, 2, (i < depth) as u8);
    i += 1;
  }
  bytes
}

shape!(variants, variants_padded, Variants, variants_bytes);

/// A value whose lists are the elements of an array: the first holds the value below, the second
/// is empty, at the end of the data.
#[derive(Pun)]
#[repr(C)]
pub struct Array {
  pub kids: [Kids<Array>; 2],
}

/// Values of 4 bytes: the first list 4 bytes ahead, the second at the end of the data.
const fn array_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let end = 4 * (depth + 1);
  let mut i = 0;
  while i <= depth {
    (bytes[4 * i], bytes[4 * i + 1]) = (4, (i < depth) as u8);
    (bytes[4 * i + 2], bytes[4 * i + 3]) = ((end - 4 * i - 2) as u8, 0);
    i += 1;
  }
  bytes
}

shape!(array, array_padded, Array, array_bytes);

/// A value whose list stores its length before it, in a `Thin`.
#[derive(Pun)]
#[repr(C)]
pub struct Prefixed {
  #[pun(pointer(Thin<[Prefixed], u8> = off as u128))]
  pub off: InPlace<u8>,
}

/// Values of 1 byte, each followed by the length of the list after it.
const fn prefixed_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    (bytes[2 * i], bytes[2 * i + 1]) = (1, (i < depth) as u8);
    i += 1;
  }
  bytes
}

shape!(prefixed, prefixed_padded, Prefixed, prefixed_bytes);

/// A value whose aim is its third rule, after two assertions.
#[derive(Pun)]
#[pun(assert(a != 0), assert(b != 0))]
#[repr(C)]
pub struct Ruled {
  pub a: u8,
  pub b: u8,
  #[pun(pointer([Ruled] = off as u128, len = n as u128))]
  pub off: InPlace<u8>,
  pub n: u8,
}

/// Values of 4 bytes, whose lists are 4 bytes ahead.
const fn ruled_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    bytes[4 * i] = 1;
    bytes[4 * i + 1] = 1;
    (bytes[4 * i + 2], bytes[4 * i + 3]) = (4, (i < depth) as u8);
    i += 1;
  }
  bytes
}

shape!(ruled, ruled_padded, Ruled, ruled_bytes);

/// A link of a chain, or its end, whose check is deeper than that of a link.
#[derive(Pun)]
#[repr(u8)]
pub enum Chain {
  Link(Next),
  End(Deep),
}

/// The next value of a `Chain`, `off` bytes from this struct.
#[derive(Pun)]
#[repr(transparent)]
pub struct Next {
  #[pun(pointer(Chain))]
  pub off: InPlace<u8>,
}

/// A struct around a `T`.
#[derive(Pun)]
#[pun(bound(T: Pun))]
#[repr(C)]
pub struct Around<T> {
  pub around: T,
}

/// 12 structs around a `bool`, which is checked.
type Deep = Around<Around<Around<Around<Around<Around<Deeper>>>>>>;

/// The 6 innermost of them.
type Deeper = Around<Around<Around<Around<Around<Around<bool>>>>>>;

/// Links of 2 bytes, each pointing at the next, then the end.
const fn chain_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i < depth {
    bytes[2 * i + 1] = 1;
    i += 1;
  }
  bytes[2 * depth] = 1;
  bytes
}

shape!(chain, chain_padded, Chain, chain_bytes);

/// A value with a region after its list.
#[derive(Pun)]
#[repr(C)]
pub struct Region {
  #[pun(pointer([Region] = off as u128, len = n as u128))]
  pub off: InPlace<u8>,
  pub n: u8,
  #[pun(regions(eager inner: Plain))]
  pub tail: InPlace<[u8; 2]>,
}

/// Two bytes, the first less than the second.
#[derive(Pun)]
#[pun(assert(x < y))]
#[repr(C)]
pub struct Plain {
  pub x: u8,
  pub y: u8,
}

/// Values of 4 bytes, whose lists are 4 bytes ahead.
const fn region_bytes(depth: usize) -> Bytes {
  let mut bytes = [0; 256];
  let mut i = 0;
  while i <= depth {
    (bytes[4 * i], bytes[4 * i + 1]) = (4, (i < depth) as u8);
    (bytes[4 * i + 2], bytes[4 * i + 3]) = (1, 2);
    i += 1;
  }
  bytes
}

shape!(region, region_padded, Region, region_bytes);

/// A `Nest` whose aim is the deepest expression.
///
/// The expression nests 4 walks, one in another, each of whose expressions has 256 operations, the
/// most that a rule may have, the innermost with each function of a rule whose operation calls
/// others. Its value is `off`.
#[derive(Pun)]
#[repr(C)]
pub struct Worst {
  #[pun(pointer([Worst] =
    walk(off as u128, |a| walk(a, |b| walk(b, |c| walk(c, |d| !(d + crc32(0, 2) * 0 + sum16(0,
    2) * 0 + fletcher16(0, 2) * 0 + adler32(0, 2) * 0 + leb128(1) * 0 + be(0, 2) * 0 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 != 7777), |d| d) + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 == 7777, |c| c) + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1
    + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 == 7777,
    |b| b) + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 +
    1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 +
    1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 +
    1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 +
    1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 +
    1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 == 7777, |a| a) + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 +
    0 + 0 + 0 + 0 + 0 + 0,
    len = n as u128))]
  pub off: InPlace<u8>,
  pub n: u8,
}

shape!(worst, worst_padded, Worst, nest_bytes);

pub const NEST_1: () = nest(0, 1);
pub const NEST_2: () = nest(1, 2);
pub const NEST_3: () = nest(2, 3);
pub const NEST_4: () = nest(3, 4);
pub const NEST_5: () = nest(4, 5);
pub const NEST_6: () = nest(5, 6);
pub const NEST_7: () = nest(6, 7);
pub const NEST_8: () = nest(7, 8);
pub const NEST_9: () = nest(8, 9);
pub const NEST_10: () = nest(9, 10);
pub const NEST_11: () = nest(10, 11);
pub const NEST_12: () = nest(11, 12);
pub const NEST_40: () = nest(12, 40);
pub const FIELDS_1: () = fields(13, 1);
pub const FIELDS_2: () = fields(14, 2);
pub const FIELDS_3: () = fields(15, 3);
pub const FIELDS_4: () = fields(16, 4);
pub const FIELDS_5: () = fields(17, 5);
pub const FIELDS_6: () = fields(18, 6);
pub const FIELDS_7: () = fields(19, 7);
pub const FIELDS_8: () = fields(20, 8);
pub const FIELDS_9: () = fields(21, 9);
pub const FIELDS_10: () = fields(22, 10);
pub const FIELDS_11: () = fields(23, 11);
pub const FIELDS_12: () = fields(24, 12);
pub const FIELDS_40: () = fields(25, 40);
pub const VARIANTS_1: () = variants(26, 1);
pub const VARIANTS_2: () = variants(27, 2);
pub const VARIANTS_3: () = variants(28, 3);
pub const VARIANTS_4: () = variants(29, 4);
pub const VARIANTS_5: () = variants(30, 5);
pub const VARIANTS_6: () = variants(31, 6);
pub const VARIANTS_7: () = variants(32, 7);
pub const VARIANTS_8: () = variants(33, 8);
pub const VARIANTS_9: () = variants(34, 9);
pub const VARIANTS_10: () = variants(35, 10);
pub const VARIANTS_11: () = variants(36, 11);
pub const VARIANTS_12: () = variants(37, 12);
pub const VARIANTS_40: () = variants(38, 40);
pub const ARRAY_1: () = array(39, 1);
pub const ARRAY_2: () = array(40, 2);
pub const ARRAY_3: () = array(41, 3);
pub const ARRAY_4: () = array(42, 4);
pub const ARRAY_5: () = array(43, 5);
pub const ARRAY_6: () = array(44, 6);
pub const ARRAY_7: () = array(45, 7);
pub const ARRAY_8: () = array(46, 8);
pub const ARRAY_9: () = array(47, 9);
pub const ARRAY_10: () = array(48, 10);
pub const ARRAY_11: () = array(49, 11);
pub const ARRAY_12: () = array(50, 12);
pub const ARRAY_40: () = array(51, 40);
pub const PREFIXED_1: () = prefixed(52, 1);
pub const PREFIXED_2: () = prefixed(53, 2);
pub const PREFIXED_3: () = prefixed(54, 3);
pub const PREFIXED_4: () = prefixed(55, 4);
pub const PREFIXED_5: () = prefixed(56, 5);
pub const PREFIXED_6: () = prefixed(57, 6);
pub const PREFIXED_7: () = prefixed(58, 7);
pub const PREFIXED_8: () = prefixed(59, 8);
pub const PREFIXED_9: () = prefixed(60, 9);
pub const PREFIXED_10: () = prefixed(61, 10);
pub const PREFIXED_11: () = prefixed(62, 11);
pub const PREFIXED_12: () = prefixed(63, 12);
pub const PREFIXED_40: () = prefixed(64, 40);
pub const RULED_1: () = ruled(65, 1);
pub const RULED_2: () = ruled(66, 2);
pub const RULED_3: () = ruled(67, 3);
pub const RULED_4: () = ruled(68, 4);
pub const RULED_5: () = ruled(69, 5);
pub const RULED_6: () = ruled(70, 6);
pub const RULED_7: () = ruled(71, 7);
pub const RULED_8: () = ruled(72, 8);
pub const RULED_9: () = ruled(73, 9);
pub const RULED_10: () = ruled(74, 10);
pub const RULED_11: () = ruled(75, 11);
pub const RULED_12: () = ruled(76, 12);
pub const RULED_40: () = ruled(77, 40);
pub const CHAIN_1: () = chain(78, 1);
pub const CHAIN_2: () = chain(79, 2);
pub const CHAIN_3: () = chain(80, 3);
pub const CHAIN_4: () = chain(81, 4);
pub const CHAIN_5: () = chain(82, 5);
pub const CHAIN_6: () = chain(83, 6);
pub const CHAIN_7: () = chain(84, 7);
pub const CHAIN_8: () = chain(85, 8);
pub const CHAIN_9: () = chain(86, 9);
pub const CHAIN_10: () = chain(87, 10);
pub const CHAIN_11: () = chain(88, 11);
pub const CHAIN_12: () = chain(89, 12);
pub const CHAIN_40: () = chain(90, 40);
pub const REGION_1: () = region(91, 1);
pub const REGION_2: () = region(92, 2);
pub const REGION_3: () = region(93, 3);
pub const REGION_4: () = region(94, 4);
pub const REGION_5: () = region(95, 5);
pub const REGION_6: () = region(96, 6);
pub const REGION_7: () = region(97, 7);
pub const REGION_8: () = region(98, 8);
pub const REGION_9: () = region(99, 9);
pub const REGION_10: () = region(100, 10);
pub const REGION_11: () = region(101, 11);
pub const REGION_12: () = region(102, 12);
pub const REGION_40: () = region(103, 40);
pub const WORST_1: () = worst(104, 1);
pub const WORST_2: () = worst(105, 2);
pub const WORST_7: () = worst(106, 7);
