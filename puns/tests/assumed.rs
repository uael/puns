//! Tests enums of the `Rust` representation whose layout `puns` assumes without the `unstable`
//! feature: `Option`, `Result`, and enums that derive `Pun`, through the same code.
//!
//! Each pun here compiles because the layout that `rustc` gives the enum is the one that `puns`
//! assumes, which is checked when the layout is built. What stays refused is in
//! `tests/compile-fail-kept/not_assumed.rs`.

use core::{convert::Infallible, mem::MaybeUninit, num::NonZero};

use puns::{
  Error, Pun, Scalar,
  layout::{Endian, Spec},
};

/// The layout that `puns` assumes of `Option<u16>`: a tag of 2 bytes, 0 for `None` and 1 for
/// `Some`, then the value, which `None` leaves uninitialized.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct RawOption {
  tag: u16,
  value: MaybeUninit<u16>,
}

/// The same, with a value that is always initialized.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Tagged {
  tag: u16,
  value: u16,
}

/// Two different `repr(C)` structs that hold an `Option<u16>` and a `RawOption` at offset 0.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct HoldsOption {
  part: Option<u16>,
  rest: u16,
}

#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct HoldsRaw {
  part: RawOption,
  rest: u16,
}

/// No variant has a niche: a tag of 1 byte, the alignment of `u8`, the least of the fields.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
enum Shape {
  Dot,
  Square(u16),
  Byte(u8),
}

/// A value aligned to more than any integer: a tag of 1 byte in its `Option`, then 63 of padding.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C, align(64))]
struct Line([u8; 64]);

/// The layout that `puns` assumes of `Option<Line>`.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct RawLine {
  tag: u8,
  line: MaybeUninit<Line>,
}

#[derive(Pun, Clone, Copy, Debug, PartialEq)]
enum Access {
  Read(Line),
  Write(Line),
}

/// A value aligned to 8, as a `u64` is on most targets, but not on `i686`.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C, align(8))]
struct Eight([u8; 8]);

/// A niche: `Free` is the value 0 of the `NonZero`.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
enum Ticket {
  Free,
  Paid(NonZero<u32>),
}

/// Two niches with as many free values: the first one holds the tag of an `Option`.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Edge {
  from: NonZero<u32>,
  to: NonZero<u32>,
}

/// The same, where the first niche is not at the start: the last one is no farther from it than the
/// first is from the end.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Early {
  before: u8,
  first: bool,
  last: bool,
  after: [u8; 3],
}

/// The same, where the last niche is farther from the start than the first is from the end: `rustc`
/// takes the last one.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Late {
  before: u8,
  first: bool,
  last: bool,
}

/// The same, where the last field may be unsized: `rustc` takes the first one, so that the layout
/// does not depend on whether it is.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Unsizable<T: ?Sized> {
  before: u8,
  first: bool,
  last: T,
}

#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Holder(u8, Late);

/// Two niches with one free value each, of different sizes.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Uneven {
  byte: NonZero<u8>,
  word: NonZero<u16>,
}

/// Equal niches at two depths.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct Path(Edge, [Edge; 2]);

/// An enum without fields, of the `Rust` representation: a byte, 0, 1 or 2.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
enum Color {
  Red,
  Green,
  Blue,
}

/// A variant of two fields that every order puts at the same bytes.
#[derive(Pun, Clone, Copy, Debug, PartialEq)]
enum Pair {
  Both(u8, u8),
  Neither,
}

/// A `u32` stored little-endian, never zero, declared by hand, as the stored offsets of `nearest`
/// are: its bytes are a `NonZero<u32>`, which its `Spec` declares, so `rustc` gives its `Option`
/// the niche zero.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(transparent)]
struct U32le(NonZero<u32>);

impl U32le {
  fn new(value: u32) -> Option<Self> {
    NonZero::new(value.to_le()).map(Self)
  }

  const fn get(self) -> u32 {
    u32::from_le(self.0.get())
  }
}

// SAFETY: `U32le` is `repr(transparent)` over a `NonZero<u32>`, so it has its size, and its values
// are every 4 bytes but zeros, which are exactly the values that `SPEC` accepts, read
// little-endian. It holds no `UnsafeCell`. Its bytes are a `NonZero<u32>`, as `stored_as` declares.
unsafe impl Scalar for U32le {
  const SPEC: Spec =
    Spec::ranges::<U32le>(Endian::Little, &[(1, u32::MAX as u128)]).stored_as::<NonZero<u32>>();
}

/// Two `repr(C)` structs with the layout that `puns` assumes of an `Option<U32le>` at offset 0.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct HoldsOffset {
  offset: Option<U32le>,
  len: u32,
}

#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct HoldsBytes {
  offset: [u8; 4],
  len: u32,
}

/// An `i32` stored little-endian, never zero, as `nearest` stores one: a packed struct of a
/// `NonZero<i32>`, aligned to 1, whose `Option` keeps the niche of the `NonZero`.
#[derive(Clone, Copy)]
#[repr(C, packed)]
struct I32Le(NonZero<i32>);

impl I32Le {
  fn new(value: i32) -> Option<Self> {
    NonZero::new(value.to_le()).map(Self)
  }

  const fn get(self) -> i32 {
    i32::from_le(self.0.get())
  }
}

// SAFETY: `I32Le` is a packed struct of a `NonZero<i32>` alone, so it has its size, and its
// values are every 4 bytes but zeros, which are exactly the values that `SPEC` accepts, read
// little-endian. It holds no `UnsafeCell`. Its bytes are a `NonZero<i32>`, as `stored_as`
// declares, of a greater alignment than its own.
unsafe impl Scalar for I32Le {
  const SPEC: Spec = Spec::ranges::<I32Le>(Endian::Little, &[(1, u32::MAX as u128)])
    .not_a_number()
    .stored_as::<NonZero<i32>>();
}

/// A `u32` that is never zero, aligned to 4, whose bytes are declared as an `I32Le`, aligned to 1.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Word(NonZero<u32>);

// SAFETY: `Word` is `repr(transparent)` over a `NonZero<u32>`, so it has its size, and its values
// are every 4 bytes but zeros, which `SPEC` accepts. It holds no `UnsafeCell`. Its bytes are the
// bytes of an `I32Le`, every 4 bytes but zeros, as `stored_as` declares.
unsafe impl Scalar for Word {
  const SPEC: Spec =
    Spec::ranges::<Word>(Endian::NATIVE, &[(1, u32::MAX as u128)]).stored_as::<I32Le>();
}

/// Two `repr(C)` structs with the layout that `puns` assumes of an `Option<I32Le>` at offset 0.
#[derive(Pun, Clone, Copy)]
#[repr(C)]
struct HoldsPacked {
  offset: Option<I32Le>,
  kind: u8,
}

#[derive(Pun, Clone, Copy, Debug, PartialEq)]
#[repr(C)]
struct HoldsFive {
  offset: [u8; 4],
  kind: u8,
}

#[test]
fn option_of_a_type_without_niche_is_a_tag_then_the_value() {
  // Proven: every `Option<u16>` is a `RawOption`, in every layout that `puns` assumes.
  let raw: RawOption = puns::pun(Some(7u16));
  assert_eq!(raw.tag, 1);
  // SAFETY: `Some` initializes the value.
  assert_eq!(unsafe { raw.value.assume_init() }, 7);
  assert_eq!(puns::pun::<Option<u16>, RawOption>(None).tag, 0);
  // Checked: the tag is 0 or 1.
  assert_eq!(puns::try_pun::<Tagged, Option<u16>>(Tagged { tag: 1, value: 9 }), Ok(Some(9)));
  assert_eq!(puns::try_pun::<Tagged, Option<u16>>(Tagged { tag: 0, value: 9 }), Ok(None));
  assert_eq!(
    puns::try_pun::<Tagged, Option<u16>>(Tagged { tag: 2, value: 9 }),
    Err(Error::Validity { at: 0 })
  );
  // From bytes, in the byte order of the target.
  let mut bytes = [0u16; 2];
  bytes[0] = 1;
  bytes[1] = 0x1234;
  assert_eq!(puns::from_bytes::<Option<u16>>(puns::as_bytes(&bytes)), Ok(&Some(0x1234)));
}

#[test]
fn a_tag_before_an_alignment_of_no_integer_is_one_byte() {
  let line = Line([7; 64]);
  let raw: RawLine = puns::pun(Some(line));
  assert_eq!(raw.tag, 1);
  // SAFETY: `Some` initializes the value.
  assert_eq!(unsafe { raw.line.assume_init() }, line);
  assert_eq!(puns::pun::<Option<Line>, RawLine>(None).tag, 0);
  // Checked: the bytes after the tag are padding, so any are accepted.
  let mut lines = [Line([9; 64]), line];
  lines[0].0[0] = 1;
  assert_eq!(puns::try_pun::<[Line; 2], Option<Line>>(lines), Ok(Some(line)));
  assert_eq!(puns::try_pun::<[Line; 2], Access>(lines), Ok(Access::Write(line)));
  lines[0].0[0] = 2;
  assert_eq!(puns::try_pun::<[Line; 2], Access>(lines), Err(Error::Validity { at: 0 }));
  // The least alignment is that of the `u32`s, though they have no byte: a tag of 4 bytes.
  let mut words = [0u32; 16];
  words[0] = 1;
  assert_eq!(puns::try_pun::<[u32; 16], Result<[Line; 0], [u32; 0]>>(words), Ok(Err([])));
  // A tag of 8 bytes where a `u64` is aligned to 8, and of 1 byte elsewhere.
  #[cfg(target_endian = "little")]
  assert_eq!(
    puns::try_pun::<[Eight; 2], Option<Eight>>([Eight([1, 0, 0, 0, 0, 0, 0, 0]), Eight([9; 8])]),
    Ok(Some(Eight([9; 8])))
  );
}

#[test]
fn a_part_that_is_an_option_is_compared_by_its_layout() {
  // The same layout at the same place, though not the same type.
  let held: HoldsRaw = puns::pun(HoldsOption { part: Some(3), rest: 4 });
  assert_eq!((held.part.tag, held.rest), (1, 4));
  let raw: RawOption = puns::head(HoldsOption { part: None, rest: 4 });
  assert_eq!(raw.tag, 0);
}

#[test]
fn option_of_a_type_with_a_niche_takes_a_value_outside_it() {
  // `None` is 2, after the values of `bool`.
  assert_eq!(puns::try_pun::<u8, Option<bool>>(2), Ok(None));
  assert_eq!(puns::try_pun::<u8, Option<bool>>(1), Ok(Some(true)));
  assert!(matches!(puns::try_pun::<u8, Option<bool>>(3), Err(Error::Validity { .. })));
  assert_eq!(puns::pun::<bool, Option<bool>>(false), Some(false));
  // `None` of `Option<Option<bool>>` is 255, before them.
  assert_eq!(puns::try_pun::<u8, Option<Option<bool>>>(255), Ok(None));
  assert_eq!(puns::try_pun::<u8, Option<Option<bool>>>(2), Ok(Some(None)));
  // `None` of `Option<char>` is `u32::MAX`.
  assert_eq!(puns::try_pun::<u32, Option<char>>(u32::MAX), Ok(None));
  assert_eq!(puns::try_pun::<u32, Option<char>>(0x41), Ok(Some('A')));
  assert!(matches!(puns::try_pun::<u32, Option<char>>(0xD800), Err(Error::Validity { .. })));
}

#[test]
fn the_first_of_equal_niches_holds_the_tag() {
  // Of a tuple, whichever field is first.
  assert_eq!(puns::try_pun::<[u8; 2], Option<(bool, bool)>>([2, 1]), Ok(None));
  assert!(puns::try_pun::<[u8; 2], Option<(bool, bool)>>([1, 2]).is_err());
  let edge = |from, to| Edge { from: NonZero::new(from).unwrap(), to: NonZero::new(to).unwrap() };
  assert_eq!(puns::try_pun::<[u32; 2], Option<Edge>>([0, 7]), Ok(None));
  assert_eq!(puns::try_pun::<[u32; 2], Option<Edge>>([3, 7]), Ok(Some(edge(3, 7))));
  assert_eq!(puns::try_pun::<[u32; 2], Option<Edge>>([3, 0]), Err(Error::Validity { at: 4 }));
  assert_eq!(puns::try_pun::<[u32; 6], Option<Path>>([0, 1, 1, 1, 1, 1]), Ok(None));
  let path = Path(edge(1, 2), [edge(3, 4), edge(5, 6)]);
  assert_eq!(puns::try_pun::<[u32; 6], Option<Path>>([1, 2, 3, 4, 5, 6]), Ok(Some(path)));

  let early = Early { before: 9, first: true, last: false, after: [7; 3] };
  assert_eq!(puns::try_pun::<[u8; 6], Option<Early>>([9, 1, 0, 7, 7, 7]), Ok(Some(early)));
  assert_eq!(puns::try_pun::<[u8; 6], Option<Early>>([9, 2, 0, 7, 7, 7]), Ok(None));
  assert!(puns::try_pun::<[u8; 6], Option<Early>>([9, 0, 2, 7, 7, 7]).is_err());

  let uneven = Uneven { byte: NonZero::new(1).unwrap(), word: NonZero::new(0x0202).unwrap() };
  assert_eq!(puns::try_pun::<[u8; 4], Option<Uneven>>([1, 9, 2, 2]), Ok(Some(uneven)));
  assert_eq!(puns::try_pun::<[u8; 4], Option<Uneven>>([0, 9, 2, 2]), Ok(None));
  assert!(puns::try_pun::<[u8; 4], Option<Uneven>>([1, 9, 0, 0]).is_err());
}

#[test]
fn the_last_of_equal_niches_holds_the_tag_where_rustc_takes_it() {
  let late = Late { before: 9, first: true, last: false };
  assert_eq!(puns::try_pun::<[u8; 3], Option<Late>>([9, 1, 0]), Ok(Some(late)));
  assert_eq!(puns::try_pun::<[u8; 3], Option<Late>>([9, 0, 2]), Ok(None));
  assert!(puns::try_pun::<[u8; 3], Option<Late>>([9, 2, 0]).is_err());

  let unsizable = Unsizable { before: 9, first: true, last: false };
  assert_eq!(puns::try_pun::<[u8; 3], Option<Unsizable<bool>>>([9, 1, 0]), Ok(Some(unsizable)));
  assert_eq!(puns::try_pun::<[u8; 3], Option<Unsizable<bool>>>([9, 2, 0]), Ok(None));
  assert!(puns::try_pun::<[u8; 3], Option<Unsizable<bool>>>([9, 0, 2]).is_err());

  // The niche of what holds the struct: an enum, the first element of an array, a struct.
  assert_eq!(puns::try_pun::<[u8; 3], Option<Option<Late>>>([9, 0, 255]), Ok(None));
  assert_eq!(puns::try_pun::<[u8; 3], Option<Option<Late>>>([9, 0, 2]), Ok(Some(None)));
  assert_eq!(puns::try_pun::<[u8; 6], Option<[Late; 2]>>([9, 0, 2, 9, 9, 9]), Ok(None));
  assert_eq!(puns::try_pun::<[u8; 4], Option<Holder>>([9, 9, 0, 2]), Ok(None));
}

/// An enum with a variant that only some of its types have.
#[derive(Pun, Clone, Copy)]
#[repr(u8)]
enum Step<W> {
  Return(u8),
  Wait(W),
}

/// Returns `size_of::<T>()` bytes of `0xAA` in which the tag of the `V`th variant of `T` is set.
fn marked<T: Pun, const V: usize, const N: usize>() -> [u8; N] {
  const { assert!(N == size_of::<T>()) };
  let mut bytes = [0xAA; N];
  // SAFETY: `bytes` is valid for writes of its `N` bytes, the size of `T`, asserted above. They are
  // read as bytes only.
  unsafe { puns::set_variant::<T, V>(bytes.as_mut_ptr().cast()) };
  bytes
}

#[test]
fn a_variant_is_set_by_its_tag_alone() {
  // A tag of its own.
  let [zero, one] = 1u16.to_be_bytes();
  let some = if cfg!(target_endian = "little") { [one, zero] } else { [zero, one] };
  assert_eq!(marked::<Option<u16>, 0, 4>(), [0, 0, 0xAA, 0xAA]);
  assert_eq!(marked::<Option<u16>, 1, 4>(), [some[0], some[1], 0xAA, 0xAA]);
  assert_eq!(marked::<Shape, 2, 4>(), [2, 0xAA, 0xAA, 0xAA]);
  // A niche: the fields of the variant that holds it are its tag.
  assert_eq!(marked::<Option<bool>, 0, 1>(), [2]);
  assert_eq!(marked::<Option<bool>, 1, 1>(), [0xAA]);
  assert_eq!(marked::<Option<Edge>, 0, 8>(), [0, 0, 0, 0, 0xAA, 0xAA, 0xAA, 0xAA]);
  assert_eq!(marked::<Option<Early>, 0, 6>(), [0xAA, 2, 0xAA, 0xAA, 0xAA, 0xAA]);
  assert_eq!(marked::<Option<Late>, 0, 3>(), [0xAA, 0xAA, 2]);
  assert_eq!(marked::<Option<U32le>, 0, 4>(), [0; 4]);
  // One variant has values: no tag.
  assert_eq!(marked::<Result<u32, Infallible>, 0, 4>(), [0xAA; 4]);
  // No value is the variant, which generic code names all the same: nothing is written.
  assert_eq!(marked::<Result<u32, Infallible>, 1, 4>(), [0xAA; 4]);
  assert_eq!(marked::<Step<Infallible>, 0, 2>(), [0, 0xAA]);
  assert_eq!(marked::<Step<Infallible>, 1, 2>(), [0xAA; 2]);
  assert_eq!(marked::<Step<u8>, 1, 2>(), [1, 0xAA]);
}

#[test]
fn results_are_assumed_too() {
  // A tag of 1 byte, the alignment of `u8`, then each field where its alignment allows: `Ok` at 4,
  // `Err` at 1.
  let ok: [u32; 2] = puns::pun([0u8, 0, 0, 0, 7, 0, 0, 0]);
  let err: [u32; 2] = puns::pun([1u8, 5, 0, 0, 0, 0, 0, 0]);
  let value = u32::from_ne_bytes([7, 0, 0, 0]);
  assert_eq!(puns::from_bytes::<Result<u32, u8>>(puns::as_bytes(&ok)), Ok(&Ok(value)));
  assert_eq!(puns::from_bytes::<Result<u32, u8>>(puns::as_bytes(&err)), Ok(&Err(5)));
  // The niche of `char` holds `Err(())`.
  assert_eq!(puns::try_pun::<u32, Result<char, ()>>(u32::MAX), Ok(Err(())));
  // A variant without values is not laid out: `Result<u32, Infallible>` is its `u32`.
  assert_eq!(puns::pun::<u32, Result<u32, Infallible>>(5), Ok(5));
}

#[test]
fn derived_enums_are_assumed_too() {
  // Proven both ways: every `u32` is a `Ticket`, `Free` is 0.
  assert_eq!(puns::pun::<u32, Ticket>(0), Ticket::Free);
  assert_eq!(puns::pun::<Ticket, u32>(Ticket::Paid(NonZero::new(8).unwrap())), 8);
  // A tag, then the field. `Shape` is aligned to 2.
  let shape = |bytes: [u8; 4]| -> Result<Shape, Error> {
    let aligned: [u16; 2] = puns::pun(bytes);
    puns::from_bytes::<Shape>(puns::as_bytes(&aligned)).copied()
  };
  assert_eq!(shape([0, 0, 0, 0]), Ok(Shape::Dot));
  assert_eq!(shape([2, 9, 0, 0]), Ok(Shape::Byte(9)));
  assert!(matches!(shape([3, 0, 0, 0]), Err(Error::Validity { .. })));
  // An enum without fields.
  assert_eq!(puns::from_bytes::<Color>(&[2]), Ok(&Color::Blue));
  assert!(matches!(puns::from_bytes::<Color>(&[3]), Err(Error::Validity { .. })));
  assert_eq!(puns::pun::<Color, u8>(Color::Green), 1);
  // Which field holds which byte depends on the order that `rustc` chose, but not whether the
  // bytes are a `Pair`.
  assert!(matches!(puns::from_bytes::<Pair>(&[0, 4, 4]), Ok(&Pair::Both(4, 4))));
  assert_eq!(puns::from_bytes::<Pair>(&[1, 4, 4]), Ok(&Pair::Neither));
  assert!(matches!(puns::from_bytes::<Pair>(&[2, 4, 4]), Err(Error::Validity { .. })));
}

#[test]
fn a_scalar_declared_by_hand_gives_its_niche() {
  // Proven: an `Option<U32le>` is 4 bytes, `None` the zeros, and so is a holder of one.
  assert_eq!(puns::pun::<Option<U32le>, [u8; 4]>(U32le::new(0x0102_0304)), [4, 3, 2, 1]);
  assert_eq!(puns::pun::<Option<U32le>, [u8; 4]>(None), [0; 4]);
  let held = HoldsOffset { offset: U32le::new(9), len: 3 };
  let bytes = HoldsBytes { offset: [9, 0, 0, 0], len: 3 };
  assert_eq!(puns::pun::<HoldsOffset, HoldsBytes>(held), bytes);
  let empty = HoldsBytes { offset: [0; 4], len: 3 };
  from_bytes(bytes, empty);
}

/// Reads `bytes` and `empty` as holders of an `Option<U32le>`: `Some(9)` and `None`.
///
/// Where the byte order of the target is little-endian, every 4 bytes are an `Option<U32le>`,
/// proven: the niche is the zeros, and the other values are those of `Some`. Where it is
/// big-endian, the analysis does not relate the values of the tag, in the byte order of the
/// target, to those of the field, little-endian, so it checks them.
fn from_bytes(bytes: HoldsBytes, empty: HoldsBytes) {
  #[cfg(target_endian = "little")]
  let (some, none): (HoldsOffset, HoldsOffset) = (puns::pun(bytes), puns::pun(empty));
  #[cfg(target_endian = "big")]
  let (some, none): (HoldsOffset, HoldsOffset) =
    (puns::try_pun(bytes).unwrap(), puns::try_pun(empty).unwrap());
  assert_eq!((some.offset.map(U32le::get), some.len), (Some(9), 3));
  assert_eq!((none.offset, none.len), (None, 3));
}

#[test]
fn a_declared_type_may_be_more_or_less_aligned_than_the_scalar() {
  // `I32Le` is aligned to 1, its `NonZero<i32>` to 4: `None` is the zeros, 4 bytes, proven.
  assert_eq!((size_of::<Option<I32Le>>(), align_of::<Option<I32Le>>()), (4, 1));
  assert_eq!(puns::pun::<Option<I32Le>, [u8; 4]>(None), [0; 4]);
  assert_eq!(puns::pun::<Option<I32Le>, [u8; 4]>(I32Le::new(-2)), [0xfe, 0xff, 0xff, 0xff]);
  let held = HoldsPacked { offset: I32Le::new(5), kind: 1 };
  assert_eq!(
    puns::pun::<HoldsPacked, HoldsFive>(held),
    HoldsFive { offset: [5, 0, 0, 0], kind: 1 }
  );
  #[cfg(target_endian = "little")]
  let back: HoldsPacked = puns::pun(HoldsFive { offset: [0xfe, 0xff, 0xff, 0xff], kind: 2 });
  #[cfg(target_endian = "big")]
  let back: HoldsPacked =
    puns::try_pun(HoldsFive { offset: [0xfe, 0xff, 0xff, 0xff], kind: 2 }).unwrap();
  assert_eq!((back.offset.map(I32Le::get), back.kind), (Some(-2), 2));
  // `Word` is aligned to 4, the `I32Le` that it declares to 1.
  assert_eq!(puns::pun::<Option<Word>, u32>(None), 0);
  assert_eq!(puns::pun::<u32, Option<Word>>(0).map(|word| word.0.get()), None);
}
