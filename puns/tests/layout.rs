//! The examples of the items of `puns::layout` that only the code of `#[derive(Pun)]` calls,
//! hidden from the documentation: each builds layouts by hand and checks what they say.

// Not for Miri: the layouts are constants, which the compiler evaluates, and the few checks at run
// time reach the unsafe code that the other test files run under Miri.
#![cfg(not(miri))]
#![expect(
  dead_code,
  unused_imports,
  clippy::items_after_statements,
  clippy::should_panic_without_expect,
  reason = "each test is an example of the documentation, read from top to bottom, which declares \
            what it explains whether or not it uses it"
)]

#[test]
fn sorted_ranges() {
  use puns::layout::sorted_ranges;

  assert_eq!(sorted_ranges([7, 1, 0, 2]), ([(0, 2), (7, 7), (0, 0), (0, 0)], 2));
}

#[test]
fn enum_type() {
  use core::mem::offset_of;

  use puns::layout::{Endian, Enum, Field, Layout, Spec, Variant};

  #[derive(Clone, Copy)]
  #[repr(u8)]
  enum Shape {
    Dot,
    Square(u16),
  }

  // The `repr(C)` structs of the variants that `repr(u8)` specifies: a tag, then fields.
  #[repr(C)]
  struct Dot(u8);
  #[repr(C)]
  struct Square(u8, u16);

  // The tags are 0 and 1.
  const TAG: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  const SIDE: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // The fields of each variant, from the start of the enum.
  const SQUARE_FIELDS: [Field; 1] = Layout::sort_fields([Field::new(offset_of!(Square, 1), &SIDE)]);
  const DOT: Layout = Layout::variant::<Shape>(&[]);
  const SQUARE: Layout = Layout::variant::<Shape>(&SQUARE_FIELDS);
  const VARIANTS: [Variant; 2] = [Variant::new(0, &DOT), Variant::new(1, &SQUARE)];
  const SHADOWS: [(usize, usize); 2] =
    [(size_of::<Dot>(), align_of::<Dot>()), (size_of::<Square>(), align_of::<Square>())];
  const SHAPE: Enum = Enum::new(&TAG, false, &SHADOWS, 0, &VARIANTS);
  const LAYOUT: Layout = Layout::enumeration::<Shape>(&SHAPE);

  assert_eq!((LAYOUT.size(), LAYOUT.align()), (size_of::<Shape>(), align_of::<Shape>()));
}

#[test]
fn enum_new() {
  use core::mem::offset_of;

  use puns::layout::{Endian, Enum, Field, Layout, Spec, Variant};

  #[derive(Clone, Copy)]
  #[repr(u8)]
  enum Shape {
    Dot,
    Square(u16),
  }

  // The `repr(C)` structs of the variants that `repr(u8)` specifies: a tag, then fields.
  #[repr(C)]
  struct Dot(u8);
  #[repr(C)]
  struct Square(u8, u16);

  // The tags are 0 and 1.
  const TAG: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  const SIDE: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // The fields of each variant, from the start of the enum.
  const SQUARE_FIELDS: [Field; 1] = Layout::sort_fields([Field::new(offset_of!(Square, 1), &SIDE)]);
  const DOT: Layout = Layout::variant::<Shape>(&[]);
  const SQUARE: Layout = Layout::variant::<Shape>(&SQUARE_FIELDS);
  const VARIANTS: [Variant; 2] = [Variant::new(0, &DOT), Variant::new(1, &SQUARE)];
  const SHADOWS: [(usize, usize); 2] =
    [(size_of::<Dot>(), align_of::<Dot>()), (size_of::<Square>(), align_of::<Square>())];
  const SHAPE: Enum = Enum::new(&TAG, false, &SHADOWS, 0, &VARIANTS);
  const LAYOUT: Layout = Layout::enumeration::<Shape>(&SHAPE);

  // Each variant has a tag of its own: which bytes are padding depends on it.
  assert!(!LAYOUT.is_plain());
}

#[test]
fn enum_fields() {
  use puns::layout::{Enum, Layout, Spec};

  // `#[repr(C, u8)] enum E { A(u8), B(u16) }`: the tag, then the fields of a variant, aligned
  // for the most aligned of the variants.
  const TAG: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  let shadows = [(size_of::<u8>(), align_of::<u8>()), (size_of::<u16>(), align_of::<u16>())];
  assert_eq!(Enum::fields(&TAG, &shadows), align_of::<u16>());
}

#[test]
fn variant() {
  use core::mem::offset_of;

  use puns::layout::{Endian, Enum, Field, Layout, Spec, Variant};

  #[derive(Clone, Copy)]
  #[repr(u8)]
  enum Shape {
    Dot,
    Square(u16),
  }

  // The `repr(C)` structs of the variants that `repr(u8)` specifies: a tag, then fields.
  #[repr(C)]
  struct Dot(u8);
  #[repr(C)]
  struct Square(u8, u16);

  // The tags are 0 and 1.
  const TAG: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  const SIDE: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // The fields of each variant, from the start of the enum.
  const SQUARE_FIELDS: [Field; 1] = Layout::sort_fields([Field::new(offset_of!(Square, 1), &SIDE)]);
  const DOT: Layout = Layout::variant::<Shape>(&[]);
  const SQUARE: Layout = Layout::variant::<Shape>(&SQUARE_FIELDS);
  const VARIANTS: [Variant; 2] = [Variant::new(0, &DOT), Variant::new(1, &SQUARE)];
  const SHADOWS: [(usize, usize); 2] =
    [(size_of::<Dot>(), align_of::<Dot>()), (size_of::<Square>(), align_of::<Square>())];
  const SHAPE: Enum = Enum::new(&TAG, false, &SHADOWS, 0, &VARIANTS);
  const LAYOUT: Layout = Layout::enumeration::<Shape>(&SHAPE);

  // A value of it exists: one of its variants has one.
  assert!(LAYOUT.is_inhabited());
}

#[test]
fn field() {
  use core::mem::offset_of;

  use puns::layout::{Field, Layout, Spec};

  #[repr(C)]
  struct Pair {
    low: u8,
    high: u16,
  }

  const LOW: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const HIGH: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  const FIELDS: [Field; 2] = Layout::sort_fields([
    Field::new(offset_of!(Pair, low), &LOW),
    Field::new(offset_of!(Pair, high), &HIGH),
  ]);
  // SAFETY: `Pair` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const PAIR: Layout = unsafe { Layout::structure::<Pair>(core::ptr::null(), &FIELDS, &[]) };

  assert_eq!((PAIR.size(), PAIR.align()), (size_of::<Pair>(), align_of::<Pair>()));
}

#[test]
fn field_new() {
  use puns::layout::{Field, Layout, Spec};

  #[repr(C)]
  struct Wrapper(u32);

  const VALUE: Layout = Layout::scalar::<u32>(Spec::any::<u32>());
  const FIELDS: [Field; 1] = [Field::new(0, &VALUE)];
  // SAFETY: `Wrapper` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const WRAPPER: Layout = unsafe { Layout::structure::<Wrapper>(core::ptr::null(), &FIELDS, &[]) };

  // Every byte is the field's: plain data, with nothing to check.
  assert!(WRAPPER.is_plain() && WRAPPER.is_free());
}

#[test]
fn field_restricted() {
  use puns::layout::{Field, Layout, Spec};

  #[repr(C)]
  struct Version(u8);

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const DIGIT: Layout = BYTE.restricted(&[(0, 9)]);
  const FIELDS: [Field; 1] = [Field::restricted(0, &DIGIT)];
  // SAFETY: `Version` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const VERSION: Layout = unsafe { Layout::structure::<Version>(core::ptr::null(), &FIELDS, &[]) };

  // Its byte is checked where a `Version` is made.
  assert!(!VERSION.is_free());
}

#[test]
fn layout() {
  use puns::layout::{Layout, Spec};

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const WORD: Layout = Layout::array(&BYTE, 4);

  assert_eq!((WORD.size(), WORD.align()), (4, 1));
  // Any 4 bytes are one.
  assert!(WORD.is_plain() && WORD.is_free());
}

#[test]
fn layout_scalar() {
  use puns::layout::{Endian, Layout, Spec};

  const HALF: Layout = Layout::scalar::<u16>(Spec::ranges::<u16>(Endian::NATIVE, &[(0, 0x7fff)]));
  assert_eq!((HALF.size(), HALF.align()), (size_of::<u16>(), align_of::<u16>()));
  // Some values of a `u16` are not values of `HALF`, so a check is needed.
  assert!(!HALF.is_free());
}

#[test]
fn layout_restricted() {
  use puns::layout::{Layout, Spec};

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  assert!(BYTE.is_free());
  assert!(!BYTE.restricted(&[(1, 9)]).is_free());
}

#[test]
#[should_panic]
fn layout_restricted_2() {
  use puns::layout::{Endian, Layout, Spec};

  // Not values of the scalar: it is 0 or 1.
  let bit = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  let _ = bit.restricted(&[(1, 2)]);
}

#[test]
fn layout_restricted_3() {
  use puns::Pun;

  #[derive(Pun, Clone, Copy)]
  #[repr(transparent)]
  struct Count(u16);

  #[derive(Pun)]
  #[repr(C)]
  struct Header {
    #[pun(valid(..=500))]
    count: Count,
  }

  assert!(puns::from_bytes::<Header>(&500u16.to_ne_bytes()).is_ok());
  assert!(puns::from_bytes::<Header>(&501u16.to_ne_bytes()).is_err());
}

#[test]
fn layout_pattern() {
  use puns::{
    Pun,
    layout::{Dfa, Layout},
  };

  /// Decimal digits.
  #[repr(transparent)]
  struct Digits([u8]);

  // SAFETY: `Digits` is a struct whose last field is a slice. The probe is that of a slice
  // of bytes, cast to `*const Digits` with an `as` cast, and has 3 bytes, a size that fits in
  // an `isize`.
  const DIGITS: Layout =
    unsafe { Layout::pattern::<Digits>(<[u8] as Pun>::PROBE as *const Digits, Dfa::DIGITS) };

  // Unsized: its size is where its bytes start.
  assert_eq!((DIGITS.size(), DIGITS.align()), (0, 1));
  assert!(!DIGITS.is_free());
}

#[test]
fn layout_padding() {
  use puns::layout::Layout;

  const PADDING: Layout = Layout::padding::<u32>();
  assert_eq!(PADDING.size(), size_of::<u32>());
  // Nothing to check, and nothing that is known to be initialized.
  assert!(PADDING.is_free() && !PADDING.is_plain());
}

#[test]
fn layout_is_free() {
  use puns::layout::{Endian, Layout, Spec};

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const BIT: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));

  assert!(BYTE.is_free() && Layout::array(&BYTE, 3).is_free());
  assert!(!BIT.is_free() && !Layout::array(&BIT, 3).is_free());
}

#[test]
fn layout_is_plain() {
  use core::mem::offset_of;

  use puns::layout::{Field, Layout, Spec};

  #[repr(C)]
  struct Padded {
    byte: u8,
    word: u32,
  }

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const WORD: Layout = Layout::scalar::<u32>(Spec::any::<u32>());
  const FIELDS: [Field; 2] = Layout::sort_fields([
    Field::new(offset_of!(Padded, byte), &BYTE),
    Field::new(offset_of!(Padded, word), &WORD),
  ]);
  // SAFETY: `Padded` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const PADDED: Layout = unsafe { Layout::structure::<Padded>(core::ptr::null(), &FIELDS, &[]) };

  assert!(WORD.is_plain());
  // Its bytes between the fields are padding, where `u32` is aligned to more than 1.
  assert_eq!(PADDED.is_plain(), align_of::<u32>() == 1);
}

#[test]
fn layout_array() {
  use puns::layout::{Layout, Spec};

  const WORD: Layout = Layout::scalar::<u32>(Spec::any::<u32>());
  const WORDS: Layout = Layout::array(&WORD, 3);
  assert_eq!((WORDS.size(), WORDS.align()), (size_of::<[u32; 3]>(), align_of::<u32>()));
}

#[test]
fn layout_slice() {
  use puns::{
    Pun,
    layout::{Layout, Spec},
  };

  const WORD: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // SAFETY: The probe is `<[u16] as Pun>::PROBE`, as `Layout::slice` requires.
  const WORDS: Layout = unsafe { Layout::slice::<u16>(<[u16] as Pun>::PROBE, &WORD) };

  // Unsized: its size is where its elements start.
  assert_eq!((WORDS.size(), WORDS.align()), (0, align_of::<u16>()));
  assert!(!WORDS.is_plain());
}

#[test]
fn layout_structure() {
  use core::mem::offset_of;

  use puns::layout::{Field, Layout, Op, Rule, Spec};

  #[repr(C)]
  struct Range {
    start: u8,
    end: u8,
  }

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const FIELDS: [Field; 2] = Layout::sort_fields([
    Field::new(offset_of!(Range, start), &BYTE),
    Field::new(offset_of!(Range, end), &BYTE),
  ]);
  // `start < end`.
  const OPS: [Op; 3] =
    [Op::load::<u8>(offset_of!(Range, start)), Op::load::<u8>(offset_of!(Range, end)), Op::Lt];
  const RULES: [Rule; 1] = [Rule::Assert(&OPS)];
  // SAFETY: `Range` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const RANGE: Layout = unsafe { Layout::structure::<Range>(core::ptr::null(), &FIELDS, &RULES) };

  assert_eq!(RANGE.size(), size_of::<Range>());
  // Any bytes are valid fields, but they may break the rule, so a check is needed.
  assert!(!RANGE.is_free());
}

#[test]
fn layout_variant() {
  use core::mem::offset_of;

  use puns::layout::{Endian, Enum, Field, Layout, Spec, Variant};

  #[derive(Clone, Copy)]
  #[repr(u8)]
  enum Shape {
    Dot,
    Square(u16),
  }

  // The `repr(C)` structs of the variants that `repr(u8)` specifies: a tag, then fields.
  #[repr(C)]
  struct Dot(u8);
  #[repr(C)]
  struct Square(u8, u16);

  // The tags are 0 and 1.
  const TAG: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  const SIDE: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // The fields of each variant, from the start of the enum.
  const SQUARE_FIELDS: [Field; 1] = Layout::sort_fields([Field::new(offset_of!(Square, 1), &SIDE)]);
  const DOT: Layout = Layout::variant::<Shape>(&[]);
  const SQUARE: Layout = Layout::variant::<Shape>(&SQUARE_FIELDS);
  const VARIANTS: [Variant; 2] = [Variant::new(0, &DOT), Variant::new(1, &SQUARE)];

  // As large as the enum. The bytes that the fields do not cover are padding.
  assert_eq!(SQUARE.size(), size_of::<Shape>());
  assert!(!SQUARE.is_plain());
}

#[test]
fn layout_enumeration() {
  use core::mem::offset_of;

  use puns::layout::{Endian, Enum, Field, Layout, Spec, Variant};

  #[derive(Clone, Copy)]
  #[repr(u8)]
  enum Shape {
    Dot,
    Square(u16),
  }

  // The `repr(C)` structs of the variants that `repr(u8)` specifies: a tag, then fields.
  #[repr(C)]
  struct Dot(u8);
  #[repr(C)]
  struct Square(u8, u16);

  // The tags are 0 and 1.
  const TAG: Layout = Layout::scalar::<u8>(Spec::ranges::<u8>(Endian::NATIVE, &[(0, 1)]));
  const SIDE: Layout = Layout::scalar::<u16>(Spec::any::<u16>());
  // The fields of each variant, from the start of the enum.
  const SQUARE_FIELDS: [Field; 1] = Layout::sort_fields([Field::new(offset_of!(Square, 1), &SIDE)]);
  const DOT: Layout = Layout::variant::<Shape>(&[]);
  const SQUARE: Layout = Layout::variant::<Shape>(&SQUARE_FIELDS);
  const VARIANTS: [Variant; 2] = [Variant::new(0, &DOT), Variant::new(1, &SQUARE)];
  const SHADOWS: [(usize, usize); 2] =
    [(size_of::<Dot>(), align_of::<Dot>()), (size_of::<Square>(), align_of::<Square>())];
  const SHAPE: Enum = Enum::new(&TAG, false, &SHADOWS, 0, &VARIANTS);
  const LAYOUT: Layout = Layout::enumeration::<Shape>(&SHAPE);

  // Its tag is checked.
  assert!(!LAYOUT.is_free());
}

#[test]
fn layout_is_specified() {
  use puns::Pun;

  #[derive(Pun)]
  #[repr(C)]
  struct Header {
    kind: u8,
    len: u16,
  }

  // `LAYOUT` is hidden, and read here only to show the answer.
  // `repr(C)` places the fields in order.
  assert!(Header::LAYOUT.is_specified());
  // The same bytes in either order of the fields.
  assert!(<(u8, u8)>::LAYOUT.is_specified());
  // The padding byte is before the `u16` or after it.
  assert!(!<(u8, u16)>::LAYOUT.is_specified());
}

#[test]
fn layout_uninhabited() {
  use core::convert::Infallible;

  use puns::layout::Layout;

  const NEVER: Layout = Layout::uninhabited::<Infallible>();
  assert!(!NEVER.is_inhabited());
  assert_eq!(NEVER.size(), 0);
}

#[test]
fn layout_is_inhabited() {
  use core::convert::Infallible;

  use puns::layout::Layout;

  const NEVER: Layout = Layout::uninhabited::<Infallible>();
  assert!(!Layout::array(&NEVER, 1).is_inhabited());
  // The empty array.
  assert!(Layout::array(&NEVER, 0).is_inhabited());
}

#[test]
fn layout_union() {
  use puns::{Pun, num::u8in};

  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  union Choice {
    flag: bool,
    small: u8in<0, 3>,
  }

  // As a target: one of its fields.
  assert!(puns::try_pun::<u8, Choice>(1).is_ok());
  assert!(puns::try_pun::<u8, Choice>(3).is_ok());
  assert!(puns::try_pun::<u8, Choice>(4).is_err());
}

#[test]
fn layout_sort_fields() {
  use core::mem::offset_of;

  use puns::layout::{Field, Layout, Spec};

  // With the `Rust` representation, `rustc` chooses the order of the fields.
  struct Mixed {
    narrow: u8,
    wide: u32,
  }

  const NARROW: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const WIDE: Layout = Layout::scalar::<u32>(Spec::any::<u32>());
  const FIELDS: [Field; 2] = Layout::sort_fields([
    Field::new(offset_of!(Mixed, narrow), &NARROW),
    Field::new(offset_of!(Mixed, wide), &WIDE),
  ]);
  // SAFETY: `Mixed` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const MIXED: Layout = unsafe { Layout::structure::<Mixed>(core::ptr::null(), &FIELDS, &[]) };

  assert_eq!(MIXED.size(), size_of::<Mixed>());
}

#[test]
fn layout_align() {
  use puns::layout::{Layout, Spec};

  const WORD: Layout = Layout::scalar::<u64>(Spec::any::<u64>());
  assert_eq!(WORD.align(), align_of::<u64>());
  assert_eq!(Layout::array(&WORD, 2).align(), align_of::<u64>());
}

#[test]
fn layout_size() {
  use puns::{
    Pun,
    layout::{Layout, Spec},
  };

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  assert_eq!(Layout::array(&BYTE, 5).size(), 5);
  // SAFETY: The probe is `<[u8] as Pun>::PROBE`, as `Layout::slice` requires.
  const BYTES: Layout = unsafe { Layout::slice::<u8>(<[u8] as Pun>::PROBE, &BYTE) };
  assert_eq!(BYTES.size(), 0);
}

#[test]
fn layout_holds_eager_aims() {
  use puns::{InPlace, Pun};

  #[derive(Pun)]
  #[repr(transparent)]
  struct Ptr {
    #[pun(pointer(u32 = off as u128))]
    off: InPlace<i32>,
  }

  // `LAYOUT` is hidden, and read here only to show the answer.
  assert!(<[Option<Ptr>; 2]>::LAYOUT.holds_eager_aims());
  assert!(!<(u32, u8)>::LAYOUT.holds_eager_aims());
}

#[test]
fn op() {
  use puns::layout::{Field, Layout, Op, Rule, Spec};

  #[repr(C)]
  struct Count(u8);

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const FIELDS: [Field; 1] = [Field::new(0, &BYTE)];
  const COUNT: Op = Op::load::<u8>(0);
  const RULES: [Rule; 1] = [Rule::Assert(&[
    // count != 0
    COUNT,
    Op::Lit(0),
    Op::Ne,
    Op::Shortcut { either: false, len: 4 },
    // count < 8
    COUNT,
    Op::Lit(8),
    Op::Lt,
    Op::Both,
  ])];
  // SAFETY: `Count` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const COUNTED: Layout = unsafe { Layout::structure::<Count>(core::ptr::null(), &FIELDS, &RULES) };

  // Its byte is of any value, but its rule is checked.
  assert!(COUNTED.is_plain() && !COUNTED.is_free());
}

#[test]
fn op_load() {
  use puns::{Pun, layout::Op, num::u16be};

  #[derive(Pun)]
  #[repr(transparent)]
  struct Port(u16be);

  assert_eq!(Op::load::<u16be>(4), Op::Load { offset: 4, size: 2, big: true, signed: false });
  // A struct that holds one integer is that integer.
  assert_eq!(Op::load::<Port>(4), Op::load::<u16be>(4));
}

#[test]
fn checksum() {
  use puns::Pun;

  /// Four bytes and their sum, modulo 256.
  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  #[pun(assert(sum(0, 4) % 256 == check))]
  struct Summed {
    data: [u8; 4],
    check: u8,
  }

  /// The Adler-32 of "Wikipedia".
  #[derive(Pun, Clone, Copy)]
  #[repr(C)]
  #[pun(assert(adler32(0, 9) == 0x11e6_0398))]
  struct Wikipedia([u8; 9]);

  assert!(puns::try_pun::<_, Summed>([1u8, 2, 3, 250, 0]).is_ok());
  assert!(puns::try_pun::<_, Summed>([1u8, 2, 3, 250, 1]).is_err());
  assert!(puns::try_pun::<_, Wikipedia>(*b"Wikipedia").is_ok());
  assert!(puns::try_pun::<_, Wikipedia>(*b"wikipedia").is_err());
}

#[test]
fn varint() {
  use puns::Pun;

  /// A kind, then the length of what follows in LEB128, then that.
  #[derive(Pun)]
  #[repr(C)]
  #[pun(size = 1 + leb128_len(1) + leb128(1))]
  struct Packet {
    kind: u8,
    rest: [u8],
  }

  /// A kind, then the length of what follows as QUIC writes it, then that.
  #[derive(Pun)]
  #[repr(C)]
  #[pun(size = 1 + quic_len(1) + quic(1))]
  struct Frame {
    kind: u8,
    rest: [u8],
  }

  let (packet, after) = puns::from_head::<Packet>(&[0x30, 2, 0xaa, 0xbb, 0xcc]).unwrap();
  assert_eq!((packet.rest.len(), after), (3, &[0xcc][..]));
  // Two bytes (`0b01` in the high bits of the first), whose value is 2.
  let (frame, after) = puns::from_head::<Frame>(&[7, 0x40, 2, 0xaa, 0xbb, 0xcc]).unwrap();
  assert_eq!((frame.rest.len(), after), (4, &[0xcc][..]));
}

#[test]
fn rule() {
  use core::mem::offset_of;

  use puns::layout::{Field, Layout, Op, Rule, Spec};

  #[repr(C)]
  struct Span {
    start: u8,
    end: u8,
  }

  const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
  const FIELDS: [Field; 2] = Layout::sort_fields([
    Field::new(offset_of!(Span, start), &BYTE),
    Field::new(offset_of!(Span, end), &BYTE),
  ]);
  // `end`, `start`, `-`, `2`, `>=`.
  const RULES: [Rule; 1] = [Rule::Assert(&[
    Op::load::<u8>(offset_of!(Span, end)),
    Op::load::<u8>(offset_of!(Span, start)),
    Op::Sub,
    Op::Lit(2),
    Op::Ge,
  ])];
  // SAFETY: `Span` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
  const SPAN: Layout = unsafe { Layout::structure::<Span>(core::ptr::null(), &FIELDS, &RULES) };

  // A check reads the rule.
  assert!(!SPAN.is_free());
}

#[test]
fn aim() {
  use puns::layout::{Aim, Check, Extent, Op, Start};

  // The pointee of a self-relative pointer: a `u64` at the address of the struct plus the `u32`
  // at its offset 0, checked with the struct.
  const AT: [Op; 1] = [Op::load::<u32>(0)];
  const POINTER: Aim = Aim::new::<u64>(Start::Stored(&AT), Extent::Pointee);

  // A region: as many bytes as the `u16` at offset 4 says, from the cursor, checked when read.
  const LEN: [Op; 1] = [Op::load::<u16>(4)];
  const REGION: Aim = Aim::new::<[u8]>(Start::Next(Check::Lazy), Extent::Bytes(&LEN));

  assert_eq!((POINTER.check(), REGION.check()), (Check::Eager, Check::Lazy));
}

#[test]
fn start() {
  use puns::layout::{Check, Op, Start};

  // At the address of the struct plus the `u32` at its offset 0.
  const AT: [Op; 1] = [Op::load::<u32>(0)];
  let pointer = Start::Stored(&AT);
  // Where the pointee before it ends, checked when it is read: a region.
  let region = Start::Next(Check::Lazy);
  assert!(matches!((pointer, region), (Start::Stored(_), Start::Next(Check::Lazy))));
}

#[test]
fn extent() {
  use puns::layout::{Extent, Op};

  // A pointee that is sized, or that stores its length.
  let stored = Extent::Pointee;
  // A pointee of as many elements as the `u16` at offset 4 of the struct says.
  const LEN: [Op; 1] = [Op::load::<u16>(4)];
  let length = Extent::Length(&LEN);
  // A pointee of as many bytes.
  let bytes = Extent::Bytes(&LEN);
  // A pointee that ends where the tail of the struct ends.
  let rest = Extent::Rest;
  assert!(matches!(
    (stored, length, bytes, rest),
    (Extent::Pointee, Extent::Length(_), Extent::Bytes(_), Extent::Rest)
  ));
}

#[test]
fn check() {
  use puns::layout::{Aim, Check, Extent, Start};

  // A region checked when it is read.
  let region = Aim::new::<[u8]>(Start::Next(Check::Lazy), Extent::Rest);
  assert_eq!(region.check(), Check::Lazy);
}

#[test]
fn aim_new() {
  use puns::layout::{Aim, Check, Extent, Op, Start};

  // The pointee of a self-relative pointer, a `u64` at the address of the struct plus the
  // `u32` at its offset 0.
  const AT: [Op; 1] = [Op::load::<u32>(0)];
  let _ = Aim::new::<u64>(Start::Stored(&AT), Extent::Pointee);
  // A list of 4 bytes at the same place.
  const FOUR: [Op; 1] = [Op::Lit(4)];
  let _ = Aim::new::<[u8]>(Start::Stored(&AT), Extent::Length(&FOUR));
}

#[test]
fn aim_shared() {
  use puns::layout::{Aim, Extent, Op, Start};

  const AT: [Op; 1] = [Op::load::<u32>(0)];
  const SHARED: Aim = Aim::new::<u64>(Start::Stored(&AT), Extent::Pointee).shared();
}

#[test]
fn aim_check() {
  use puns::layout::{Aim, Check, Extent, Op, Start};

  const AT: [Op; 1] = [Op::load::<u32>(0)];
  let pointer = Aim::new::<u64>(Start::Stored(&AT), Extent::Pointee);
  assert_eq!(pointer.check(), Check::Eager);
}
