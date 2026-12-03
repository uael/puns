# The API

Choose a function by what it reinterprets, a typed value or bytes, and by how much of it: the whole,
the front or the back ([the table of functions][crate#going-further]). [`pun`], [`head`], [`tail`],
their `_ref` and `_mut` forms, and [`as_bytes`] check nothing, and refuse a pair that needs a check.
The `try_` and `from_` functions check at run time what the analysis leaves to them ([Proven,
checked and refused][how_puns_decides#proven-checked-and-refused]).

## Reinterpreting a value

For a typed value, [`pun_ref`] and [`pun_mut`] return a reference to the same bytes, and [`pun`] a
copy. Where one of them is refused because some values of the source are not valid targets, its
`try_` form checks those values at run time. [`pun`], [`try_pun`], [`head`] and [`tail`] take and
return values, and require both types to be `Copy`:

```rust
// Reinterpret an `f32` as its bits. A `u32` is a `char` only if it is a Unicode scalar value.
assert_eq!(puns::pun::<f32, u32>(1.0), 0x3f80_0000);
assert_eq!(puns::try_pun::<u32, char>(0xe9), Ok('é'));
assert_eq!(puns::try_pun::<u32, char>(0xd800), Err(puns::Error::Validity { at: 0 }));
```

## Reading bytes

Read bytes from outside the program, such as a file or a packet, with the `from_` functions, and
bytes whose type proves the target with [`pun_ref`]. [`from_bytes`], [`from_bytes_mut`] and
[`as_bytes`] are `try_pun_ref::<[u8], D>`, `try_pun_mut::<[u8], D>` and `pun_ref::<S, [u8]>` with
one type parameter. Prefer them for bytes: `try_pun_ref(&[1, 0])` infers an `[i32; 2]` source, since
an integer literal without a suffix is an `i32` unless something says otherwise.

[`from_head`] and [`from_head_mut`] take a value from the front of the bytes, of the length that the
target's `size` or `len` rule gives, and return the bytes that follow:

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

[`from_tail`] and [`from_tail_mut`] take a sized value from the end of the bytes, and return the
bytes before it:

```rust
use puns::num::u32le;

// Read a checksum from the back of a file.
let file = [b'd', b'a', b't', b'a', 0x78, 0x56, 0x34, 0x12];
let (data, checksum) = puns::from_tail::<u32le>(&file).unwrap();
assert_eq!((data, checksum.get()), (&b"data"[..], 0x1234_5678));
```

The `from_` functions check the size, and the address if the target's alignment is over 1, in the
order that each function's page gives. Then they check the values of the target that the bytes do
not prove, requirements included, and the pointees of its eager [aims] in the same bytes. A view has
its own `from_bytes` and `from_head` ([Views][macro@Pun#views]).

## Taking the front or the back

[`head`], [`head_ref`] and [`head_mut`] take the front of a typed value, and [`tail`], [`tail_ref`]
and [`tail_mut`] its back: for a sized target, the first or last `size_of::<D>()` bytes. A slice
target of [`head_ref`] or [`head_mut`] holds as many elements as fit. Each byte order keeps the low
half of a number at one end:

```rust
use puns::num::{u16be, u32be, u32le};

// The low half of a big-endian number is its last two bytes.
assert_eq!(puns::tail::<u32be, u16be>(0x1234_5678.into()).get(), 0x5678);
assert_eq!(puns::head::<u32le, u8>(0x1234_5678.into()), 0x78);
```

If the size of the front is in the bytes, or the front needs a check, use [`from_head`] instead of
[`head_ref`].

## Writing through `&mut`

A function that returns a `&mut D` also needs the pun to hold the other way: every `D` written
through the reference must leave a valid source ([Writes leave a valid
source](#writes-leave-a-valid-source)). A `#[pun(valid(..))]` range is part of its scalar's layout,
so a write must stay in it. A rule is an expression on the whole struct, which this comparison does
not read, so [`pun_mut`] and [`try_pun_mut`] let a write break a rule of the source, as a write to a
field may. [`head_mut`] and [`tail_mut`] are stricter about rules.

Where [`pun_mut`] is refused because a `D` written through it could leave an invalid source, take a
`&mut` to only the bytes you write, with [`head_mut`] or [`tail_mut`]. A `&mut [u8; 4]` to this note
could write a 2 over its `bool`, but a `&mut` to its last three bytes leaves the `bool` as it is:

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

A requirement is checked only when bytes are read, so the bytes of a value that [`as_bytes`] returns
may fail the check of [`from_bytes`] for the same type once a write has broken a requirement. Check
bytes again when they come from code that may have written them:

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

Every function of `puns`, and every function that the derive generates, is a `const fn`, so a
constant can check bytes while the program compiles. `Result::unwrap` is not `const`, so match on
the result. The implementations of standard traits are not `const` either ([Limits of
Rust][rust_version_and_targets#limits-of-rust]).

```rust
use puns::{
  Pun,
  num::{u16le, u32bec},
};

#[derive(Pun)]
#[repr(C)]
#[pun(assert(hp <= level * 10))]
struct Save {
  magic: u32bec<0x5341_5645>,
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

With 11 hp at level 1, the rule fails, and so does the build ("evaluation panicked: the built-in
save is invalid").

A check of an address does not compile in a constant ([The address read as an
integer][soundness#the-address-read-as-an-integer]). So a checked function compiles in a constant
only where it checks no address: no pointee of an eager aim that `D` holds, at any depth, has an
alignment over 1, and:

- [`try_pun_ref`] and [`try_pun_mut`] where `D` is no more aligned than `S`;
- [`from_bytes`] and [`from_bytes_mut`] where `D` has an alignment of 1;
- [`from_head`] and [`from_head_mut`] where `D` has an alignment of 1, or the bytes are too short
  for the fields of `D` before its slice, since this is checked before the address;
- [`from_tail`] and [`from_tail_mut`] where `D` has an alignment of 1, or the bytes are shorter than
  a `D`, for the same reason.

## Compile-time errors

A refused pun does not compile. Most refusals are panics of `const` blocks in the generic functions
of `puns` (error E0080), which `rustc` evaluates only when it generates code for an instance of the
function, after monomorphization. `cargo check` and editors generate no code, so they do not report
them, while `cargo build` does. So a generic function that calls `puns` compiles until it is
instantiated with a refused pun, and the error then points inside it. The conditions would be trait
bounds, which `cargo check` reports, if stable Rust could bound the value of a constant expression,
as `generic_const_exprs` does on nightly. The derive reports its own errors as its page says
([Compile-time errors of the derive][macro@Pun#compile-time-errors]).

Reinterpreting a struct with padding as bytes is a common mistake with `transmute`. `puns` refuses
it, and the first lines of the error say why:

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
              cannot pun: a byte that the target requires to be initialized is padding in the source.
              This is at byte 1 of the target.
...
note: the above error was encountered while instantiating `fn pun_ref::<Header, [u8; 8]>`
 --> src/main.rs:9:25
  |
9 |   let bytes: &[u8; 8] = puns::pun_ref(&Header { kind: 1, length: 2 });
  |                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Where `u32` has alignment 4, byte 1 of the target is the first of the three bytes of padding after
`kind`. The last note gives the line of the call, because each function evaluates its constant in
its own body, for the types of that call; the lines between locate the failed constant inside
`puns`, and can be skipped. An optimized build may inline the function into its caller before it
evaluates the constant, and the error then names the types, as in `Plan::<Header, [u8; 8]>`, but not
the line of the call. A debug build, such as that of `cargo build`, names it.

The message of a refused pun starts with `cannot pun:`, says why, and names the byte of the target
where the cause is at one byte. It names only the first cause that `puns` finds, in this order: an
eager aim that the function cannot keep, the sizes, an unspecified layout, padding, no value of the
source valid for the target, a check that the function cannot make, then the alignment. For a
`&mut`, an eager aim of the source or the target, then what a write leaves, come last. So fixing one
cause may reveal the next. A message longer than 1,024 bytes is cut there.

## The conditions of the functions

The page of each function lists, under "Compile-time errors", the conditions under which a call
compiles, and this section defines those that functions share, each with the message of its refusal.
The *covered bytes* are the bytes of a value of `S` that the target takes: all of them for [`pun`]
and the other functions of a whole value, the first or last for [`head`], [`tail`] and their `_ref`
and `_mut` forms. Two conditions are defined in other chapters: [layout
independence][layouts#layout-independence], and [no address check in a constant](#in-a-constant).

### Sizes

- *Same extent*: whatever the length of its slice, every value of `S` has an
  [extent][layouts#padding-and-extent] that a `D` can have. For sized types, `size_of::<S>() ==
  size_of::<D>()`.
- *An extent in common*: some length of the slice of `S` gives it an extent that a `D` can have. The
  check at run time tells whether the value has such an extent, and whether the `D` of that extent,
  with any padding after its slice, fits in the value. For sized types, `size_of::<S>() ==
  size_of::<D>()`.
- *Room for the target*: every value of `S` has an extent at least that of the smallest `D`. For
  sized types, `size_of::<S>() >= size_of::<D>()`.
- *Sized source and target*: `S` and `D` are sized, because where the last bytes of an unsized value
  start is known only at run time, and an unsized target has no size to count from the end of `S`.
  [`from_tail`] takes a value from the end of bytes.

A pun of a whole value needs a target of the same size. A larger source gives this message:

```rust,compile_fail,E0080
let pair: [u8; 2] = puns::pun([1u8, 2, 3]);
```

```text
cannot pun: the source is larger than the target.
Use `head` or `tail` (or their `_ref` and `_mut` forms) to take the first or last bytes of the source.
```

To fix it, take the first or last bytes:

```rust
assert_eq!(puns::head::<[u8; 3], [u8; 2]>([1, 2, 3]), [1, 2]);
```

The other messages of sizes, with their fixes:

- "the source is smaller than the target": choose a target of the source's size.
- "the size of the source cannot be reached with elements of the trailing slice of the target": take
  the first or last bytes, as `head_ref::<[u8; 3], [[u8; 2]]>` does.
- "the size of the source may not be a size of the target, depending on the length of its slice":
  check it at run time with `try_pun_ref` or `try_pun_mut`.
- "the source can be smaller than the target (if it has a slice, it may be empty)", from `head_ref`
  or `head_mut`: read bytes with `from_head`, which checks the length.
- "the source is unsized: where its last bytes start depends on its length, which is only known at
  run time", from the functions of the back: use `from_tail` on bytes.
- "the target is unsized: its extent cannot be found from the end of the source": name its size, as
  an array (`tail_ref::<[u8; 4], [u8; 2]>`).
- "the target is unsized: where it starts cannot be found from the end of the bytes", from
  `from_tail`: use `from_head` or `from_bytes`.

### Alignment

`D` needs no greater alignment than `S`, so that a reference to a `D` at the address of an `S` is
aligned. The `try_` and `from_` functions check the address at run time instead, except in a
constant. A `[u8; 4]` can be at any address, but a `u32` cannot:

```rust,compile_fail,E0080
let n: &u32 = puns::pun_ref(&[0u8; 4]);
```

```text
cannot pun: the target has a greater alignment than the source.
Use `try_pun_ref` or `try_pun_mut` to check the address at run time.
```

[`pun`] copies the bytes into a `u32`, so the address does not matter. A [`num::u32le`] has an
alignment of 1, so a reference to four bytes can be reinterpreted as one. Otherwise, [`try_pun_ref`]
checks the address at run time:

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

The functions of the front and the back check no address, so their message suggests `head` or
`tail`, which copy, and `from_head` or `from_tail`, which check the address of bytes.

### Initialized bytes

Every byte that `D` requires initialized is initialized in the covered bytes of every value of `S`.
The message is "a byte that the target requires to be initialized is padding in the source" ([the
example above](#compile-time-errors)). To fix it, declare the padding as a field, so that it is
initialized; in an enum, declare the padding of each variant:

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

### Proven target

In every value of `S`, the covered bytes are a [valid][how_puns_decides#what-is-a-valid-value] `D`,
and `S` proves the [requirements][how_puns_decides#requirements] of `D` ([Why the pair
decides][how_puns_decides#why-the-pair-decides]). A function that checks nothing refuses a pun that
needs a check, as for a `#[pun(valid(..))]` range or a rule of the target that the source does not
prove:

```rust,compile_fail,E0080
let text: &str = puns::pun_ref(&[0xffu8; 4]);
```

```text
cannot pun: some values of the source are not valid for the target, or do not prove one of its rules.
Use a `try_*` function to check them at run time.
This is at byte 0 of the target.
```

```rust
assert_eq!(puns::try_pun_ref::<[u8; 4], str>(b"text"), Ok("text"));
assert_eq!(puns::try_pun_ref::<[u8; 4], str>(&[0xff; 4]), Err(puns::Error::Validity { at: 0 }));
```

An eager aim is proven only by the same aim at a pointee of the same
[identity][layouts#the-same-type]. Where the pointee has none, this message goes on with "The source
or the target has an eager aim at a pointee whose type has no identity, so that not even the same
aim proves it", and says which types have none.

### Accepted by a check

Each [part][how_puns_decides#the-analysis] of `D` accepts what some value of `S` holds at its place:
each scalar outside an enum or a union, some variant of each enum, and some field of each union. The
check at run time then tests that the bytes are a valid `D` and meet its requirements. A pair where
no value of `S` is a valid `D` is refused rather than checked, since the code that asks for it is a
mistake. The analysis does not solve rules, so a pair whose rules no value meets, such as `assert(a
> 255)` on a `u8`, compiles, and its check always fails. A byte that is always 2 is never a `bool`:

```rust,compile_fail,E0080
let never = puns::try_pun::<puns::num::u8c<2>, bool>(Default::default());
```

```text
cannot pun: no value of the source is valid for the target.
This is at byte 0 of the target.
```

### Inhabited target

`D` is [inhabited][layouts#uninhabited-types], and the elements of its trailing slice, if any, have
a value or size 0. An empty slice of elements without a value is a `D`, but no bytes are such an
element, so the pun is refused, with the message of [Accepted by a check](#accepted-by-a-check).

### Writes leave a valid source

Any `D` may be written through a `&mut D`, so what is written must leave a valid source that meets
the `valid(..)` ranges of the source, though not always its rules ([Writing through
`&mut`](#writing-through-mut)).

- For [`pun_mut`] and [`try_pun_mut`], every value of `D` is such an `S`: every byte that `S`
  requires initialized is initialized in every value of `D`.
- For [`head_mut`] and [`tail_mut`], every value of `D`, written over the covered bytes, leaves such
  an `S`, whatever its other bytes hold. A struct of `S` that has a rule and overlaps the covered
  bytes must lie within them, be in no enum, and have the same rules at the same place in `D`. Each
  enum of `S` lies wholly within or wholly outside the covered bytes, since its tag tells what its
  other bytes may hold. For [`head_mut`], this holds whatever the length of the slice of `S`, and if
  `D` ends with a slice whose extent may differ from that of `S`, `S` holds no enum with fields,
  union or `str`, since the end of `D` could fall within one.
- For [`from_bytes_mut`], [`from_head_mut`] and [`from_tail_mut`], every byte of every value of `D`
  is initialized, as bytes are.

Here, a value of the target written through the `&mut` could be bytes that are not UTF-8:

```rust,compile_fail,E0080
let mut text = String::from("text");
let bytes: &mut [u8] = puns::pun_mut(text.as_mut_str());
```

```text
cannot pun: some values of the target are not valid for the source (or are padding where the source is not), and could be written through the `&mut`.
```

Nothing is written through a shared reference, and every `str` is bytes, so take a `&` to read:

```rust
let text = String::from("text");
let bytes: &[u8] = puns::pun_ref(text.as_str());
assert_eq!(bytes, b"text");
```

A `&mut` to the first or last bytes is refused where it overlaps a struct that has a rule ("a struct
of the source that has a rule (a size, a length, an assertion, a region) overlaps the bytes that the
`&mut` covers, and a write could break the rule"). Take the struct whole, which keeps its rule a
requirement of its type, or only bytes outside it:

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

It is also refused where it covers only a part of an enum ("an enum of the source is only partly
covered by the `&mut`: what its tag says of the bytes on one side depends on the other"), of a union
("a union of the source is only partly covered by the `&mut`: the field that its bytes hold depends
on the bytes on both sides") or of a string ("a string of the source is only partly covered by the
`&mut`: what is written must be valid with what follows it"). Take enums and unions whole; a string
has no fix, since a write of other bytes could leave bytes that are not UTF-8.

### No eager aim

`D` holds no eager [aim][aims]. For a `&mut`, `S` holds none either ([Eager
aims][soundness#eager-aims] says why). The functions of a value require `Copy`, which a struct with
an eager aim is not, so the compiler refuses them first (E0277). A `&mut` gives this message:

```text
cannot pun: the source or the target holds an eager aim, whose pointee is checked with it and read without a check: a write through a `&mut` could move it away from that pointee.
```

Read the value with [`from_bytes`] or [`from_head`] instead, and write the pointee with [`aim_mut`],
from a pointer to the bytes that hold both.

### Bytes for a pointee

If `D` holds an eager [aim][aims], every byte of every value of `S` is initialized, since the check
looks for its pointee in the bytes of the source:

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
cannot pun: the target holds an eager aim, whose check reads its pointee in the bytes of the source, and some of them may be padding.
Check the bytes of the source instead, with `from_bytes` or `from_head`.
```

To fix this pun, check bytes, which are all initialized ([Reading a pointee][aims#reading-a-pointee]
shows `Ptr` read from bytes).

[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.aim_mut.html
[`as_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.as_bytes.html
[`from_bytes_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes_mut.html
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes.html
[`from_head_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head_mut.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[`from_tail_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail_mut.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail.html
[`head_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head_mut.html
[`head_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head_ref.html
[`head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head.html
[`num::u32le`]: https://docs.rs/puns/0.3.0-beta.2/puns/num/struct.u32le.html
[`pun_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_mut.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_ref.html
[`pun`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun.html
[`tail_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail_mut.html
[`tail_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail_ref.html
[`tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail.html
[`try_pun_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun_mut.html
[`try_pun_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun_ref.html
[`try_pun`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun.html
[macro@Pun#compile-time-errors]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#compile-time-errors
[macro@Pun#views]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#views
[aims]: aims.md
[aims#reading-a-pointee]: aims.md#reading-a-pointee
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
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[soundness#eager-aims]: soundness.md#eager-aims
[soundness#the-address-read-as-an-integer]: soundness.md#the-address-read-as-an-integer

