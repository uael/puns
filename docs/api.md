# The API

Choose a function by what it takes, a typed value or bytes, and by how much of it: the whole, the
front or the back ([the table of functions][crate#going-further]). [`pun`], [`head`], [`tail`],
their `_ref` and `_mut` forms, and [`as_bytes`] check nothing at run time, and refuse a pair that
needs a check. The `try_` and `from_` functions check what the analysis leaves to them ([Proven,
checked and refused][how_puns_decides#proven-checked-and-refused]).

## Reinterpreting a value

[`pun`] returns a copy of a value as another type, and [`pun_ref`] and [`pun_mut`] return a
reference to the same bytes. Where some values of the source are not valid targets, the `try_` form
of each checks them at run time:

```rust
// Reinterpret an `f32` as its bits. A `u32` is a `char` only if it is a Unicode scalar value.
assert_eq!(puns::pun::<f32, u32>(1.0), 0x3f80_0000);
assert_eq!(puns::try_pun::<u32, char>(0xe9), Ok('é'));
assert_eq!(puns::try_pun::<u32, char>(0xd800), Err(puns::Error::Validity { at: 0 }));
```

[`pun`], [`try_pun`], [`head`] and [`tail`] take and return values, and require both types to be
`Copy`.

### Writing bytes

[`as_bytes`] returns the bytes of a value, to write to a file or a socket. It refuses a type with
padding, since padding may not be initialized. A type that ends with a slice cannot be made by
value, so write its sized fields as a type of their own, then the elements of the slice:

```rust
use puns::{Pun, num::u16be};

#[derive(Pun)]
#[repr(C)]
struct Header {
  kind: u8,
  length: u16be,
}

let text = "hi";
let length = u16::try_from(text.len()).unwrap();
let header = Header { kind: 1, length: u16be::new(length) };

let mut packet = puns::as_bytes(&header).to_vec();
packet.extend_from_slice(text.as_bytes());
assert_eq!(packet, [1, 0, 2, b'h', b'i']);
```

[`hci.rs`][hci] writes packets as typed values.

## Reading bytes

Read bytes from outside the program, such as a file or a packet, with the `from_` functions.
[`from_bytes`] reads all the bytes as one value. [`from_head`] takes a value from the front, of the
length that the target's `size` or `len` rule gives, and returns it with the bytes that follow:

```rust
use puns::Pun;

/// A string of UTF-8, after its length in one byte.
#[derive(Pun)]
#[repr(C)]
#[pun(size = 1 + length)]
struct Text {
  length: u8,
  text: str,
}

// Read strings from the front of a stream, until the bytes are not one.
let mut stream: &[u8] = b"\x05hello\x00\x05world\xff";
let mut words = vec![];
while let Ok((word, rest)) = puns::from_head::<Text>(stream) {
  words.push(&word.text);
  stream = rest;
}
assert_eq!((words, stream), (vec!["hello", "", "world"], &[0xff][..]));
```

[`from_tail`] takes a sized value from the end of the bytes, and returns it with the bytes before
it:

```rust
use puns::num::u32le;

// Read a checksum from the back of a file.
let file = [b'd', b'a', b't', b'a', 0x78, 0x56, 0x34, 0x12];
let (data, checksum) = puns::from_tail::<u32le>(&file).unwrap();
assert_eq!((data, checksum.get()), (&b"data"[..], 0x1234_5678));
```

[`from_bytes_mut`], [`from_head_mut`] and [`from_tail_mut`] do the same through a `&mut`. A view has
its own `from_bytes` and `from_head` ([Views][macro@Pun#views]).

Each of these functions checks the size, and the address if the target's alignment is over 1, in the
order that its page gives. It then checks the values and
[requirements][how_puns_decides#requirements] that the bytes do not prove, and the pointees of the
target's eager [aims], at any depth up to a bound ([Bounds of a check][aims#bounds-of-a-check]).
The result depends only on the bytes, their address and the layout of the target. So a second check
of the same bytes at the same address gives the same result.

[`from_bytes`], [`from_bytes_mut`] and [`as_bytes`] are `try_pun_ref::<[u8], D>`,
`try_pun_mut::<[u8], D>` and `pun_ref::<S, [u8]>` with one type parameter, so that a literal such as
`&[1, 0]` is not taken for an array of `i32`.

## Taking the front or the back

[`head`], [`head_ref`] and [`head_mut`] take the first `size_of::<D>()` bytes of a typed value, and
[`tail`], [`tail_ref`] and [`tail_mut`] the last. Each byte order keeps the low half of a number at
one end:

```rust
use puns::num::{u16be, u32be, u32le};

// The low half of a big-endian number is its last two bytes.
assert_eq!(puns::tail::<u32be, u16be>(0x1234_5678.into()).get(), 0x5678);
assert_eq!(puns::head::<u32le, u8>(0x1234_5678.into()), 0x78);
```

If the target of [`head_ref`] or [`head_mut`] is a slice, it takes as many elements as fit. The
functions of the back need a sized source and target. If the size of the front is in the bytes, or
the front needs a check, use [`from_head`].

## Writing through `&mut`

A `&mut [u8; 4]` to the note below could write a 2 over its `bool`. So a function that returns a
`&mut D` also needs every `D` written through it to leave a valid source ([Writes leave a valid
source](#writes-leave-a-valid-source)). Where [`pun_mut`] is refused for that reason, take a `&mut`
to only the bytes that you write, with [`head_mut`] or [`tail_mut`]. One to the last three bytes
leaves the `bool` as it is:

```rust
use puns::Pun;

/// A note: whether it is urgent, then three bytes of text.
#[derive(Pun)]
#[repr(C)]
struct Note {
  urgent: bool,
  text: [u8; 3],
}

let mut note = Note { urgent: true, text: *b"abc" };
puns::tail_mut::<_, [u8; 3]>(&mut note).make_ascii_uppercase();
assert_eq!((note.urgent, &note.text), (true, b"ABC"));
```

The analysis compares what may be written through the `&mut D` with the source scalar by scalar, so
such a write also stays in each `#[pun(valid(..))]` range of the source. A rule is an expression on
the whole struct, which this comparison does not read. So [`pun_mut`] and [`try_pun_mut`] let a
write break a rule of the source, as a write to a field may.

Safe code may write any value to a field, which can break any
[requirement][how_puns_decides#requirements] of its struct, a `valid(..)` range included. The bytes
that [`as_bytes`] returns then fail the check of [`from_bytes`]. Check bytes again when they come
from code that may have written them:

```rust
use puns::{Pun, num::u16be};

#[derive(Pun)]
#[repr(C)]
struct Record {
  #[pun(valid(1..=3))]
  kind: u8,
  length: u16be,
  #[pun(len = length)]
  data: [u8],
}

let mut bytes = [2, 0, 3, b'a', b'b', b'c'];
let record = puns::from_bytes_mut::<Record>(&mut bytes).unwrap();
record.kind = 7;
assert!(puns::from_bytes::<Record>(puns::as_bytes(&*record)).is_err());
```

## In a constant

Every function of `puns` and of the derive is a `const fn`, so a constant can check bytes while the
program compiles. A save of a game that is part of the binary is checked by the build:

```rust
use puns::{
  Pun,
  num::{u16le, u32bec},
};

#[derive(Pun)]
#[repr(C)]
#[pun(assert(hp <= level * 10))]
struct Save {
  magic: u32bec<{ u32::from_be_bytes(*b"SAVE") }>,
  version: u8,
  #[pun(valid(1..=99))]
  level: u8,
  hp: u16le,
  bag: [u8],
}

// A new game starts from a save in the binary, which the build checks.
const NEW_GAME: &Save = match puns::from_bytes(b"SAVE\x02\x01\x0a\x00") {
  Ok(save) => save,
  Err(_) => panic!("the built-in save is invalid"),
};
assert_eq!((NEW_GAME.level, NEW_GAME.hp.get()), (1, 10));
```

With 11 hp at level 1, the rule fails, and so does the build:

```rust,compile_fail,E0080
use puns::{Pun, num::{u16le, u32bec}};
#[derive(Pun)]
#[repr(C)]
#[pun(assert(hp <= level * 10))]
struct Save {
  magic: u32bec<{ u32::from_be_bytes(*b"SAVE") }>,
  version: u8,
  #[pun(valid(1..=99))]
  level: u8,
  hp: u16le,
  bag: [u8],
}
const NEW_GAME: &Save = match puns::from_bytes(b"SAVE\x02\x01\x0b\x00") {
  Ok(save) => save,
  Err(_) => panic!("the built-in save is invalid"),
};
let _ = NEW_GAME;
```

```text
error[E0080]: evaluation panicked: the built-in save is invalid
```

Match on the result, as here, since `Result::unwrap` is not `const`. Nor are the implementations of
standard traits ([Limits of Rust][rust_version_and_targets#limits-of-rust]).

A constant cannot check an address ([The address read as an
integer][soundness#the-address-read-as-an-integer]). A `Save` has an alignment of 1, so its address
needs no check. In general, a checked function compiles in a constant only where no pointee of an
eager aim in `D`, at any depth, has an alignment over 1, and:

- [`try_pun_ref`] and [`try_pun_mut`] where `D` is no more aligned than `S`;
- [`from_bytes`] and [`from_bytes_mut`] where `D` has an alignment of 1;
- [`from_head`], [`from_head_mut`], [`from_tail`] and [`from_tail_mut`] where `D` has an alignment
  of 1, or the bytes are too short for the sized part of `D`, which is checked before the address.

## Compile-time errors

Reinterpreting a struct with padding as bytes is a common mistake with `transmute`. `puns` refuses
it when it compiles the call:

```rust,compile_fail,E0080
#[derive(puns::Pun)]
#[repr(C)]
struct Header {
  kind: u8,
  length: u32,
}

let bytes: &[u8; 8] = puns::pun_ref(&Header { kind: 1, length: 2 });
```

```text
error[E0080]: evaluation panicked:
              cannot pun: a byte that the target requires
              to be initialized is padding in the source.
              If it is between or after the fields of a struct or of a
              variant of an enum, even one without fields, declare it
              as a field, such as `reserved: [u8; 3]`.
              This is at byte 1 of the target.
...
note: the above error was encountered while instantiating `fn pun_ref::<Header, [u8; 8]>`
 --> src/main.rs:9:25
  |
9 |   let bytes: &[u8; 8] = puns::pun_ref(&Header { kind: 1, length: 2 });
  |                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The message names the byte of the target where the cause is, if it is at one byte. Where `u32` has
alignment 4, byte 1 is the first byte of padding after `kind`. The last note gives the line of the
call, and the lines between can be skipped. An optimized build may inline the function first, and
its error then names only the types, as in `Plan::<Header, [u8; 8]>`. A debug build, such as that of
`cargo build`, names the line.

Most refusals are panics of `const` blocks in the generic functions of `puns` (error E0080), which
`rustc` evaluates only when it generates code for an instance of the function. So `cargo build`
reports them, but not `cargo check` or an editor, and a generic function that calls `puns` compiles
until it is instantiated with a refused pun. Stable Rust cannot state these conditions as trait
bounds, which `cargo check` would report, since that needs the unstable `generic_const_exprs`
([Minimum Rust version][rust_version_and_targets#minimum-rust-version]). The derive reports its own
errors ([Compile-time errors of the derive][macro@Pun#compile-time-errors]).

The message names only the first cause that `puns` finds, so fixing one may reveal the next. It
looks for them in this order: an eager aim that the function cannot keep, the sizes, an unspecified
layout, padding, no value of the source valid for the target, a check that the function cannot make,
then the alignment. For a `&mut`, an eager aim of the source or the target, then what a write
leaves, come last.

## The conditions of the functions

The page of each function lists, under "Compile-time errors", the conditions under which a call
compiles. The sections below define the conditions that functions share, each with its messages and
how to fix them. Two are elsewhere: [layout independence][layouts#layout-independence] and [In a
constant](#in-a-constant). The *covered bytes* are the bytes of a value of `S` that the target
takes: all of them for a function of a whole value, the first or the last for [`head`], [`tail`] and
their forms.

### Sizes

Between sized types, `S` and `D` have the same size, and for the functions of the front and the
back, `D` is no larger than `S`. A type that ends with a slice has a size for each length, so its
conditions are about its [extent][layouts#padding-and-extent]:

- *Same extent*: every value of `S` has an extent that a `D` can have. For sized types,
  `size_of::<S>() == size_of::<D>()`.
- *An extent in common*: some length of the slice of `S` gives it an extent that a `D` can have. The
  check at run time tests that the value has such an extent, and that the `D` of that extent, with
  any padding after its slice, fits in the value. For sized types,
  `size_of::<S>() == size_of::<D>()`.
- *Room for the target*: every value of `S` has an extent at least that of the smallest `D`. For
  sized types, `size_of::<S>() >= size_of::<D>()`.
- *Sized source and target*: `S` and `D` are sized, since where the last bytes of an unsized `S`
  start is known only at run time, and an unsized `D` has no size to count back from the end of `S`.

A smaller source is refused ("the source is smaller than the target"):

```rust,compile_fail,E0080
let n: u32 = puns::pun([1u8, 2, 3]);
```

Give it the size of the target:

```rust
assert_eq!(puns::pun::<[u8; 4], u32>([1, 2, 3, 0]), u32::from_ne_bytes([1, 2, 3, 0]));
```

A larger source gives this message:

```rust,compile_fail,E0080
let pair: [u8; 2] = puns::pun([1u8, 2, 3]);
```

```text
cannot pun: the source is larger than the target.
Use `head` or `tail` (or their `_ref` and `_mut`
forms) to take the first or last bytes of the source.
```

To fix it, take the first or last bytes:

```rust
assert_eq!(puns::head::<[u8; 3], [u8; 2]>([1, 2, 3]), [1, 2]);
```

Where no length of a slice makes the sizes meet, the message is "the size of the source cannot be
reached with elements of the trailing slice of the target":

```rust,compile_fail,E0080
let pairs: &[[u8; 2]] = puns::pun_ref(&[1u8, 2, 3]);
```

[`head_ref`] takes as many elements as fit:

```rust
let pairs: &[[u8; 2]] = puns::head_ref(&[1u8, 2, 3]);
assert_eq!(pairs, &[[1, 2]]);
```

A source that ends with a slice gives "the size of the source may not be a size of the target,
depending on the length of its slice", where only some lengths make the size of the target:

```rust,compile_fail,E0080
let bytes: &[u8] = &[1, 2];
let pair: &[u8; 2] = puns::pun_ref(bytes);
```

Check it at run time:

```rust
assert_eq!(puns::try_pun_ref::<[u8], [u8; 2]>(&[1, 2]), Ok(&[1, 2]));
```

The functions of the back refuse an unsized target ("the target is unsized: its extent cannot be
found from the end of the source"):

```rust,compile_fail,E0080
let last: &[u8] = puns::tail_ref::<[u8; 4], [u8]>(&[1, 2, 3, 4]);
```

Name its size, as an array:

```rust
let last: &[u8; 2] = puns::tail_ref(&[1u8, 2, 3, 4]);
assert_eq!(last, &[3, 4]);
```

Three other messages of sizes come from the functions linked below, whose pages show the refused
code:

- "the source can be smaller than the target (if it has a slice, it may be empty)", from the
  functions of the front and the back ([`head_ref`]): take a larger source, or read bytes with
  `from_head` or `from_tail`, which check the length.
- "the source is unsized: where its last bytes start depends on its length, which is only known at
  run time", from the functions of the back ([`tail_ref`]): use `from_tail` on bytes.
- "the target is unsized: where it starts cannot be found from the end of the bytes", from
  [`from_tail`]: use `from_head` or `from_bytes`.

### Alignment

For a reference, `D` needs no greater alignment than `S`, or the `try_` and `from_` functions check
the address at run time. A `[u8; 4]` can be at any address, but a `u32` cannot:

```rust,compile_fail,E0080
let n: &u32 = puns::pun_ref(&[0u8; 4]);
```

```text
cannot pun: the target has a greater alignment than the source.
Use `try_pun_ref` or `try_pun_mut` to check the address at run time.
```

There are three ways to fix it. [`pun`] copies the value, so the address does not matter. A
[`num::u32le`] has an alignment of 1. Otherwise, [`try_pun_ref`] checks the address:

```rust
use puns::num::u32le;

assert_eq!(puns::pun::<[u8; 4], u32>([1, 0, 0, 0]), u32::from_ne_bytes([1, 0, 0, 0]));
assert_eq!(puns::pun_ref::<[u8; 4], u32le>(&[1, 0, 0, 0]).get(), 1);

// The bytes of two `u32`s: the first four are aligned for a `u32`, and the four after the first
// byte are not.
let all: &[u8; 8] = puns::pun_ref(&[0u32; 2]);
let aligned: &[u8; 4] = all[..4].try_into().unwrap();
let shifted: &[u8; 4] = all[1..5].try_into().unwrap();
assert_eq!(puns::try_pun_ref::<[u8; 4], u32>(aligned), Ok(&0));
assert_eq!(puns::try_pun_ref::<[u8; 4], u32>(shifted), Err(puns::Error::Alignment));
```

The functions of the front and the back check no address, and the checked functions of a whole value
do not take a part of the source. So their message suggests other functions:

```rust,compile_fail,E0080
let n: &u16 = puns::tail_ref(&[0u8; 4]);
```

```text
cannot pun: the target has a greater alignment than the source.
Use `tail` to copy it, or `from_tail` to take it
from bytes, whose address is checked at run time.
```

```rust
assert_eq!(puns::tail::<[u8; 4], u16>([0, 0, 1, 0]), u16::from_ne_bytes([1, 0]));
```

[`head_ref`] and [`head_mut`] suggest `head` and `from_head`.

### Initialized bytes

Every byte that `D` requires initialized is initialized in the covered bytes of every value of `S`.
To fix [the example above](#compile-time-errors), declare the padding as a field:

```rust
#[derive(puns::Pun)]
#[repr(C)]
struct Header {
  kind: u8,
  reserved: [u8; 3],
  length: u32,
}

let bytes: &[u8; 8] = puns::pun_ref(&Header { kind: 1, reserved: [0; 3], length: 2 });
assert_eq!(bytes[..4], [1, 0, 0, 0]);
```

In an enum, the padding of any variant counts, since nothing tells a `Circle` from a `Rect` at
compile time. Where `u16` has alignment 2, the byte after the tag of a `Circle` is padding:

```rust,compile_fail,E0080
#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Shape {
  Circle { radius: u16 },
  Rect(u8, bool),
}

let _: [u8; 4] = puns::pun(Shape::Rect(3, true));
```

Declare the padding of each variant as a field:

```rust
#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Shape {
  Circle { reserved: u8, radius: u16 },
  Rect(u8, bool, u8),
}

let bytes: [u8; 4] = puns::pun(Shape::Rect(3, true, 0));
assert_eq!(bytes, [1, 3, 1, 0]);
```

### Proven target

In every value of `S`, the covered bytes are a [valid][how_puns_decides#what-is-a-valid-value] `D`,
and `S` proves the [requirements][how_puns_decides#requirements] of `D` ([Why the pair
decides][how_puns_decides#why-the-pair-decides]). A function that checks nothing refuses a pun that
needs a check:

```rust,compile_fail,E0080
let text: &str = puns::pun_ref(&[0xffu8; 4]);
```

```text
cannot pun: some values of the source are not valid
for the target, or do not prove one of its rules.
Use a `try_*` function to check them at run time.
This is at byte 0 of the target.
```

Its `try_` form makes the check:

```rust
assert_eq!(puns::try_pun_ref::<[u8; 4], str>(b"text"), Ok("text"));
assert_eq!(puns::try_pun_ref::<[u8; 4], str>(&[0xff; 4]), Err(puns::Error::Validity { at: 0 }));
```

[`head`] and [`tail`] have no such form: [`from_head`] and [`from_tail`] check the bytes of the
source.

An eager aim is proven only by the same aim at a pointee of the same
[identity][layouts#the-same-type], and the message says when the pointee has none.

### Accepted by a check

A check that no value can pass is refused. Each [part][how_puns_decides#the-analysis] of `D` must
accept what some value of `S` holds at its place: each scalar outside an enum or a union, some
variant of each enum, and some field of each union. A byte that is always 2 is never a `bool`:

```rust,compile_fail,E0080
let never = puns::try_pun::<puns::num::u8c<2>, bool>(Default::default());
```

```text
cannot pun: no value of the source is valid for the target.
This is at byte 0 of the target.
```

Rules are not solved, so `assert(a > 255)` on a `u8` compiles, and its check always fails.

### Inhabited target

`D` is [inhabited][layouts#uninhabited-types] if `S` is. A pun gives the trailing slice of `D` no
element of an uninhabited type, unless `S` ends with a slice of the same elements at the same place.
An empty slice of such elements is a `D`, but no bytes are such an element. The message is that of
[Accepted by a check](#accepted-by-a-check).

### Writes leave a valid source

What is written through a `&mut D` must leave a valid source that meets its `valid(..)` ranges,
though not always its rules ([Writing through `&mut`](#writing-through-mut)):

- For [`pun_mut`] and [`try_pun_mut`], every value of `D` is such an `S`, and initializes every byte
  that `S` requires initialized.
- For [`head_mut`] and [`tail_mut`], every value of `D`, written over the covered bytes, leaves such
  an `S`, whatever its other bytes hold.
- For [`from_bytes_mut`], [`from_head_mut`] and [`from_tail_mut`], every byte of `D` is initialized.

A `&mut [u8]` to a `str` could write bytes that are not UTF-8:

```rust,compile_fail,E0080
let mut text = String::from("text");
let bytes: &mut [u8] = puns::pun_mut(text.as_mut_str());
```

```text
cannot pun: some values of the target are not valid for the source (or are
padding where the source is not), and could be written through the `&mut`.
Take a `&` if nothing is written, use `head_mut` or `tail_mut` to take only
the bytes that are written, or declare the padding of the target as a field.
```

Every `str` is bytes, so take a `&` to read:

```rust
let text = String::from("text");
let bytes: &[u8] = puns::pun_ref(text.as_str());
assert_eq!(bytes, b"text");
```

An enum gives this message too. A `&mut Drawing` to a `Shape` could write a `Nothing`, or a `Rect`
whose second field is not a `bool`:

```rust,compile_fail,E0080
#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Shape {
  Circle { radius: u16 },
  Rect(u8, bool),
}

#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Drawing {
  Circle { radius: u16 },
  Rect(u8, u8),
  Nothing,
}

let mut shape = Shape::Rect(3, true);
let _: &mut Drawing = puns::pun_mut(&mut shape);
```

A `&` reads it:

```rust
#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Shape {
  Circle { radius: u16 },
  Rect(u8, bool),
}

#[derive(puns::Pun, Clone, Copy)]
#[repr(u8)]
enum Drawing {
  Circle { radius: u16 },
  Rect(u8, u8),
  Nothing,
}

let drawing: &Drawing = puns::pun_ref(&Shape::Rect(3, true));
assert!(matches!(drawing, Drawing::Rect(3, 1)));
```

[`head_mut`] and [`tail_mut`] write only a part of the source, which adds these conditions:

- A struct of `S` with a rule that overlaps the covered bytes lies within them, in no enum, with the
  same rules at the same place in `D`.
- Each enum of `S` lies wholly within or wholly outside the covered bytes, since its tag tells what
  its other bytes may hold. So does each union.
- For [`head_mut`], all of this holds whatever the length of the slice of `S`. If the end of `D` may
  move with it, `S` holds no enum with fields, union or `str`, since the end of `D` could fall
  within one.

A more precise analysis is [not done yet][not_yet].

The message for a struct with a rule is "a struct of the source that has a rule (a size, a length,
an assertion, a region) overlaps the bytes that the `&mut` covers, and a write could break the
rule". Take the struct whole, or only bytes outside it:

```rust
#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(a < b))]
struct Ordered {
  a: u8,
  b: u8,
}

#[derive(puns::Pun)]
#[repr(C)]
struct Entry {
  range: Ordered,
  flags: u8,
}

let mut entry = Entry { range: Ordered { a: 1, b: 2 }, flags: 0 };
*puns::tail_mut::<_, u8>(&mut entry) = 7;
let range: &mut Ordered = puns::head_mut(&mut entry);
range.b = 9;
assert_eq!((entry.range.b, entry.flags), (9, 7));
```

For a part of an enum, the message is "an enum of the source is only partly covered by the `&mut`:
what its tag says of the bytes on one side depends on the other", as in the example of [`head_mut`].
For a part of a union, it is "a union of the source is only partly covered by the `&mut`: the field
that its bytes hold depends on the bytes on both sides":

```rust,compile_fail,E0080
use core::mem::MaybeUninit;

#[derive(puns::Pun, Clone, Copy)]
#[repr(C)]
union Word {
  whole: u16,
  bytes: [u8; 2],
}

let _: &mut MaybeUninit<u8> = puns::head_mut(&mut Word { whole: 1 });
```

Take enums and unions whole:

```rust
#[derive(puns::Pun, Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
enum Shape {
  Circle { radius: u16 },
  Rect(u8, bool),
}

let mut shapes = [Shape::Rect(1, true), Shape::Circle { radius: 2 }];
*puns::head_mut::<_, Shape>(&mut shapes) = Shape::Circle { radius: 5 };
assert_eq!(shapes[0], Shape::Circle { radius: 5 });
```

A part of a string is refused with "a string of the source is only partly covered by the `&mut`:
what is written must be valid with what follows it", as is a slice target of [`head_mut`] that could
end within one. This has no fix, since a write of other bytes could leave bytes that are not UTF-8:

```rust,compile_fail,E0080
let text: &mut str = String::from("text").leak();
let _: &mut [[u8; 2]] = puns::head_mut(text);
```

### No eager aim

`D` holds no eager [aim][aims], and for a `&mut`, nor does `S`, since a write could move the aim
away from its pointee ([Eager aims][soundness#eager-aims]). The functions of a value require `Copy`,
which such a struct is not (E0277). A `&mut` gives this message:

```rust,compile_fail,E0080
use puns::{InPlace, Pun};

/// A pointer to a `u32`, stored as the distance from its own address, in an `i32`.
#[derive(Pun)]
#[repr(transparent)]
struct Ptr {
  #[pun(pointer(pointee: u32))]
  off: InPlace<i32>,
}

let _ = puns::from_bytes_mut::<Ptr>(&mut [0; 4]);
```

```text
cannot pun: the source or the target holds an eager aim, whose pointee is checked with it
and read without a check: a write through a `&mut` could move it away from that pointee.
Write the bytes and check them again with `from_bytes` or `from_head`,
or write only the pointee, in `unsafe` code, with `aim_mut`.
```

Read the value with [`from_bytes`] or [`from_head`] instead, and write the pointee with [`aim_mut`].

### Bytes for a pointee

If `D` holds an eager aim, every byte of `S` is initialized, since the check looks for the pointee
there:

```rust,compile_fail,E0080
use puns::{InPlace, Pun};

/// A pointer to a `u32`, stored as the distance from its own address, in an `i32`.
#[derive(Pun)]
#[repr(transparent)]
struct Ptr {
  #[pun(pointer(pointee: u32))]
  off: InPlace<i32>,
}

/// A byte, three bytes of padding, then a word.
#[derive(Pun)]
#[repr(C)]
struct Padded {
  byte: u8,
  word: u32,
}

let padded = Padded { byte: 0, word: 4 };
let _ = puns::try_pun_ref::<Padded, [Ptr; 2]>(&padded); // Refused.
```

```text
cannot pun: the target holds an eager aim, whose check reads its
pointee in the bytes of the source, and some of them may be padding.
Check the bytes of the source instead, with `from_bytes` or `from_head`.
```

Check bytes instead, as the example of [Aims][aims] does.

[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.aim_mut.html
[`as_bytes`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.as_bytes.html
[`from_bytes_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_bytes_mut.html
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_bytes.html
[`from_head_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_head_mut.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_head.html
[`from_tail_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_tail_mut.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_tail.html
[`head_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.head_mut.html
[`head_ref`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.head_ref.html
[`head`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.head.html
[`num::u32le`]: https://docs.rs/puns/0.3.0-beta.5/puns/num/struct.u32le.html
[`pun_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.pun_mut.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.pun_ref.html
[`pun`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.pun.html
[`tail_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.tail_mut.html
[`tail_ref`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.tail_ref.html
[`tail`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.tail.html
[`try_pun_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.try_pun_mut.html
[`try_pun_ref`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.try_pun_ref.html
[`try_pun`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.try_pun.html
[hci]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns/examples/hci.rs
[macro@Pun#compile-time-errors]: https://docs.rs/puns/0.3.0-beta.5/puns/derive.Pun.html#compile-time-errors
[macro@Pun#views]: https://docs.rs/puns/0.3.0-beta.5/puns/derive.Pun.html#views
[aims]: aims.md
[aims#bounds-of-a-check]: aims.md#bounds-of-a-check
[crate#going-further]: ../README.md#going-further
[how_puns_decides#proven-checked-and-refused]: how_puns_decides.md#proven-checked-and-refused
[how_puns_decides#requirements]: how_puns_decides.md#requirements
[how_puns_decides#the-analysis]: how_puns_decides.md#the-analysis
[how_puns_decides#what-is-a-valid-value]: how_puns_decides.md#what-is-a-valid-value
[how_puns_decides#why-the-pair-decides]: how_puns_decides.md#why-the-pair-decides
[layouts#layout-independence]: layouts.md#layout-independence
[layouts#padding-and-extent]: layouts.md#padding-and-extent
[layouts#the-same-type]: layouts.md#the-same-type
[layouts#uninhabited-types]: layouts.md#uninhabited-types
[not_yet]: not_yet.md
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[rust_version_and_targets#minimum-rust-version]: rust_version_and_targets.md#minimum-rust-version
[soundness#eager-aims]: soundness.md#eager-aims
[soundness#the-address-read-as-an-integer]: soundness.md#the-address-read-as-an-integer
