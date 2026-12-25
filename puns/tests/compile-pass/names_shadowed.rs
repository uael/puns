//! The code that the derive writes names each item by its whole path, and what it binds by names of
//! its own: every kind of type derives `Pun` in a module without the prelude where the names of the
//! primitive types mean another type, which has a static for each name that a pattern would take,
//! and has constants of its own with the names of those of `Pun`.

mod renamed {
  #![no_implicit_prelude]
  #![allow(dead_code, non_camel_case_types, non_upper_case_globals)]

  use ::core::{prelude::v1::derive, primitive as p};
  use ::puns::{InPlace, Pun, num::u16be};

  type bool = ();
  type char = ();
  type str = ();
  type u8 = ();
  type u16 = ();
  type u32 = ();
  type u64 = ();
  type u128 = ();
  type usize = ();
  type i8 = ();
  type i16 = ();
  type i32 = ();
  type i64 = ();
  type i128 = ();
  type isize = ();
  type f32 = ();
  type f64 = ();

  macro_rules! statics {
    ($($name:ident)*) => {$(static $name: p::u8 = 0;)*};
  }

  statics! {
    after base byte changed fields i id known memory merged p read sample samples start tags value
    values
  }

  #[derive(Pun)]
  #[repr(u8)]
  pub enum Kind {
    Request = 1,
    Answer = 2,
  }

  #[derive(Pun)]
  pub enum Order {
    Less,
    More,
  }

  /// Its variants have the names of the constants of `Pun`.
  #[derive(Pun)]
  #[repr(u8)]
  pub enum Constant {
    ID,
    LAYOUT,
    PROBE,
  }

  #[derive(Pun)]
  #[repr(C)]
  #[pun(size = 4 + be(2, 2usize), assert(version != b'!' && version < 200u8))]
  #[pun(get(odd: p::bool = version & 1 == 1))]
  pub struct Packet {
    #[pun(valid(1..=3, b'a'))]
    version: p::u8,
    flags: p::u8,
    length: u16be,
    #[pun(regions(kind: Kind = 1, rest))]
    pub data: [p::u8],
  }

  #[derive(Pun)]
  #[repr(C)]
  pub struct Table {
    count: p::u32,
    #[pun(pointer(values: [p::u16], len = count))]
    pub start: InPlace<p::i32>,
  }

  #[derive(Pun)]
  #[repr(C)]
  struct Name {
    length: p::u8,
    #[pun(len = length)]
    text: p::str,
  }

  #[derive(Pun)]
  struct Pair<T> {
    first: T,
    #[pun(valid(..10))]
    second: p::u16,
  }

  #[derive(Pun)]
  #[repr(transparent)]
  struct Wrapped(p::u32);

  #[derive(Pun)]
  #[repr(C)]
  union Word {
    bytes: [p::u8; 4],
    #[pun(valid(1..))]
    word: p::u32,
  }

  #[derive(Pun)]
  #[repr(u8)]
  pub enum Message {
    Empty,
    Byte(p::u8),
    Pair {
      #[pun(valid(1..=9))]
      first: p::u8,
      second: p::bool,
    },
  }

  #[derive(Pun)]
  #[repr(C)]
  enum Value {
    Letter(p::char),
    Number(p::f64),
  }

  #[derive(Pun)]
  enum Found {
    Byte(p::u8),
    Flag(p::bool),
  }

  #[derive(Pun)]
  pub enum Any<'a> {
    Packet(&'a Packet),
    Other(&'a [p::u8]),
  }

  #[derive(Pun)]
  enum Never {}

  macro_rules! constants {
    ($($(#[$generic:ident])? $ty:ty),* $(,)?) => {$(
      impl$(<$generic>)? $ty {
        pub const ID: p::u8 = 1;
        const LAYOUT: p::u8 = 2;
        const PROBE: p::u8 = 3;
      }
    )*};
  }

  constants! {
    Kind, Order, Packet, Table, Name, #[T] Pair<T>, Wrapped, Word, Message, Value, Found, Any<'_>,
    Never,
  }
}

use renamed::{Any, Kind, Message, Packet, Table};

fn main() {
  let bytes = [1, 0, 0, 2, 2, 9];
  let packet = puns::from_bytes::<Packet>(&bytes).unwrap();
  assert!(packet.odd() && matches!(packet.kind(), Ok(Kind::Answer)));
  assert_eq!(Packet::ID, 1);
  assert_eq!(packet.rest(), [9]);
  assert!(matches!(Any::from_bytes(&bytes), Ok(Any::Packet(_))));
  assert!(matches!(Any::from_bytes(&bytes[1..]), Ok(Any::Other(_))));

  // A count, then the distance to the values, which are after it.
  let words = [2, 8, 0x0007_0007];
  let (table, _) = puns::from_head::<Table>(puns::as_bytes::<[i32; 3]>(&words)).unwrap();
  assert_eq!(table.values(), [7, 7]);

  assert!(matches!(puns::from_bytes(&[2, 9, 1]), Ok(Message::Pair { .. })));
  assert!(puns::from_bytes::<Message>(&[2, 10, 1]).is_err());
}
