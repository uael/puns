# The language of rules

Binary formats store relations in their headers: the length of what follows, the kind of a message,
a checksum of the data. The *rules* of a struct state them:

```rust
use puns::{Pun, num::u16be};

/// A message: its kind, the length of its data, then the data.
#[derive(Pun)]
#[repr(C)]
#[pun(assert(kind < 4))]
struct Message {
  kind: u8,
  length: u16be,
  #[pun(len = length)]
  data: [u8],
}

let message = puns::from_bytes::<Message>(&[1, 0, 2, 7, 9]).unwrap();
assert_eq!(&message.data, &[7, 9]);
// A kind of 4, then a length of 3 before two bytes.
assert!(puns::from_bytes::<Message>(&[4, 0, 2, 7, 9]).is_err());
assert!(puns::from_bytes::<Message>(&[1, 0, 3, 7, 9]).is_err());
```

Five attributes of the derive take rules:

| Attribute | On | What the rule gives |
|---|---|---|
| [`size`][macro@Pun#size] | the struct | the [extent][layouts#padding-and-extent] of a value |
| [`assert`][macro@Pun#assert] | the struct | a condition, such as a checksum |
| [`len`][macro@Pun#len] | the last field | the length of the trailing slice |
| [`regions`][macro@Pun#regions] | the last field | the size of each [region][aims#regions] |
| [`pointer`][macro@Pun#pointer] | a field | the place of a [pointee][aims] |

A rule is a [requirement][how_puns_decides#requirements], except an eager [aim][aims], which is a
guarantee ([Eager aims][soundness#eager-aims]). It is checked when a value is made from another
type, as by [`try_pun`] or [`from_head`], unless the source proves it.

A rule is written as a Rust expression over the fields of its struct, constants, and the bytes of
the value, with operators, `if`, blocks of `let`s and the [functions](#functions) below. It calls no
other function, except in a [constant](#literals-constants-and-operators), since its check is
generic `const fn` code ([Limits of Rust][rust_version_and_targets#limits-of-rust]).

## Values and types

A rule means what the same Rust expression would mean if every integer were a `u128` and overflow
checks were on ([How a rule fails](#how-a-rule-fails)). An expression that would mean something else
is refused. The one exception is `size_of_val(self)` ([Fields in a rule](#fields-in-a-rule)).

Rules are typed as in Rust. An `assert` is a `bool`, and a `size`, a `len`, a region or an aim is an
integer. So `flags & 1` is not an assertion, but `flags & 1 != 0` is.

## Fields in a rule

A rule names a field as `name` or `self.name` (`self.0` in a tuple struct). The field is an integer,
such as a `u8`, a `u16be` or a `NonZero<u32>`, or a sized struct whose only field with a size is
such an integer, as large as the struct. The functions `le` and `be` read the bytes of any other
field, such as a field of a field or an element of an array.

A signed integer is named only under a cast, as `off as u128`, which sign-extends it, so that
`-1 as u128` is `u128::MAX`. A floating-point number, a `bool`, a `char` or an enum is refused,
since its bits are not its value. So is a signed field without its cast:

```rust,compile_fail,E0080
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(assert(level < 8))] // Refused: a negative `i8` is not a `u128`.
struct Level {
  level: i8,
}
let _ = puns::from_bytes::<Level>(&[1]);
```

```text
error[E0080]: evaluation panicked: a rule reads the unsigned integer fields of its
struct, and this field is not one: read a signed integer under a cast
(`field as u128`), which sign-extends it, and the bytes of a floating-point number,
a `bool`, a `char` or an enum with `le(offset, size)` or `be(offset, size)`
```

Under a cast, a level of -1 is not less than 8:

```rust
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(assert((level as u128) < 8))]
struct Level {
  level: i8,
}

assert!(puns::from_bytes::<Level>(&[7]).is_ok());
assert!(puns::from_bytes::<Level>(&[(-1i8).cast_unsigned()]).is_err());
```

`size_of_val(self)` is the [extent][layouts#padding-and-extent] of the value, which leaves out the
padding after the trailing slice that Rust's `size_of_val` counts. A `size` or `len` rule cannot
read it, since it defines it, and the derive reports one that does.

## Literals, constants and operators

Besides its fields, a rule is made of:

- **Literals**: unsigned integers (`1`, `1u8`), bytes (`b'a'`), `true` and `false`. A
  floating-point, negative, signed or `char` literal is refused, since it would mean something else
  as a `u128`.
- **Constants** of an unsigned integer type. A constant is any expression that names no field, `let`
  or walk, and Rust computes it as written: `MAX_LEN`, `size_of::<Header>()`,
  `offset_of!(Self, field)`, a const parameter `N`, a cast of a constant (`-1i8 as u8`,
  `'a' as u32`), or `self::f(3)` for a `const fn f`. Name such a function by its path, since `f(3)`
  is taken for a [function of rules](#functions), and refused if it is not one. Cast a `bool`, as in
  `STRICT as u8 != 0`.
- **Operators**: `+ - * / % & | ^ << >> == != < <= > >= && || !`. On an integer, `!` is a bitwise
  not (`!3` is `0xffff..fffc`), and on a `bool` a logical not.
- **Casts**: `as u8`, `as u16`, `as u32`, `as u64` and `as usize` keep the low bits, with the width
  of `usize` on the target. `as u128` keeps them all, and `true as u8` is `1`. A cast to another
  type is refused.
- **Blocks**: `{ let a = EXPR; EXPR }`, where `let name: u128` and `let name: bool` state the type.
- **Choices**: `if EXPR { EXPR } else { EXPR }`.

## How a rule fails

Where Rust would panic with overflow checks, the rule fails, in every build profile. That is on an
overflow of `+`, `-` or `*`, a division or remainder by zero, a shift by 128 or more, and a read or
a range outside the value. The first failure stops the evaluation, and the error does not say which
rule failed ([`Error::Validity`]):

```rust
use puns::Pun;

#[derive(Pun, Clone, Copy)]
#[repr(C)]
#[pun(assert(end - start >= 2))]
struct Span {
  start: u8,
  end: u8,
}

assert!(puns::try_pun::<_, Span>([1u8, 3]).is_ok());
assert!(puns::try_pun::<_, Span>([1u8, 2]).is_err());
// `end - start` would overflow: where Rust panics, the rule fails.
assert!(puns::try_pun::<_, Span>([3u8, 1]).is_err());
```

`<<` drops the bits that it shifts out, so `(1 << 127) << 1` is `0`.

As in Rust, the right side of `&&` and `||`, and the branch of an `if` that is not taken, are not
computed. So `kind != 7 || be(40, 2) == 0` holds for a short value of another kind, while
`be(40, 2) == 0 || kind != 7` fails. A `let` is always computed, and a block fails if one of its
`let`s fails.

## Reading the bytes of the value

A rule can read the bytes of the value with the [functions](#functions), whose offsets count from
the start of the value. An MQTT packet, whose length is a LEB128 after its first byte, is
`size = 1 + leb128_len(1) + leb128(1)`. A WebSocket frame from a server gives its length in 7, 16 or
64 bits ([`transport.rs`] adds the key of a masked frame):

```rust
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(size = 2 + if length & 0x7f == 126 {
  2 + be(2, 2)
} else if length & 0x7f == 127 {
  8 + be(2, 8)
} else {
  length & 0x7f
})]
struct Frame {
  head: u8,
  length: u8,
  rest: [u8],
}

// A frame of 2 bytes of text, then the first byte of the next frame.
let (frame, next) = puns::from_head::<Frame>(&[0x81, 2, b'h', b'i', 0x81]).unwrap();
assert_eq!((&frame.rest, next), (&b"hi"[..], &[0x81][..]));
// A length of 126 says that the length is in the next two bytes.
let mut long = [0; 4 + 300];
long[..4].copy_from_slice(&[0x82, 126, 1, 44]);
assert_eq!(puns::from_head::<Frame>(&long).unwrap().0.rest.len(), 2 + 300);
```

[`from_head`] evaluates a `size` or `len` rule over all the bytes that it is given. It then checks
the value over its own bytes only, so a rule that reads beyond what it sizes fails. A trailer is
therefore a region of the struct, and a checksum that covers several layers is an assertion of the
struct that holds them all, as that of UDP covers the IP addresses.

A rule *reads bytes by offset* if it calls `le`, `be`, a variable-length integer, a checksum, a CRC
or `matches`, or holds a `walk` that does. Such a rule may read the padding of its struct. It is
checked where the source does not prove it, or where its struct [shares a
check][how_puns_decides#parts-that-share-a-check] with a part that is not proven. The pun is then
refused if that struct may have padding in the source.

## Functions

These functions read integers:

- `le(offset, N)` and `be(offset, N)`: the unsigned integer of `N` bytes at `offset`, little-endian
  or big-endian. `N` is a `u8` constant from 1 to 16.
- `leb128(offset)`: LEB128, with 7 bits per byte, least significant first (Protocol Buffers,
  WebAssembly, MQTT). It is read up to 19 bytes, the most that a `u128` needs, and a longer one
  fails even if its value fits.
- `quic(offset)`: the integer of QUIC (RFC 9000), in 1, 2, 4 or 8 bytes, as its two high bits say.
- `vlq(offset)`: VLQ, big-endian base 128 (ASN.1 tag numbers and object identifiers).
- `leb128_len(offset)`, `quic_len(offset)` and `vlq_len(offset)`: the length of these integers in
  bytes.

A variable-length integer fails if it does not end within the value, or does not fit in a `u128`. A
longer encoding than needed is read as it is, which a rule such as `leb128_len(1) <= 4` can refuse.

These compute a checksum of the bytes from `start` to `end`:

- `crc32(start, end)`: the Ethernet CRC-32, as [`crc32`][fn@crc32] computes it.
- `crc::<WIDTH, POLY, INIT, REFLECT, XOROUT>(start, end)`: a CRC of 1 to 64 bits whose input and
  output are reflected alike, by its parameters in the catalogue of parametrised CRC algorithms
  ([`layout::Crc`]). `crc::<16, 0x8005, 0xffff, true, 0>` is the Modbus CRC, and
  `crc::<32, 0x1edc6f41, 0xffffffff, true, 0xffffffff>` is CRC-32C. The other parameters fit in
  `WIDTH` bits. A CRC that reflects only its input or its output, such as CRC-12/UMTS, has no such
  parameters.
- `crc32(start, end, from, to)` and `crc::<..>(start, end, from, to)`: the same, with the bytes from
  `from` to `to` read as zeros, for a CRC over the header that holds it (GPT).
- `sum16(start, end)`: the ones' complement sum of the 16-bit words, as [`sum16`][fn@sum16] computes
  it. It is `0xffff` over data that holds its own IP checksum.
- `fletcher16(start, end)`: Fletcher-16. It is `0` over data that holds its own ISO 8473 checksum,
  as in OSPF and IS-IS.
- `adler32(start, end)`: Adler-32.
- `sum(start, end)`: the sum of the bytes (tar).

Two more read text and lists:

- `matches(DFA, start, end)`: whether an automaton accepts the bytes from `start` to `end`. `DFA` is
  a `&'static` [`layout::Dfa`]: `Dfa::ASCII`, `Dfa::DIGITS`, `Dfa::OCTAL`, `Dfa::HEX`, `Dfa::UTF8`,
  `Dfa::UTF8_NO_NUL`, or one of your own, which [`layout::Dfa`] says how to write. Like any rule, it
  is a requirement ([What deriving `Pun` means][soundness#what-deriving-pun-means]).
- `walk(START, |at| COND, |at| NEXT)`: an offset found step by step ([Walks](#walks)).

The `Record` below gives the length of its data as a VLQ, and ends with the Modbus CRC of what comes
before it, little-endian. The `Header` holds the CRC-32 of its first 8 bytes, computed with the
bytes of the CRC as zeros, then the Fletcher-16 of its first 4 bytes:

```rust
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(size = vlq_len(0) + vlq(0) + 2, assert({
  let end = size_of_val(self) - 2;
  le(end, 2) == crc::<16, 0x8005, 0xffff, true, 0>(0, end)
}))]
struct Record {
  bytes: [u8],
}

#[derive(Pun)]
#[repr(C)]
#[pun(assert(le(4, 4) == crc32(0, 8, 4, 8) && be(8, 2) == fletcher16(0, 4)))]
struct Header {
  magic: [u8; 4],
  crc: [u8; 4],
  sum: [u8; 2],
}

// A length of 3, "abc", its CRC, then the next record.
let bytes = [3, b'a', b'b', b'c', 0x38, 0xf7, 0];
let (record, next) = puns::from_head::<Record>(&bytes).unwrap();
assert_eq!((record.bytes.len(), next), (6, &[0][..]));
// A byte of the data changed: the CRC no longer matches.
assert!(puns::from_head::<Record>(&[3, b'a', b'b', b'd', 0x38, 0xf7]).is_err());

let header = *b"PUNS\xb8\x34\x08\x0b\x31\x47";
assert!(puns::from_bytes::<Header>(&header).is_ok());
let mut wrong = header;
wrong[9] = 0;
assert!(puns::from_bytes::<Header>(&wrong).is_err());
```

## Walks

Some offsets are found only by following a list: the end of the options of a packet, of a chain of
headers, or of a string. `walk(START, |at| COND, |at| NEXT)` begins at `START`, and replaces it by
`NEXT` for as long as `COND` holds. The size of a zero-terminated string is a walk to its zero:

```rust
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(size = walk(0, |at| be(at, 1) != 0, |at| at + 1) + 1)]
struct Name {
  text: [u8],
}

let (name, rest) = puns::from_head::<Name>(b"abc\0def").unwrap();
assert_eq!((&name.text, rest), (&b"abc\0"[..], &b"def"[..]));
// No zero: the walk reads past the end of the bytes, and fails.
assert!(puns::from_head::<Name>(b"abc").is_err());
```

In a list of "type, length, value", the offset of the first type 0 is
`walk(0, |at| be(at, 1) != 0, |at| at + 2 + be(at + 1, 1))`. Walks may nest.

A walk always ends. It fails if `COND` or `NEXT` fails, or if `COND` still holds after
`8 * size + 128` steps, one for each bit of the bytes it may read and of a `u128` (`usize::MAX`
where that number does not fit in a `usize`), so a walk over the bits of a field fits any value.
`size` is `size_of_val(self)`, or the bytes left in the input for a `size` or `len` rule.

The state of a walk is one `u128`. To keep two numbers in it, pack them at bit 64, as
`(kind << 64) + start`: on a 64-bit target each half is then one register, and an addition to the
low half that cannot carry stays in it. [`ethernet.rs`] checks the IPv6 checksum behind any chain of
extension headers this way, and [`codegen.rs`] shows its machine code. Each operation runs in the
narrowest register that its range allows, though a condition does not yet narrow a range ([Not done
yet][not_yet]).

## Limits of the evaluator

An expression has:

- at most 256 operations;
- at most 4 walks nested in each other;
- a stack of at most 16 values. `a + (b + (c + d))` needs 4, and `a + b + c + d` needs 2, so another
  order saves some, as does a `let`. An `if` keeps its condition and its first branch's value while
  it computes the other, so each `else if` of a chain needs 2 more: a chain of 7 conditions needs
  15, and one of 8 needs 17;
- at most 8 names at once, its `let`s and the parameters of its walks.

The first two limits keep the check of a rule shallow, since it applies each operation in a function
of its own, down a tree of the operations. The last two keep its values few, since each value and
name is a field that the optimizer keeps in a register. The derive reports an expression past a
limit where it is, with the numbers.

[how_puns_decides#parts-that-share-a-check]: how_puns_decides.md#parts-that-share-a-check
[`codegen.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/codegen.rs
[`ethernet.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/ethernet.rs
[`transport.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/transport.rs

[`Error::Validity`]: https://docs.rs/puns/0.3.0-beta.4/puns/enum.Error.html#variant.Validity
[`from_head`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_head.html
[`layout::Crc`]: https://docs.rs/puns/0.3.0-beta.4/puns/layout/struct.Crc.html
[`layout::Dfa`]: https://docs.rs/puns/0.3.0-beta.4/puns/layout/struct.Dfa.html
[`try_pun`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.try_pun.html
[aims]: aims.md
[layouts#padding-and-extent]: layouts.md#padding-and-extent
[aims#regions]: aims.md#regions
[how_puns_decides#requirements]: how_puns_decides.md#requirements
[not_yet]: not_yet.md
[fn@crc32]: https://docs.rs/puns/0.3.0-beta.4/puns/layout/fn.crc32.html
[fn@sum16]: https://docs.rs/puns/0.3.0-beta.4/puns/layout/fn.sum16.html
[soundness#eager-aims]: soundness.md#eager-aims
[soundness#what-deriving-pun-means]: soundness.md#what-deriving-pun-means
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[macro@Pun#assert]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#assert
[macro@Pun#len]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#len
[macro@Pun#pointer]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#pointer
[macro@Pun#regions]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#regions
[macro@Pun#size]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#size
