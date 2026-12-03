# puns

[![CI][ci-badge]][ci]
[![docs.rs](https://img.shields.io/docsrs/puns/0.3.0-beta.2)](https://docs.rs/puns/0.3.0-beta.2)
[![crates.io](https://img.shields.io/crates/v/puns)](https://crates.io/crates/puns/0.3.0-beta.2)
[![license](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue)](#license)

> **Note:** `puns` is written using AI ([How `puns` is written](#how-puns-is-written)). Its first
> release came out in November 2026, so expect the API to change before 1.0.

Type punning proven at compile time: a safe alternative to `transmute` and to hand-written parsing
of bytes.

- [Overview](#overview)
  - [Reading a packet](#reading-a-packet)
  - [Reading one of several types](#reading-one-of-several-types)
  - [Reading an old version of a format](#reading-an-old-version-of-a-format)
  - [Going further](#going-further)
- [When to use `puns`](#when-to-use-puns)
  - [Compared with other crates](#compared-with-other-crates)
  - [Caveats](#caveats)
  - [Performance](#performance)
  - [Safety and testing](#safety-and-testing)
- [The reference][reference]
  - [How `puns` decides][concepts]
    - [Pun, source and target][how_puns_decides#pun-source-and-target]
    - [What is a valid value?][how_puns_decides#what-is-a-valid-value]
    - [Requirements][how_puns_decides#requirements]
    - [Proven, checked and refused][how_puns_decides#proven-checked-and-refused]
    - [Why the pair decides][how_puns_decides#why-the-pair-decides]
    - [The analysis][how_puns_decides#the-analysis]
      - [Bounds of the analysis][how_puns_decides#bounds-of-the-analysis]
  - [The API][functions]
    - [Reinterpreting a value][api#reinterpreting-a-value]
    - [Reading bytes][api#reading-bytes]
    - [Taking the front or the back][api#taking-the-front-or-the-back]
    - [Writing through `&mut`][api#writing-through-mut]
    - [In a constant][api#in-a-constant]
    - [Compile-time errors][api#compile-time-errors]
    - [The conditions of the functions][api#the-conditions-of-the-functions]
      - [Sizes][api#sizes]
      - [Alignment][api#alignment]
      - [Initialized bytes][api#initialized-bytes]
      - [Proven target][api#proven-target]
      - [Accepted by a check][api#accepted-by-a-check]
      - [Inhabited target][api#inhabited-target]
      - [Writes leave a valid source][api#writes-leave-a-valid-source]
      - [No eager aim][api#no-eager-aim]
      - [Bytes for a pointee][api#bytes-for-a-pointee]
  - [Layouts][layouts]
    - [Padding and extent][layouts#padding-and-extent]
    - [Scalars][layouts#scalars]
    - [Patterns][layouts#patterns]
    - [Enums and their tags][layouts#enums-and-their-tags]
      - [Niches][layouts#niches]
    - [Unions][layouts#unions]
    - [`MaybeUninit` and `PhantomData`][layouts#maybeuninit-and-phantomdata]
    - [Uninhabited types][layouts#uninhabited-types]
    - [Unspecified layouts][layouts#unspecified-layouts]
      - [Layout independence][layouts#layout-independence]
      - [The `unstable` feature][layouts#the-unstable-feature]
      - [What a check may read][layouts#what-a-check-may-read]
      - [How a part with an unspecified layout is proven][layouts#proven]
      - [What `puns` assumes][layouts#what-puns-assumes]
      - [The same type][layouts#the-same-type]
  - [The language of rules][rules]
    - [Values and types][rules#values-and-types]
    - [Fields in a rule][rules#fields-in-a-rule]
    - [Literals, constants and operators][rules#literals-constants-and-operators]
    - [How a rule fails][rules#how-a-rule-fails]
    - [Reading the bytes of the value][rules#reading-the-bytes-of-the-value]
    - [Functions][rules#functions]
    - [Walks][rules#walks]
    - [Limits of the evaluator][rules#limits-of-the-evaluator]
  - [Aims][aims]
    - [Checking an aim][aims#checking-an-aim]
      - [Bounds of a check][aims#bounds-of-a-check]
    - [The order of the pointees][aims#the-order-of-the-pointees]
    - [Regions][aims#regions]
    - [Reading a pointee][aims#reading-a-pointee]
  - [Soundness][soundness]
    - [Guarantees and requirements][soundness#guarantees-and-requirements]
    - [Eager aims][soundness#eager-aims]
    - [What deriving `Pun` means][soundness#what-deriving-pun-means]
    - [What the derive trusts][soundness#what-the-derive-trusts]
    - [What `puns` relies on][soundness#what-puns-relies-on]
      - [What Rust documents][soundness#what-rust-documents]
      - [What no documentation states][soundness#what-no-documentation-states]
  - [Testing][testing]
    - [The model check][testing#the-model-check]
    - [Miri][testing#miri]
    - [The record of verdicts][testing#the-record-of-verdicts]
    - [Compile-fail tests][testing#compile-fail-tests]
    - [The derive against other paths and rewritten items][testing#derive]
    - [Commands][testing#commands]
  - [Measured performance][performance]
    - [Machine code][performance#machine-code]
      - [Compared with `zerocopy` and `bytemuck`][performance#compared-with-zerocopy-and-bytemuck]
    - [Time][performance#time]
    - [Build time][performance#build-time]
    - [Costs][performance#costs]
  - [Rust version and targets][target]
    - [Minimum Rust version][rust_version_and_targets#minimum-rust-version]
    - [Limits of Rust][rust_version_and_targets#limits-of-rust]
    - [Targets][rust_version_and_targets#targets]
  - [Not done yet][not-yet]
- [About](#about)
  - [History](#history)
  - [How `puns` is written](#how-puns-is-written)
  - [License](#license)

## Overview

`puns` lets you reinterpret a value of one type, the *source*, as another type, the *target*, or
bytes as a typed value, without writing `unsafe`. It's `no_std`, never allocates, and needs Rust
1.99 or later ([Minimum Rust version][msrv]). While your code compiles, it compares the [layouts]
of the two types, [valid][valid] values included. When it can prove the whole conversion, nothing
is left to check at run time:

```rust
use puns::Pun;

#[derive(Pun, Debug, PartialEq)]
#[repr(u8)]
enum Switch {
  Off = 0,
  On = 1,
}

// Every `Switch` is 0 or 1, and both are valid `bool`s, so there's nothing to check.
let switches = [Switch::On, Switch::Off, Switch::On];
let bools: &[bool; 3] = puns::pun_ref(&switches);
assert_eq!(bools, &[true, false, true]);

// A byte is only a `Switch` if it's 0 or 1, so `from_bytes` checks each one.
assert_eq!(puns::from_bytes::<[Switch; 2]>(&[1, 0]), Ok(&[Switch::On, Switch::Off]));
assert_eq!(puns::from_bytes::<[Switch; 2]>(&[1, 2]), Err(puns::Error::Validity { at: 1 }));
```

`pun_ref` returns the same memory with a new type, and `from_bytes` returns a `Result`. `puns` calls
these puns [*proven* and *checked*][kinds]. A pun that can be neither is *refused*, and doesn't
compile. If you give `Switch` a third variant with the value 2, some `Switch`es aren't `bool`s, and
the `pun_ref` call above stops with this error:

```text
cannot pun: some values of the source are not valid for the target, or do not prove one of its rules.
Use a `try_*` function to check them at run time.
This is at byte 0 of the target.
```

`cargo build` reports refusals, but `cargo check`, and therefore your editor, doesn't. [Compile-time
errors] says why, and explains each message.

```sh
cargo add puns
```

### Reading a packet

Binary formats fix the byte order of their integers, so [`puns::num`][num] has integers of each
byte order, such as `u16be` and `u32le`, which can sit at any address. Formats also usually store
the length of their data and a checksum of it. With `puns`, you write those relations on the struct
as *rules*:

```rust
use puns::{Pun, num::{u16be, u32be}};

#[derive(Pun, Debug, PartialEq)]
#[repr(u8)]
enum Kind {
  Ping = 1,
  Pong = 2,
}

// An 8-byte header, then the payload. The packet is `8 + length` bytes long, and `crc` is the
// CRC-32 of the payload, which is the trailing slice.
#[derive(Pun)]
#[repr(C)]
#[pun(size = 8 + length)]
#[pun(assert(crc32(8, 8 + length) == crc))]
struct Packet {
  kind: Kind,
  ttl: u8,
  length: u16be,
  crc: u32be,
  payload: [u8],
}

// A ping carrying "abc", followed by one unrelated byte.
let bytes = [1, 64, 0, 3, 0x35, 0x24, 0x41, 0xc2, b'a', b'b', b'c', 0xff];

// `from_head` borrows a `&Packet` from the start of the bytes, and returns what follows it.
let (packet, rest) = puns::from_head::<Packet>(&bytes).unwrap();
assert_eq!(packet.kind, Kind::Ping);
assert_eq!(packet.length.get(), 3);
assert_eq!(&packet.payload, b"abc");
assert_eq!(rest, [0xff]);

// The same packet with a wrong CRC.
let wrong = [1, 64, 0, 3, 0, 0, 0, 0, b'a', b'b', b'c'];
assert_eq!(puns::from_head::<Packet>(&wrong).err(), Some(puns::Error::Validity { at: 0 }));

// A router lowers the TTL in place. The CRC only covers the payload, so it stays valid.
let mut buffer = [1, 64, 0, 3, 0x35, 0x24, 0x41, 0xc2, b'a', b'b', b'c'];
let packet = puns::from_bytes_mut::<Packet>(&mut buffer).unwrap();
packet.ttl -= 1;
assert_eq!(buffer[1], 63);
```

Rules can also compute other checksums, read variable-length integers and `walk` a chain of
headers ([The language of rules][rules]), and the [derive's documentation][derive] lists the other
attributes. A rule is checked when `puns` reads the bytes, but the fields stay writable, so `puns`
doesn't rely on it for memory safety ([requirements]). A struct can also point at another place of
the bytes it was read from, as the self-relative pointers of `nearest` do, and `puns` checks the
value there with the struct ([Aims][aims]). No safe code can write such a pointer, so it's the one
rule that `puns` relies on ([Soundness][soundness]).

### Reading one of several types

When the data can be one of several types, derive `Pun` on an enum of references, which `puns` calls
a [*view*][view]. Its `from_bytes` and `from_head` return the first variant that the bytes match:

```rust
use puns::{Pun, num::{u8c, u16le}};

// A move: tag 1, then two coordinates.
#[derive(Pun)]
#[repr(C)]
struct Move {
  tag: u8c<1>,
  x: u16le,
  y: u16le,
}

// A chat line: tag 2, a length, then that many bytes of text.
#[derive(Pun)]
#[repr(C)]
#[pun(size = 2 + length)]
struct Say {
  tag: u8c<2>,
  length: u8,
  text: str,
}

#[derive(Pun)]
enum Message<'a> {
  Move(&'a Move),
  Say(&'a Say),
}

// A move to (2, 3), then "hi".
let stream = [1, 2, 0, 3, 0, 2, 2, b'h', b'i'];
let (first, rest) = Message::from_head(&stream).unwrap();
assert!(matches!(first, Message::Move(m) if (m.x.get(), m.y.get()) == (2, 3)));
let (second, rest) = Message::from_head(rest).unwrap();
assert!(matches!(second, Message::Say(s) if &s.text == "hi"));
assert!(rest.is_empty());

// Tag 3 is neither.
assert!(Message::from_bytes(&[3]).is_err());
```

`u8c<1>` is a byte whose only valid value is 1, and `puns` skips a variant as soon as its tag
doesn't match. [`link.rs`][link] reads Bluetooth HCI packets this way.

### Reading an old version of a format

Here, every value of the old version of a format is a valid value of the new one, and `puns`
proves it, so you can reinterpret old data as the new version without a check. Nothing is moved or
converted, so what the two versions share must keep its layout:

```rust
use core::num::NonZero;
use puns::{Pun, num::u16le};

// Version 1: each item is a 1-byte tag and 2 bytes of fields.
#[derive(Pun, Debug, PartialEq)]
#[repr(u8)]
enum OldItem {
  Sword { damage: u16le } = 0,
  Potion { heal: u8, cursed: bool } = 1,
}

// Version 2 keeps the tags and fields of version 1, and adds a key of the same size. `door` is
// `None` for a key that opens every door. `core` stores an `Option<NonZero<u8>>` in one byte, with
// `None` as 0, so the key keeps the size of the other variants.
#[derive(Pun, Debug, PartialEq)]
#[repr(u8)]
enum Item {
  Sword { damage: u16le } = 0,
  Potion { heal: u8, cursed: bool } = 1,
  Key { floor: u8, door: Option<NonZero<u8>> } = 2,
}

// A version 1 file: a sword that deals 300 damage, and a potion that heals 25.
let file = [0, 0x2c, 0x01, 1, 25, 0];
let old: &[OldItem] = puns::from_bytes(&file).unwrap();

// Proven: an `OldItem` is always a valid `Item`.
let items: &[Item] = puns::pun_ref(old);
assert_eq!(items[1], Item::Potion { heal: 25, cursed: false });

// A version 2 file: a key to door 7 on floor 3.
let new: &[Item] = puns::from_bytes(&[2, 3, 7]).unwrap();
assert_eq!(new[0], Item::Key { floor: 3, door: NonZero::new(7) });
```

If version 2 ever drops a variant or narrows a field, this stops compiling. `puns` matches variants
by their tag, so keep the tags of existing variants: if version 2 gave tag 1 to the key, the old
potion would read as a key.

### Going further

In this table of the functions of `puns`, a row says what is reinterpreted, a typed value or
bytes, and whether it's checked at run time, and a column how much: the whole, the front, or the
back.

|                                  | Whole                              | Front                          | Back                           |
|----------------------------------|------------------------------------|--------------------------------|--------------------------------|
| a typed value, checking nothing  | [`pun`][pun], [`pun_ref`][pun_ref], [`pun_mut`][pun_mut], [`as_bytes`][as_bytes] | [`head`][head], [`head_ref`][head_ref], [`head_mut`][head_mut] | [`tail`][tail], [`tail_ref`][tail_ref], [`tail_mut`][tail_mut] |
| a typed value, checking          | [`try_pun`][try_pun], [`try_pun_ref`][try_pun_ref], [`try_pun_mut`][try_pun_mut] | | |
| bytes, checking                  | [`from_bytes`][from_bytes], [`from_bytes_mut`][from_bytes_mut] | [`from_head`][from_head], [`from_head_mut`][from_head_mut] | [`from_tail`][from_tail], [`from_tail_mut`][from_tail_mut] |

Four functions make no pun. [`zeroed`][zeroed] returns a value whose fields and elements are all
zero bytes. [`aim_mut`][aim_mut] writes the pointee of an eager aim from a pointer to the bytes that
hold both ([Aims][aims]). [`crc32`][crc32] and [`sum16`][sum16] are two of the checksums that rules
compute, for your own code.

- [`Pun`][trait-pun] is the trait of the types that `puns` works with: numbers and other scalars,
  arrays, slices, `str`, tuples and other types of `core`, and the types that derive it (full list
  on its page).
- [`#[derive(Pun)]`][derive] implements `Pun`, and also describes what the bytes of a value say
  about it: its size, the length of its trailing slice, and conditions such as a checksum.
- [`Scalar`][Scalar] is the trait of a type that is one scalar value, such as a number whose
  constructor checks it. [`Tag`][Tag] is the trait of a type carried next to a tag, such as a
  message payload, and gives the tag values that select it.
- [`Error`][error-type] says which check failed: the alignment, the size, the values, or the limit
  of the check of pointees.
- [`InPlace`][InPlace], [`Thin`][Thin], [`Pointee`][Pointee], [`Metadata`][Metadata],
  [`AimOf`][AimOf] and [`AIM_PARTS`][AIM_PARTS] declare and bound the aims of a struct
  ([Aims][aims]).
- [`num`][num] has numbers of a fixed byte order, and integers restricted to some values.
- [`layout`][layout] has the types that describe a layout, and the checksums.
- The [reference] explains how `puns` decides, teaches the attributes and the rules from examples,
  and says what its soundness rests on.

The tests and the [examples] of the repository show more uses. The examples read parts of more
than 40 formats, from TLS and DNS to ELF and SQLite, and each says which parts it doesn't cover,
and why. The shortest, [`media.rs`][media], reads WAVE files and MP4 boxes. Run it
with `cargo run --example media` from a clone of the repository.

## When to use `puns`

### Compared with other crates

Use `puns` to read binary formats in place, or to reinterpret plain data as another type, when you
want the compiler to prove what it can. Use [`zerocopy`][zerocopy] or [`bytemuck`][bytemuck] for
what `puns` doesn't do, for an older Rust, or when you need a crate that has been reviewed for
years. To decode data into owned values, [`binrw`][binrw], [`deku`][deku] or [`nom`][nom] are a
better fit.

`puns` takes many ideas and implementation details from [`zerocopy`][zerocopy] and
[`bytemuck`][bytemuck]. Their traits describe what each type accepts on its own, while `puns`
compares the two types of each conversion. Read on 2026-11-23, with `zerocopy` 0.8.64 and
`bytemuck` 1.25.2, except the machine code of the first row, which was compiled with `zerocopy`
0.8.63:

| | `puns` | `zerocopy` and `bytemuck` |
|---|---|---|
| `&[Switch]` as `&[bool]` | proven, with no check at run time ([code and machine code][comparison]) | checks every byte, and returns a `Result` |
| A checksum | declared on the type, and checked by `from_bytes` | computed and compared by your code |
| The rules of one type prove those of another | [yes][pairs] | no |
| Errors | refusals, which your editor doesn't report | mostly trait bounds, which your editor reports right away |
| `Vec` | [not yet][not-yet] | `bytemuck` casts a `Vec` |
| Atomics | [not yet][not-yet] | `zerocopy` handles atomics |
| Rust | [1.99][msrv] or later | 1.56 or later (`zerocopy`), 1.34 or later without features (`bytemuck`) |

Rust's own Safe Transmute project compares the two types as well, inside the compiler, with
[`TransmuteFrom`][transmute-from], but it's only on nightly.

### Caveats

- Deriving `Pun` bypasses your constructors. Any code can then make a value of the type from bytes
  and read or write its fields, private ones included: don't derive it on a type with a private
  invariant ([details][deriving]).
- Without a `repr`, the compiler is free to change the layout of a type, and `puns` refuses anything
  that depends on it unless you turn on the [`unstable` feature][unstable]. For enums without
  fields, and for many enums with fields, `Option` and `Result` included, `puns` [assumes the
  layout][assumed] that `rustc` gives them, under conditions that page states, and fails to compile
  if `rustc` ever lays one out otherwise. For data that leaves the program, use the integers of
  [`puns::num`][num], like `u32be`, whose byte order is the same on every target.

[Not done yet][not-yet] lists what is planned, and [Compile-time
errors][api#compile-time-errors] what to expect of the messages.

### Performance

The chart shows the time of each check by `puns` relative to the same check written by hand. The
main cost is the time to build. [Measured performance][performance-time] has the numbers, how they
were measured, the machine code and the build times.

[![Time of each check by puns, relative to the same check written by hand][chart]][performance]

### Safety and testing

`puns` is built on `unsafe` code so that yours doesn't have to be: crates that use it, derive
included, can keep `#![forbid(unsafe_code)]`. [Soundness][soundness] states what a pun guarantees, and [What
`puns` relies on][rust] what that code relies on, including behaviors of `rustc` that no
documentation guarantees.

On every pair of test types of the same size, the analysis is compared with oracles that don't use
it, and the tests run under Miri, on 32-bit and big-endian targets as well ([Testing][testing]). If
you find a soundness bug, please [open an issue][issues].

## About

### History

I started this crate in November 2023 under the name `mutant`. I was working on Bluetooth at the
time, which involves a lot of packing and unpacking of protocol data, and I was impressed by how
much crates like [`typic`][typic] or [`typenum`][typenum] do with the type system. Stable Rust had
just gained more compile-time evaluation and inline `const` was about to be stabilized, so I wanted
to see how far that could go.

But by then compile-time evaluation was too limited, types were worse, and after many prototypes
that mixed the two I stopped working on the project for a long time.

Recent stabilizations and the progress of AI models made me come back to it. These are the
stabilizations that `puns` could not do without:

- `&raw const` (Rust 1.82), which gives the place of a field without a macro whose path the user's
  crate could redefine
- `size_of_val_raw` and `align_of_val_raw` in `const` (1.99), which give the layout of unsized types

`mutant` was taken, so the crate is now `puns`, and the [changelog] lists everything since.

### How `puns` is written

The current code, tests and documentation of `puns` were all written using AI (Claude models),
under my supervision, based on prototypes I wrote by hand between 2023 and 2025. The [`wip`][wip]
branch keeps those prototypes for history.

I haven't read every line, and I don't claim to understand every part. I understand the
architecture and the design. What I trust is the process: the code is checked by tools that don't
depend on the model that wrote it ([Safety and testing](#safety-and-testing)). I use `puns` myself
because I trust these checks. That's my own judgement, and yours may differ.

`puns` is published as it is, and I work on it alongside other projects. If people find it useful,
I hope more of it gets reviewed by people over time, and that some of them help maintain it.
Reviews, questions and tests that break it are all welcome. If that doesn't happen, `puns` stays as
it is, and this section will say so.

### License

Licensed under either of [Apache License, Version 2.0][apache] or [MIT license][mit] at your
option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
`puns` by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.

[valid]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#what-is-a-valid-value
[kinds]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#proven-checked-and-refused
[pairs]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#why-the-pair-decides
[requirements]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#requirements
[msrv]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rust_version_and_targets.md#minimum-rust-version
[chart]: https://raw.githubusercontent.com/uael/puns/v0.3.0-beta.2/docs/charts/checks.svg
[ci-badge]: https://github.com/uael/puns/actions/workflows/ci.yml/badge.svg?branch=main
[ci]: https://github.com/uael/puns/actions/workflows/ci.yml?query=branch%3Amain
[performance-time]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#time
[comparison]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#compared-with-zerocopy-and-bytemuck
[reference]: https://github.com/uael/puns/tree/v0.3.0-beta.2/docs
[deriving]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-deriving-pun-means
[view]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#views
[num]: https://docs.rs/puns/0.3.0-beta.2/puns/num/index.html
[layout]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/index.html
[derive]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html
[trait-pun]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[Scalar]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Scalar.html
[Tag]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Tag.html
[error-type]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html
[pun]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun.html
[pun_ref]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_ref.html
[pun_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_mut.html
[as_bytes]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.as_bytes.html
[try_pun]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun.html
[try_pun_ref]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun_ref.html
[try_pun_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun_mut.html
[head]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head.html
[head_ref]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head_ref.html
[head_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head_mut.html
[tail]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail.html
[tail_ref]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail_ref.html
[tail_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail_mut.html
[from_bytes]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes.html
[from_bytes_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes_mut.html
[from_head]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[from_head_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head_mut.html
[from_tail]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail.html
[from_tail_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail_mut.html
[zeroed]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.zeroed.html
[aim_mut]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.aim_mut.html
[crc32]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/fn.crc32.html
[sum16]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/fn.sum16.html
[InPlace]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.InPlace.html
[Thin]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.Thin.html
[Pointee]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pointee.html
[Metadata]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Metadata.html
[AimOf]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.AimOf.html
[AIM_PARTS]: https://docs.rs/puns/0.3.0-beta.2/puns/constant.AIM_PARTS.html
[changelog]: https://github.com/uael/puns/blob/v0.3.0-beta.2/CHANGELOG.md
[examples]: https://github.com/uael/puns/tree/v0.3.0-beta.2/puns/examples
[media]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/examples/media.rs
[link]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/examples/link.rs
[issues]: https://github.com/uael/puns/issues
[wip]: https://github.com/uael/puns/tree/wip
[apache]: https://github.com/uael/puns/blob/v0.3.0-beta.2/LICENSE-APACHE
[mit]: https://github.com/uael/puns/blob/v0.3.0-beta.2/LICENSE-MIT
[zerocopy]: https://crates.io/crates/zerocopy
[bytemuck]: https://crates.io/crates/bytemuck
[binrw]: https://crates.io/crates/binrw
[deku]: https://crates.io/crates/deku
[nom]: https://crates.io/crates/nom
[typic]: https://github.com/jswrenn/typic
[typenum]: https://github.com/paholg/typenum
[transmute-from]: https://doc.rust-lang.org/nightly/core/mem/trait.TransmuteFrom.html
[concepts]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md
[how_puns_decides#pun-source-and-target]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#pun-source-and-target
[how_puns_decides#what-is-a-valid-value]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#what-is-a-valid-value
[how_puns_decides#requirements]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#requirements
[how_puns_decides#proven-checked-and-refused]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#proven-checked-and-refused
[how_puns_decides#why-the-pair-decides]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#why-the-pair-decides
[how_puns_decides#the-analysis]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#the-analysis
[how_puns_decides#bounds-of-the-analysis]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/how_puns_decides.md#bounds-of-the-analysis
[functions]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md
[api#reinterpreting-a-value]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#reinterpreting-a-value
[api#reading-bytes]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#reading-bytes
[api#taking-the-front-or-the-back]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#taking-the-front-or-the-back
[api#writing-through-mut]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#writing-through-mut
[api#in-a-constant]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#in-a-constant
[api#compile-time-errors]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#compile-time-errors
[api#the-conditions-of-the-functions]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#the-conditions-of-the-functions
[api#sizes]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#sizes
[api#alignment]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#alignment
[api#initialized-bytes]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#initialized-bytes
[api#proven-target]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#proven-target
[api#accepted-by-a-check]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#accepted-by-a-check
[api#inhabited-target]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#inhabited-target
[api#writes-leave-a-valid-source]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#writes-leave-a-valid-source
[api#no-eager-aim]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#no-eager-aim
[api#bytes-for-a-pointee]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/api.md#bytes-for-a-pointee
[layouts]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md
[layouts#padding-and-extent]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#padding-and-extent
[layouts#scalars]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#scalars
[layouts#patterns]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#patterns
[layouts#enums-and-their-tags]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#enums-and-their-tags
[layouts#niches]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#niches
[layouts#unions]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#unions
[layouts#maybeuninit-and-phantomdata]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#maybeuninit-and-phantomdata
[layouts#uninhabited-types]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#uninhabited-types
[layouts#unspecified-layouts]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#unspecified-layouts
[layouts#layout-independence]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#layout-independence
[layouts#the-unstable-feature]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#the-unstable-feature
[layouts#what-a-check-may-read]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#what-a-check-may-read
[layouts#proven]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#how-a-part-with-an-unspecified-layout-is-proven
[layouts#what-puns-assumes]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#what-puns-assumes
[layouts#the-same-type]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#the-same-type
[rules]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md
[rules#values-and-types]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#values-and-types
[rules#fields-in-a-rule]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#fields-in-a-rule
[rules#literals-constants-and-operators]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#literals-constants-and-operators
[rules#how-a-rule-fails]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#how-a-rule-fails
[rules#reading-the-bytes-of-the-value]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#reading-the-bytes-of-the-value
[rules#functions]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#functions
[rules#walks]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#walks
[rules#limits-of-the-evaluator]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rules.md#limits-of-the-evaluator
[aims]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md
[aims#checking-an-aim]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md#checking-an-aim
[aims#bounds-of-a-check]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md#bounds-of-a-check
[aims#the-order-of-the-pointees]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md#the-order-of-the-pointees
[aims#regions]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md#regions
[aims#reading-a-pointee]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/aims.md#reading-a-pointee
[soundness]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md
[soundness#guarantees-and-requirements]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#guarantees-and-requirements
[soundness#eager-aims]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#eager-aims
[soundness#what-deriving-pun-means]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-deriving-pun-means
[soundness#what-the-derive-trusts]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-the-derive-trusts
[soundness#what-puns-relies-on]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-puns-relies-on
[soundness#what-rust-documents]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-rust-documents
[soundness#what-no-documentation-states]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-no-documentation-states
[testing]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md
[testing#the-model-check]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#the-model-check
[testing#miri]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#miri
[testing#the-record-of-verdicts]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#the-record-of-verdicts
[testing#compile-fail-tests]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#compile-fail-tests
[testing#derive]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#the-derive-against-other-paths-and-rewritten-items
[testing#commands]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/testing.md#commands
[performance]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md
[performance#machine-code]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#machine-code
[performance#compared-with-zerocopy-and-bytemuck]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#compared-with-zerocopy-and-bytemuck
[performance#time]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#time
[performance#build-time]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#build-time
[performance#costs]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/performance.md#costs
[target]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rust_version_and_targets.md
[rust_version_and_targets#minimum-rust-version]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rust_version_and_targets.md#minimum-rust-version
[rust_version_and_targets#limits-of-rust]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rust_version_and_targets.md#limits-of-rust
[rust_version_and_targets#targets]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/rust_version_and_targets.md#targets
[not-yet]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/not_yet.md
[rust]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/soundness.md#what-puns-relies-on
[unstable]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#the-unstable-feature
[assumed]: https://github.com/uael/puns/blob/v0.3.0-beta.2/docs/layouts.md#what-puns-assumes
