# Aims

Binary formats point from one place in their bytes to another. A file header gives the offset of a
table, and a self-relative pointer, such as those of [`nearest`], gives the distance from its own
address to what it points at. In `puns`, the [rule][rules] of a struct that describes such a pointer
is an *aim*, and the value that it leads to is the aim's *pointee*. An aim can also describe a
region of the struct's tail.

This pointer leads to a `u32`, and stores its distance in an `i32`:

```rust
use puns::{InPlace, Pun};

/// A pointer to a `u32`, stored as the distance from its own address, in an `i32`.
#[derive(Pun)]
#[repr(transparent)]
struct Ptr {
  #[pun(pointer(pointee: u32))]
  off: InPlace<i32>,
}

// A distance of 4, to the word after the pointer.
let words = [4u32, 7];
let ptr = puns::from_head::<Ptr>(puns::as_bytes(&words)).unwrap().0;
assert_eq!(ptr.pointee(), &7);
// A distance of 8 is past the bytes, and -4 before them.
assert!(puns::from_head::<Ptr>(puns::as_bytes(&[8u32, 7])).is_err());
assert!(puns::from_head::<Ptr>(puns::as_bytes(&[(-4i32).cast_unsigned(), 7])).is_err());
```

[`from_head`] checked the pointee with the pointer, so `pointee` is a safe method that checks
nothing.

An aim says three things about its pointee:

- *Where it is.* The pointee is at a *stored place*, which is the struct's address plus an offset
  that an expression over the struct gives, or at the *cursor* of the struct's tail, which moves to
  the end of each pointee placed there.
- *How large it is.* The size is what the pointee itself stores, a length that an expression gives,
  a size in bytes, or the rest of the tail.
- *When it is checked.* An *eager* aim is checked with the struct, and a *lazy* one when its pointee
  is read. An aim at a stored place is always eager, because its pointee may lie outside the struct,
  and a reference to the struct does not say which bytes around it may be read.

An offset from the start of a file is an aim only in a struct that starts there. Elsewhere, as in an
entry of a table, store it as a number, and read what it leads to with [`from_head`] on the bytes
from that offset on.

The derive declares aims with `pointer(..)` on a field and `regions(..)` on the last field
([Aims][macro@Pun#aims]). The field of an eager aim is an [`InPlace<T>`][`InPlace`], which no safe
code can make. The type of a pointee is a [`Pointee`]: a [`Pun`][trait-pun] type, or a
[`Thin<T, M>`][`Thin`], which is a `T` with the metadata of a pointer to it, such as the length of a
slice, stored before it as an `M`. With `Thin`, a pointer of one format can point at any `T`.

## Checking an aim

The check of a struct with an eager aim also checks the pointee, and then the eager aims of that
pointee, so one call checks a whole list or tree. Each pointee must be aligned for its type, and lie
whole in the bytes that the check reads: those given to [`from_bytes`], [`from_head`] or
[`from_tail`], or the source of a `try_` function. A check allocates nothing. Its time grows with
the number of bytes, because two pointees share no byte unless a shared aim reaches them ([The order
of the pointees](#the-order-of-the-pointees)).

A value that holds an eager aim exists only where its pointee was checked, which is why a safe
method can read the pointee without a check ([Eager aims][soundness#eager-aims]). It is also why
only the same aim proves one: it must be at the same place of the source, with a pointee of the same
[identity][layouts#the-same-type], since that pointee was checked where the source was made. The
source must also hold the target's eager aims in the same order, a separate one for each, since [the
order of the pointees](#the-order-of-the-pointees) is part of what was checked. If one of them is
left to a check, that check follows all of them. So a `Pair<O: Pun>` that points at a `Pair<O>`
proves itself, while one whose `O` has no bound does not.

A union cannot hold an eager aim, because which of its fields the bytes are would depend on pointees
that are checked after it.

### Bounds of a check

A list of a million elements may be a million pointees, each reached through the one before it. The
stack of a check does not grow with that depth, so it fits an embedded target. Where the type of a
pointee may lead back to itself through eager aims, the check hands the pointee to a loop, one for
each such type. It checks the others in place, nested in the check of the struct that points at
them, since their types bound how deep they nest. A type counts as one that may lead back to itself
also where it leads to a type without an [identity][layouts#the-same-type], or to more types than
the check looks at, which are 32.

A loop holds 32 pointees that wait for others. Where more wait, as the terms of a long sum do while
the check goes down its first operand, the check takes one of few bytes at once, in a loop of its
own. These loops nest as deep as the logarithm of the bytes, and each takes the stack that
[`AIM_PARTS`] gives. The check fails at the bounds that [`Error::Limit`] states. `rustc` nests the
functions of these loops too, so many types that lead to one another need a higher
[`recursion_limit`] ([Limits of Rust][rust_version_and_targets#limits-of-rust]).

In a `const`, Rust allows 128 frames of evaluation by default. A check stays within them, whatever
the depth of the data, if:

- the pointees whose type may lead back to itself are of one type;
- two values of that type fit in the 128 frames, with the calls that follow an aim of the second, or
  three values where a shared aim is followed, since what it reaches is checked in a check of its
  own;
- the value at the top is no deeper than such a value, the pointees that nest in place included;
- at most 32 of the pointees of that type wait for others at once.

Otherwise it nests a loop for each such type, or more values in place, which may need a higher
[`recursion_limit`]. Two kinds of pointees nest in place although their type may lead back to
itself: those of a type without an identity, and those at the cursor, since they are within their
struct and share no byte with the other pointees there. They nest up to [`AIM_PARTS`] parts of their
layouts. So the number of parts also limits how deep regions nest.

## The order of the pointees

A check must end on any bytes, even if pointers form a cycle, and it keeps no record of the bytes
that it has checked. So the pointees at a stored place must follow an order, in which each one
starts at or after the end of the one before it:

```rust
use puns::{InPlace, Pun};

/// Two offsets from the start of the struct, each of a byte.
#[derive(Pun)]
#[repr(C)]
struct Two {
  #[pun(pointer(left: u8))]
  left: InPlace<u8>,
  #[pun(pointer(right: u8))]
  right: InPlace<u8>,
}

let two = puns::from_head::<Two>(&[2, 3, 7, 9]).unwrap().0;
assert_eq!((two.left(), two.right()), (&7, &9));
// The pointee of `right` before that of `left`, then both at the same byte.
assert!(puns::from_head::<Two>(&[3, 2, 7, 9]).is_err());
assert!(puns::from_head::<Two>(&[2, 2, 7, 9]).is_err());
```

It is the *order of a copy*, that of a program that writes each value and then its pointees, depth
first, with the elements of a list in order:

- In a struct, the pointees of the aims within its fields come first, in field order. Those of its
  own aims follow, in the order of their fields, since the fields are checked before the rules that
  read them. So where an entry has a `key` that points at a text, and a `value` that holds a pointer
  of its own, what `value` points at comes before the text of `key`.
- What a pointee stores before its value is checked first. So the pointee of an aim held there comes
  before the pointee that stores it.
- All of them come after the whole value that the check reads, its trailing slice included, or before
  it for [`from_tail`]. Other bytes may lie between any two. For pointees within the struct, see
  [Regions](#regions).

So these pointees share no byte, and a cycle fails with [`Error::Validity`], since it leads back to
bytes that come earlier. They form a tree, which [`aim_mut`] relies on: in bytes that one check
accepted, a pointee is reached through its aim only, unless what a shared aim reaches overlaps it.

An aim declared `shared` does not follow this order. It may lead anywhere in the bytes, to a pointee
that other aims reach:

```rust
use puns::{InPlace, Pun};

/// Where the lowest and the highest number are, which may be the same one.
#[derive(Pun)]
#[repr(C)]
struct Bounds {
  #[pun(pointer(shared low: u8))]
  low: InPlace<u8>,
  #[pun(pointer(shared high: u8))]
  high: InPlace<u8>,
}

let bounds = puns::from_head::<Bounds>(&[2, 2, 7]).unwrap().0;
assert_eq!((bounds.low(), bounds.high()), (&7, &7));
```

What a shared aim reaches is checked in a check of its own, once for each path that leads there,
since the check has no record that would tell a second path from a second aim. So a cycle through
shared aims, or many paths to one pointee, end with [`Error::Limit`], and [`aim_mut`] does not
compile for a shared aim.

## Regions

A *region* is a named range of the last field of a struct, at the cursor, with the size that
[`regions`][macro@Pun#regions] gives it. Regions are lazy unless `eager` stands before their name,
as in `regions(eager origin: Point = 4, rest)`. For a lazy region, the check of the struct requires
only that its size can be computed, and that it fits in the tail, aligned for its type. The bytes of
a lazy region with a type are checked at each read, as [`from_bytes`] checks bytes. So to prove a
lazy region, the source needs one whose type has the same alignment, or the same type where the
region stores its size.

The expression of a size cannot name another region. So one that reads a length stored after another
region computes again where that length is, as in the QUIC packets of [`transport.rs`].

Safe code may write the fields after the check. A lazy region that no longer fits is then truncated,
and one whose expression fails takes the rest of the field.

A struct may hold both regions and pointers, and so may the pointee of a region. An eager region is
checked with the struct, so the pointees of its eager aims follow [the order of the
pointees](#the-order-of-the-pointees): they are after the value that the check reads, or before it
for [`from_tail`]. Those of a lazy region are looked for within the struct, after the region unless
the aim is shared. Each read of it is a check of its own, so the pointers of two lazy regions may
lead to one pointee, and a pointer of a lazy region into a later region.

So a table and the texts that its entries point at are one struct, whose table is a lazy region:

```rust
use puns::{InPlace, Pun};

/// How long a text is, and where it is, from the start of the entry.
#[derive(Pun)]
#[repr(C)]
struct Entry {
  length: u8,
  #[pun(pointer(text: str, len = length))]
  start: InPlace<u8>,
}

/// A number of entries of 2 bytes, the entries, then their texts.
#[derive(Pun)]
#[repr(C)]
struct Table {
  count: u8,
  #[pun(regions(entries: [Entry] = count * 2, texts))]
  data: [u8],
}

let bytes = [2, 3, 4, 4, 5, b'r', b'e', b'd', b'b', b'l', b'u', b'e'];
let entries = puns::from_bytes::<Table>(&bytes).unwrap().entries().unwrap();
assert_eq!((entries[0].text(), entries[1].text()), ("red", "blue"));
```

No method gives a `&mut` to a region. To change a number in one, take a `&mut` to its bytes in the
last field with [`from_bytes_mut`], and then write again the checksum that covers them, if any.

## Reading a pointee

The derive writes a method that reads the pointee of each named aim, and finds it as the check does
([Aims][macro@Pun#aims]). Unsafe code that owns the bytes can write a pointee with [`aim_mut`],
which takes the aim as an [`AimOf`].

No safe code makes a struct that has an eager aim. So a program that produces such a format writes
its bytes, offsets included, and checks them with [`from_bytes`] before it hands them on.

[`tests/support/aims.rs`][support] declares self-relative pointers to values, slices and strings, as
`nearest` does.

[`nearest`]: https://docs.rs/nearest
[support]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns/tests/support/aims.rs
[`transport.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns/examples/transport.rs
[`recursion_limit`]: https://doc.rust-lang.org/1.99.0/reference/attributes/limits.html#r-attributes.limits.recursion_limit

[`AIM_PARTS`]: https://docs.rs/puns/0.3.0-beta.5/puns/constant.AIM_PARTS.html
[`AimOf`]: https://docs.rs/puns/0.3.0-beta.5/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.aim_mut.html
[`Error::Limit`]: https://docs.rs/puns/0.3.0-beta.5/puns/enum.Error.html#variant.Limit
[`Error::Validity`]: https://docs.rs/puns/0.3.0-beta.5/puns/enum.Error.html#variant.Validity
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_bytes.html
[`from_bytes_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_bytes_mut.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_tail.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.5/puns/struct.InPlace.html
[`Pointee`]: https://docs.rs/puns/0.3.0-beta.5/puns/trait.Pointee.html
[trait-pun]: https://docs.rs/puns/0.3.0-beta.5/puns/trait.Pun.html
[`Thin`]: https://docs.rs/puns/0.3.0-beta.5/puns/struct.Thin.html
[layouts#the-same-type]: layouts.md#the-same-type
[macro@Pun#aims]: https://docs.rs/puns/0.3.0-beta.5/puns/derive.Pun.html#aims
[macro@Pun#regions]: https://docs.rs/puns/0.3.0-beta.5/puns/derive.Pun.html#regions
[rules]: rules.md
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[soundness#eager-aims]: soundness.md#eager-aims
