//! Tests enums with fields, whose layout a primitive representation, `repr(C)` or both specify.

use core::num::NonZero;

use puns::{
  Error, Pun,
  num::{u8in, u16le},
};

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Shape {
  Circle { radius: u16 },
  Rect(u8, bool),
  Empty,
}

/// An enum whose bytes are all initialized in every variant.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Bit {
  Zero(u8) = 0,
  One(u8) = 1,
}

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
enum Tagged {
  Byte(u8),
  Word(u32),
  Flag(bool),
}

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C, u8)]
enum Either<A, B> {
  Left(A) = 0x10,
  Right(B) = 0x20,
}

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(i16)]
enum Signed {
  Minus(#[pun(valid(1..=9))] u8) = -1,
  Plus { digit: u8in<0, 9>, even: bool } = 1,
}

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
struct Tile {
  x: u16le,
  shape: Shape,
}

#[repr(C)]
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
struct Raw(u8in<0, 1>, u8);

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
enum Wide {
  Long(u64),
  Short(u8, u16),
  Unit,
}

#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8, align(4))]
enum Aligned<const N: usize> {
  Bytes([u8; N]) = 1,
  Flags([bool; N]) = 2,
}

/// An enum whose values include every value of `Shape`, and more.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Drawing {
  Circle { radius: u16 },
  Rect(u8, u8),
  Empty,
  Line { to: (u8, u8) } = 9,
}

const FIVE: u8 = 5;

/// Discriminants that are a literal, none, a constant, an expression and a block with an
/// attribute. The derive evaluates them again where it declares the tag, and compares the tags with
/// those of the enum.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Declared {
  Literal(bool) = 2,
  Next(u8),
  Constant(u8) = FIVE,
  Expression(u8) = FIVE * 2 + 1,
  Attributed(u8) = {
    #[expect(unused_parens, reason = "an attribute in a discriminant, which is the point")]
    let tag = (13);
    tag
  },
}

/// A trait whose constant is 1 for a `Copy` type, and 2 for `OfSelf`.
trait Num {
  const N: u8;
}

impl<T: Copy> Num for T {
  const N: u8 = 1;
}

impl Num for OfSelf {
  const N: u8 = 2;
}

/// A discriminant that names `Self`, which is this enum here, and would be the enum without fields
/// that holds the tags where the derive declares it, which is `Copy`.
#[derive(Pun, Debug, PartialEq)]
#[repr(u8)]
enum OfSelf {
  A(bool) = <Self as Num>::N,
  B(u8),
}

fn bytes<T: Copy, const N: usize>(value: T) -> [u8; N] {
  assert_eq!(size_of::<T>(), N);
  // SAFETY: `transmute_copy` reads `size_of::<[u8; N]>()` bytes of `value`, which is the size of
  // `T`, as asserted above. It reads them whatever the alignment. They must be a valid `[u8; N]`,
  // so initialized. The only value given is a `Bit`, a `u8` tag and a `u8`, whose 2 bytes are.
  unsafe { core::mem::transmute_copy(&value) }
}

#[test]
fn layouts_are_the_ones_of_the_compiler() {
  // What is made out of bytes is what the compiler makes.
  let circle = Shape::Circle { radius: 0x1234 };
  let mut raw = [0u8; 4];
  raw[2..].copy_from_slice(&0x1234u16.to_ne_bytes());
  assert_eq!(puns::try_pun::<[u8; 4], Shape>(raw), Ok(circle));

  let rect: [u8; 4] = [1, 7, 1, 0xaa];
  assert_eq!(puns::try_pun::<[u8; 4], Shape>(rect), Ok(Shape::Rect(7, true)));
  assert_eq!(puns::try_pun::<[u8; 4], Shape>([2, 9, 9, 9]), Ok(Shape::Empty));

  assert_eq!(puns::try_pun::<[u8; 2], Bit>([1, 42]), Ok(Bit::One(42)));
  assert_eq!(bytes::<_, 2>(Bit::One(42)), [1, 42]);

  let mut word = [0u8; 8];
  word[..4].copy_from_slice(&1u32.to_ne_bytes());
  word[4..].copy_from_slice(&0xdead_beefu32.to_ne_bytes());
  assert_eq!(puns::try_pun::<[u8; 8], Tagged>(word), Ok(Tagged::Word(0xdead_beef)));

  let right = puns::try_pun::<[u8; 3], Either<u8, u16le>>([0x20, 0x34, 0x12]);
  assert_eq!(right, Ok(Either::Right(u16le::new(0x1234))));
  let left = puns::try_pun::<[u8; 2], Either<u8, bool>>([0x10, 0xff]);
  assert_eq!(left, Ok(Either::Left(0xff)));

  let mut minus = [0u8; 4];
  minus[..2].copy_from_slice(&(-1i16).to_ne_bytes());
  minus[2] = 9;
  assert_eq!(puns::try_pun::<[u8; 4], Signed>(minus), Ok(Signed::Minus(9)));
}

#[test]
fn tags_are_the_discriminants() {
  // 2, then 3 after it, then 5, 11 and 13.
  assert_eq!(puns::try_pun::<[u8; 2], Declared>([2, 1]), Ok(Declared::Literal(true)));
  assert!(matches!(puns::try_pun::<[u8; 2], Declared>([2, 7]), Err(Error::Validity { .. })));
  assert_eq!(puns::try_pun::<[u8; 2], Declared>([3, 7]), Ok(Declared::Next(7)));
  assert_eq!(puns::try_pun::<[u8; 2], Declared>([5, 7]), Ok(Declared::Constant(7)));
  assert_eq!(puns::try_pun::<[u8; 2], Declared>([11, 7]), Ok(Declared::Expression(7)));
  assert_eq!(puns::try_pun::<[u8; 2], Declared>([13, 7]), Ok(Declared::Attributed(7)));
  for tag in [0, 1, 4, 6, 10, 12] {
    assert!(matches!(puns::try_pun::<[u8; 2], Declared>([tag, 0]), Err(Error::Validity { .. })));
  }
  // `A` is 2, checked as a `bool`, and `B` is 3. No variant is 1.
  assert_eq!(puns::try_pun_ref::<[u8; 2], OfSelf>(&[2, 1]), Ok(&OfSelf::A(true)));
  assert!(matches!(puns::try_pun_ref::<[u8; 2], OfSelf>(&[2, 7]), Err(Error::Validity { .. })));
  assert!(matches!(puns::try_pun_ref::<[u8; 2], OfSelf>(&[1, 0]), Err(Error::Validity { .. })));
  assert_eq!(puns::try_pun_ref::<[u8; 2], OfSelf>(&[3, 7]), Ok(&OfSelf::B(7)));
}

#[test]
fn offsets_and_alignments() {
  // A tag of the size of an `int`, then the fields of the variants where the largest alignment
  // of all of them puts them: that of a `u64`, which is 4 on some targets (i686), 8 on others.
  const SIZE: usize = size_of::<Wide>();
  let at = align_of::<u64>().max(4);
  assert_eq!((SIZE, align_of::<Wide>()), (at + 8, at));
  let mut bytes = [0u8; SIZE];
  bytes[at..at + 8].copy_from_slice(&0x0123_4567_89ab_cdefu64.to_ne_bytes());
  assert_eq!(puns::try_pun::<[u8; SIZE], Wide>(bytes), Ok(Wide::Long(0x0123_4567_89ab_cdef)));
  let mut bytes = [0u8; SIZE];
  bytes[..4].copy_from_slice(&1u32.to_ne_bytes());
  bytes[at] = 7;
  bytes[at + 2..at + 4].copy_from_slice(&0x1234u16.to_ne_bytes());
  assert_eq!(puns::try_pun::<[u8; SIZE], Wide>(bytes), Ok(Wide::Short(7, 0x1234)));
  bytes[..4].copy_from_slice(&2u32.to_ne_bytes());
  assert_eq!(puns::try_pun::<[u8; SIZE], Wide>(bytes), Ok(Wide::Unit));
  bytes[..4].copy_from_slice(&0x0100_0000u32.to_ne_bytes());
  assert!(matches!(puns::try_pun::<[u8; SIZE], Wide>(bytes), Err(Error::Validity { .. })));
  // From words, where they are aligned as the enum is.
  let words = [Wide::Long(5); 2];
  let back = puns::try_pun_ref::<[Wide; 2], [Wide; 2]>(&words);
  assert_eq!(back, Ok(&words));

  // An alignment that the enum asks for: its size follows.
  assert_eq!((size_of::<Aligned<2>>(), align_of::<Aligned<2>>()), (4, 4));
  let flags = puns::try_pun::<u32, Aligned<2>>(u32::from_ne_bytes([2, 1, 0, 0xee]));
  assert_eq!(flags, Ok(Aligned::Flags([true, false])));
  let flags = puns::try_pun::<u32, Aligned<2>>(u32::from_ne_bytes([2, 1, 2, 0]));
  assert!(matches!(flags, Err(Error::Validity { .. })));
  let bytes = puns::try_pun::<u32, Aligned<2>>(u32::from_ne_bytes([1, 1, 2, 0]));
  assert_eq!(bytes, Ok(Aligned::Bytes([1, 2])));
  assert_eq!(size_of::<Aligned<5>>(), 8);
  // Generic enums are themselves too.
  let same: Aligned<3> = puns::pun(Aligned::<3>::Flags([true; 3]));
  assert_eq!(same, Aligned::Flags([true; 3]));
}

#[test]
fn what_is_not_a_variant_is_refused() {
  // No such tag.
  assert!(matches!(puns::try_pun::<[u8; 4], Shape>([3, 0, 0, 0]), Err(Error::Validity { .. })));
  // The tag of a variant whose field is not valid.
  assert!(matches!(puns::try_pun::<[u8; 4], Shape>([1, 0, 2, 0]), Err(Error::Validity { .. })));
  // The same bytes are fine for another variant.
  assert!(puns::try_pun::<[u8; 4], Shape>([0, 0, 2, 0]).is_ok());
  assert!(matches!(puns::try_pun::<[u8; 2], Bit>([2, 0]), Err(Error::Validity { .. })));

  let mut flag = [0u8; 8];
  flag[..4].copy_from_slice(&2u32.to_ne_bytes());
  flag[4] = 1;
  assert_eq!(puns::try_pun::<[u8; 8], Tagged>(flag), Ok(Tagged::Flag(true)));
  flag[4] = 2;
  assert!(matches!(puns::try_pun::<[u8; 8], Tagged>(flag), Err(Error::Validity { .. })));
  flag[..4].copy_from_slice(&3u32.to_ne_bytes());
  assert!(matches!(puns::try_pun::<[u8; 8], Tagged>(flag), Err(Error::Validity { .. })));

  assert!(puns::try_pun::<[u8; 2], Either<u8, bool>>([0x20, 2]).is_err());
  assert!(puns::try_pun::<[u8; 2], Either<u8, bool>>([0x00, 0]).is_err());

  // Restrictions of the fields of a variant, by an option or by their type.
  let mut signed = [0u8; 4];
  signed[..2].copy_from_slice(&(-1i16).to_ne_bytes());
  assert!(matches!(puns::try_pun::<[u8; 4], Signed>(signed), Err(Error::Validity { .. })));
  signed[..2].copy_from_slice(&1i16.to_ne_bytes());
  let plus = Signed::Plus { digit: u8in::new(0).unwrap(), even: false };
  assert_eq!(puns::try_pun::<[u8; 4], Signed>(signed), Ok(plus));
  signed[2] = 10;
  assert!(matches!(puns::try_pun::<[u8; 4], Signed>(signed), Err(Error::Validity { .. })));
  signed[..2].copy_from_slice(&0i16.to_ne_bytes());
  assert!(matches!(puns::try_pun::<[u8; 4], Signed>(signed), Err(Error::Validity { .. })));
}

#[test]
fn an_enum_is_itself() {
  // The same enum at the same place needs no check, whatever its padding.
  let tiles = [
    Tile { x: u16le::new(1), shape: Shape::Empty },
    Tile { x: u16le::new(2), shape: Shape::Rect(3, false) },
  ];
  let same: [Tile; 2] = puns::pun(tiles);
  assert_eq!(same, tiles);
  let shape: &Shape = puns::pun_ref(&tiles[1].shape);
  assert_eq!(*shape, Shape::Rect(3, false));
  let mut tile = tiles[1];
  let inner: &mut Tile = puns::pun_mut(&mut tile);
  inner.shape = Shape::Circle { radius: 5 };
  assert_eq!(tile.shape, Shape::Circle { radius: 5 });
}

#[test]
fn what_is_known_of_an_enum() {
  // Its tag, and the bytes that every variant initializes.
  let raw: Raw = puns::pun(Bit::One(7));
  assert_eq!(raw, Raw(u8in::new(1).unwrap(), 7));
  let bytes: &[u8; 2] = puns::pun_ref(&Bit::Zero(9));
  assert_eq!(bytes, &[0, 9]);
  // The other way, the tag is checked, and nothing else.
  assert_eq!(puns::try_pun::<Raw, Bit>(Raw(u8in::new(0).unwrap(), 3)), Ok(Bit::Zero(3)));
}

#[test]
fn variant_by_variant() {
  // Every variant of `Shape` is the variant of `Drawing` that has its tag: nothing to check.
  let shapes = [Shape::Rect(3, true), Shape::Empty, Shape::Circle { radius: 7 }];
  let drawings: &[Drawing] = puns::pun_ref(&shapes[..]);
  assert_eq!(drawings, [Drawing::Rect(3, 1), Drawing::Empty, Drawing::Circle { radius: 7 }]);
  assert_eq!(puns::pun::<Shape, Drawing>(Shape::Empty), Drawing::Empty);
  // The other way, a variant may not be one, or may hold what the other does not.
  let back = puns::try_pun_ref::<[Drawing], [Shape]>(drawings);
  assert_eq!(back, Ok(&shapes[..]));
  assert!(matches!(
    puns::try_pun::<Drawing, Shape>(Drawing::Rect(0, 2)),
    Err(Error::Validity { .. })
  ));
  let line = Drawing::Line { to: (1, 1) };
  assert!(matches!(puns::try_pun::<Drawing, Shape>(line), Err(Error::Validity { .. })));
  let drawings = [Drawing::Empty, line];
  assert!(matches!(puns::try_pun_ref::<_, [Shape; 2]>(&drawings), Err(Error::Validity { .. })));
}

#[test]
fn enums_in_slices() {
  let bytes = [1u8, 0, 2, 0, 0, 0, 9, 0, 0, 0, 1, 5, 1, 0];
  let tiles = puns::try_pun_ref::<[u8], [Tile]>(&bytes[..12]);
  // `Tile` is aligned as its `u16` radius is: the bytes may not be.
  match tiles {
    Ok(tiles) => {
      assert_eq!(tiles.len(), 2);
      assert_eq!(tiles[0].shape, Shape::Empty);
      assert_eq!(tiles[1].x.get(), 9);
    }
    Err(error) => assert_eq!(error, Error::Alignment),
  }
  let bits = puns::try_pun_ref::<[u8], [Bit]>(&[1, 8, 0, 9, 1, 1]).unwrap();
  assert_eq!(bits, [Bit::One(8), Bit::Zero(9), Bit::One(1)]);
  assert!(matches!(puns::try_pun_ref::<[u8], [Bit]>(&[1, 8, 2, 9]), Err(Error::Validity { .. })));
  // Half an element.
  assert_eq!(puns::try_pun_ref::<[u8], [Bit]>(&[1, 8, 0]), Err(Error::Size));
}

#[test]
fn zeroed() {
  assert_eq!(puns::zeroed::<Shape>(), Shape::Circle { radius: 0 });
  assert_eq!(puns::zeroed::<Tagged>(), Tagged::Byte(0));
  assert_eq!(puns::zeroed::<Bit>(), Bit::Zero(0));
}

/// An enum without fields of `repr(C)` alone, of which Rust gives only the size and the alignment.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(C)]
enum Level {
  Low,
  High,
}

/// Reads the tag of a `repr(C)` enum made at run time, which `rustc` stores as an integer, so that
/// Miri reports it if a byte of the tag is not initialized (`docs/soundness.md`, "The tag
/// of a `repr(C)` enum").
#[test]
fn a_repr_c_tag_made_at_run_time() {
  let (low, high): (core::ffi::c_int, core::ffi::c_int) = (0, 1);
  assert_eq!(puns::as_bytes(&core::hint::black_box(Level::Low)), low.to_ne_bytes());
  assert_eq!(puns::as_bytes(&core::hint::black_box(Level::High)), high.to_ne_bytes());
}

/// An enum of the `Rust` representation, whose tags Rust leaves to the compiler.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
enum Light {
  Off,
  On,
}

/// Zero bytes are the variant whose tag is 0, which holds no `Light`.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Lit {
  Level(u8),
  Lamp(Light),
}

/// Zero bytes are a valid `Lamp` through `level`, whatever a `Light` is.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
union Lamp {
  level: u8,
  light: Light,
}

/// Without the `unstable` feature, zero bytes that do not make a `Light` do not depend on its tags.
#[test]
fn zeroed_beside_an_unspecified_part() {
  assert_eq!(puns::zeroed::<Lit>(), Lit::Level(0));
  // SAFETY: Zero bytes are a valid `Lamp`, whose field `level` is then a `u8`.
  assert_eq!(unsafe { puns::zeroed::<Lamp>().level }, 0);
}

/// A variant that holds a tuple of the `Rust` representation, whose order of fields Rust leaves to
/// the compiler.
#[derive(Pun, Debug, PartialEq, Clone, Copy)]
#[repr(u8)]
enum Triple {
  Held((u8, u16, u8)),
  Empty,
}

/// Zero bytes of a tuple of the `Rust` representation are zeros in every order of its fields, so
/// they are a value of an array of such tuples, and of the variant of tag 0 that holds one.
#[test]
fn zeroed_around_a_tuple_of_the_rust_representation() {
  assert_eq!(puns::zeroed::<[(u8, u16, u8); 2]>(), [(0, 0, 0); 2]);
  assert_eq!(puns::zeroed::<Triple>(), Triple::Held((0, 0, 0)));
}

// All of this is known at compile time.
const _: () = {
  assert!(matches!(puns::try_pun::<[u8; 4], Shape>([1, 7, 1, 0]), Ok(Shape::Rect(7, true))));
  assert!(puns::try_pun::<[u8; 4], Shape>([1, 7, 2, 0]).is_err());
  assert!(matches!(puns::pun::<Bit, Raw>(Bit::One(7)), Raw(_, 7)));
};

/// A struct of no byte whose rule no value meets.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
#[pun(assert(1 == 2))]
struct Unmet;

#[derive(Pun, Clone, Copy)]
enum HoldsUnmet {
  A(Unmet),
}

#[derive(Pun, Clone, Copy)]
#[repr(C)]
union UnionUnmet {
  a: Unmet,
}

#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct After<T> {
  byte: u8,
  then: T,
}

#[test]
fn what_an_enum_of_no_byte_requires_is_checked() {
  // The analysis goes through the bytes, and meets none of these.
  let at = |at| Err(Error::Validity { at });
  assert_eq!(puns::from_bytes::<HoldsUnmet>(&[]).map(|_| ()), at(0));
  assert_eq!(puns::from_bytes::<UnionUnmet>(&[]).map(|_| ()), at(0));
  assert_eq!(puns::from_bytes::<[HoldsUnmet; 2]>(&[]).map(|_| ()), at(0));
  assert_eq!(puns::from_bytes::<Result<core::convert::Infallible, Unmet>>(&[]).map(|_| ()), at(0));
  assert_eq!(puns::from_bytes::<After<HoldsUnmet>>(&[7]).map(|_| ()), at(1));
  assert_eq!(puns::try_pun_ref::<[u8; 1], After<UnionUnmet>>(&[7]).map(|_| ()), at(1));
}

/// Which enums are plain: those of which no value leaves a byte uninitialized. Each byte of a value
/// of a plain one is read, which Miri refuses where the value leaves it uninitialized.
#[test]
fn an_enum_whose_values_cover_its_bytes_is_plain() {
  #[derive(Pun, Clone, Copy)]
  #[repr(u8)]
  enum Bytes {
    A(u8),
    B(u8),
  }

  #[derive(Pun, Clone, Copy)]
  #[repr(u8)]
  enum Uneven {
    Short(u8),
    Long(u16),
    None,
  }

  #[derive(Pun, Clone, Copy)]
  #[repr(C, u32)]
  enum Words {
    A(u32),
    B([u16; 2]),
  }

  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  struct Holder {
    some: Option<NonZero<u16>>,
    byte: Bytes,
  }

  /// The rule reads a byte by its offset, so it depends on the order of the fields of the tuple.
  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  #[pun(assert(be(0, 1) < 8))]
  struct Covered {
    kind: u8,
    pair: (u8, bool),
  }

  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  #[pun(assert(be(0, 1) < 8))]
  struct Hollow {
    kind: u8,
    pair: (u8, u16),
  }

  /// Reads each byte of each value if the type is plain, and returns whether it is.
  fn plain<T: Pun + Copy>(values: &[T]) -> bool {
    if !T::LAYOUT.is_plain() {
      return false;
    }
    // SAFETY: Every value of `T` is `size_of::<T>()` initialized bytes, as its layout says, which is
    // what this tests.
    let bytes = unsafe {
      core::slice::from_raw_parts(values.as_ptr().cast::<u8>(), size_of_val::<[T]>(values))
    };
    core::hint::black_box(bytes.iter().fold(0, |sum: u8, &byte| sum.wrapping_add(byte)));
    true
  }

  assert!(plain(&[None, Some(false), Some(true)]));
  assert!(plain(&[None, NonZero::new(1u32)]));
  assert!(plain(&[None, Some(None), Some(Some(true))]));
  assert!(plain(&[Bytes::A(1), Bytes::B(2)]));
  assert!(plain(&[[Bytes::A(1), Bytes::B(2)]]));
  assert!(plain(&[Words::A(1), Words::B([1, 2])]));
  assert!(plain(&[
    Holder { some: None, byte: Bytes::A(1) },
    Holder { some: NonZero::new(1), byte: Bytes::B(1) }
  ]));
  assert!(plain::<core::convert::Infallible>(&[]));
  assert!(plain(&[Covered { kind: 1, pair: (2, true) }]));
  assert!(!plain(&[Hollow { kind: 1, pair: (2, 3) }]));
  // Another order of the fields leaves padding.
  #[cfg(not(feature = "unstable"))]
  assert!(!plain(&[(1u8, 2u16, 3u8)]));

  // The value is uninitialized where there is none, or shorter than the longest.
  assert!(!plain(&[None, Some(1u8)]));
  assert!(!plain(&[Uneven::Short(1), Uneven::Long(1), Uneven::None]));
  assert!(!plain(&[None, Some([true, false])]));
  assert!(!plain(&[None, NonZero::new(1u32).map(|word| (word, 1u32))]));
}

/// A struct with a rule, one with the same field and none, and enums of each.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
#[pun(assert(level != 3))]
struct Ruled {
  level: u8,
}

#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct Free {
  level: u8,
}

#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
enum HoldsRuled {
  Level(Ruled),
  Nothing(u8),
}

#[derive(Pun, Clone, Copy)]
#[repr(u8)]
enum HoldsFree {
  Level(Free),
  Nothing(u8),
}

#[test]
fn a_write_may_break_a_rule_in_an_enum_as_in_a_struct() {
  let mut ruled = Ruled { level: 1 };
  puns::pun_mut::<Ruled, Free>(&mut ruled).level = 3;
  assert_eq!(ruled, Ruled { level: 3 });
  let mut ruled = HoldsRuled::Level(Ruled { level: 1 });
  *puns::pun_mut::<HoldsRuled, HoldsFree>(&mut ruled) = HoldsFree::Level(Free { level: 3 });
  assert_eq!(ruled, HoldsRuled::Level(Ruled { level: 3 }));
  *puns::pun_mut::<HoldsRuled, HoldsFree>(&mut ruled) = HoldsFree::Nothing(3);
  assert_eq!(ruled, HoldsRuled::Nothing(3));
  // The rule of the target is checked all the same.
  let mut free = HoldsFree::Level(Free { level: 3 });
  assert!(puns::try_pun_mut::<HoldsFree, HoldsRuled>(&mut free).is_err());
}

/// Declares types of more parts than the default `recursion_limit`, 128, one for each name.
macro_rules! of_many_parts {
  ($($Name:ident)*) => {
    #[derive(Pun)]
    #[repr(u8)]
    enum ManyVariants {
      $($Name(bool),)*
    }

    /// The last field alone accepts a byte that is no `bool`.
    #[derive(Pun)]
    #[repr(C)]
    #[expect(non_snake_case, reason = "the names of the variants")]
    union ManyChoices {
      $($Name: bool,)*
      last: u8in<0, 7>,
    }

    #[derive(Pun)]
    #[repr(C)]
    #[expect(non_snake_case, reason = "the names of the variants")]
    struct ManyFields {
      $($Name: bool,)*
    }

    const MANY: usize = [$(stringify!($Name)),*].len();
  };
}

of_many_parts! {
  A0 A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15 A16 A17 A18 A19 A20 A21 A22 A23 A24 A25 A26
  A27 A28 A29 A30 A31 A32 A33 A34 A35 A36 A37 A38 A39 A40 A41 A42 A43 A44 A45 A46 A47 A48 A49 A50
  A51 A52 A53 A54 A55 A56 A57 A58 A59 A60 A61 A62 A63 A64 A65 A66 A67 A68 A69 A70 A71 A72 A73 A74
  A75 A76 A77 A78 A79 A80 A81 A82 A83 A84 A85 A86 A87 A88 A89 A90 A91 A92 A93 A94 A95 A96 A97 A98
  A99 A100 A101 A102 A103 A104 A105 A106 A107 A108 A109 A110 A111 A112 A113 A114 A115 A116 A117
  A118 A119 A120 A121 A122 A123 A124 A125 A126 A127 A128 A129 A130 A131 A132 A133 A134 A135 A136
  A137 A138 A139
}

#[test]
fn types_of_more_parts_than_the_recursion_limit_are_checked() {
  const { assert!(MANY > 128) };
  for tag in 0..=u8::MAX {
    let is_variant = usize::from(tag) < MANY;
    assert_eq!(puns::from_bytes::<ManyVariants>(&[tag, 1]).is_ok(), is_variant, "{tag}");
    assert!(puns::from_bytes::<ManyVariants>(&[tag, 2]).is_err(), "{tag}");
  }
  assert!(puns::from_bytes::<ManyChoices>(&[7]).is_ok());
  assert!(puns::from_bytes::<ManyChoices>(&[8]).is_err());
  let mut bytes = [1; MANY];
  assert!(puns::from_bytes::<ManyFields>(&bytes).is_ok());
  bytes[MANY - 1] = 2;
  let at = MANY - 1;
  assert_eq!(puns::from_bytes::<ManyFields>(&bytes).err(), Some(Error::Validity { at }));
}
