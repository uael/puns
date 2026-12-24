# Aims

Binary formats point from one place of their bytes to another: a header gives the offset of a table,
and the self-relative pointers of [`nearest`] store the distance from their own address to what they
point at. An *aim* is the [rule][rules] of a struct that describes such a pointer, or a region of
the struct's tail, and the value that it points at is its *pointee*. An aim says three things:

- Where its pointee is: at a *stored place*, the struct's address plus an offset that an expression
  over the struct gives, or at the *cursor* of the struct's tail, which moves to the end of each
  pointee placed there.
- How large the pointee is: what the pointee stores, a length that an expression gives, a size in
  bytes, or the rest of the tail.
- When the pointee is checked: with the struct (*eager*), or when it is read (*lazy*). A pointee at
  a stored place is eager, since it may be anywhere in the bytes that hold the struct, which a
  reference to the struct does not bound.

The type of a pointee is a [`Pointee`], either a [`Pun`][trait-pun] type or a
[`Thin<T, M>`][`Thin`], which stores before it the metadata of a pointer to `T` as an `M`, so that a
pointer of one format points at any `T`. The derive declares aims with `pointer(..)` on a field and
`regions(..)` on the last field ([Aims][macro@Pun#aims]), and the field of an eager aim is an
[`InPlace<T>`][`InPlace`].

## Checking an aim

A check of a struct with an eager aim finds the pointee, aligned and whole, in the bytes it reads:
those of [`from_bytes`], [`from_head`] and [`from_tail`], or the source of a `try_` function. It
checks all of it, its own eager aims included. A check allocates nothing, and its time grows with
the bytes, since pointees share no byte unless a shared aim reaches them ([The order of the
pointees](#the-order-of-the-pointees)).

A value that holds an eager aim exists only where its pointee was checked, so a safe method reads
the pointee without a check ([Eager aims][soundness#eager-aims]). Only the same aim at the same
place of the source, with a pointee of the same [identity][layouts#the-same-type], proves one, since
that pointee was checked where the source was made. So a `Pair<O: Pun>` that points at a `Pair<O>`
proves itself, but not with an unbounded `O`. A union holds no eager aim, since which field its
bytes are would depend on pointees checked after it.

### Bounds of a check

A check nests the pointees of a type that points at itself in place, and hands the deeper ones to a
loop for each type of pointee, so its stack does not grow with the depth of the data, and it fits
an embedded target. It stops at the bounds of [`Error::Limit`]. In a `const`, Rust allows 128 frames
of evaluation by default, and a check stays within them whatever the depth of the data if:

- the pointees that hold eager aims are of one type;
- two values of that type fit in the 128 frames;
- the value at the top is no deeper than such a value.

Otherwise it nests values in place, up to [`AIM_PARTS`] parts, which may need a higher
[`recursion_limit`]. A pointee at the cursor is within its struct and shares no byte with the other
pointees there, so regions nest as deep as the parts allow.

## The order of the pointees

The pointees of the aims at a stored place are in the *order of a copy*: depth first, each value
before its pointees, the elements of a list in order. In a struct, the pointees of its fields' aims
come first, in field order, then those of its own aims, in the order of their fields, since the
fields are checked before the rules that read them. What a pointee stores before its value is
checked first, so the pointee of an aim held there comes before the pointee that stores it.

Each pointee, with what it stores before its value, starts at or after the end of every one before
it, and of the value that the check reads (after it, or before it for [`from_tail`]), with any bytes
between. So these pointees share no byte, and a cycle fails with [`Error::Validity`]. They form a
tree, which [`aim_mut`] relies on: in bytes that one check accepted, a pointee is reached through
its aim only, unless what a shared aim reaches overlaps it.

An aim declared `shared` may lead anywhere in the bytes, to a pointee that other aims reach. What it
reaches is checked once for each path, in a check of its own, since telling a second path from a
second aim would take a memory of the bytes checked, which a check does not keep. So [`aim_mut`]
does not compile for a shared aim, and a cycle through shared aims, or many paths to one pointee,
end with [`Error::Limit`].

## Regions

A *region* is a named range of the last field of a struct, at the cursor, sized as
[`regions`][macro@Pun#regions] says. A lazy region requires only that its size can be computed and
that it fits in the tail, aligned for its type. A proof compares only the alignment of its type, and
the type itself where the region stores its size.

A struct may hold both regions and pointers, and so may the pointee of a region. The read of a
region with a type checks it as [`from_bytes`] does. Since safe code may write the fields after the
check, a lazy region that no longer fits is truncated, and one whose expression fails takes the rest
of the field. The pointees of its eager aims are looked for within the struct, after the region
unless the aim is shared, and each read is a check of its own, so the pointers of two regions may
lead to one pointee, and a pointer of a region into a later region.

## Reading a pointee

The derive writes a method that reads the pointee of each named aim, and finds it as the check does.
Unsafe code that owns the bytes writes a pointee with [`aim_mut`], and names the aim as [`AimOf`]
says.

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

[`tests/support/aims.rs`][support] declares a self-relative pointer this way, as `nearest` does.

[`nearest`]: https://docs.rs/nearest
[support]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/tests/support/aims.rs
[`recursion_limit`]: https://doc.rust-lang.org/1.99.0/reference/attributes/limits.html#r-attributes.limits.recursion_limit

[`AIM_PARTS`]: https://docs.rs/puns/0.3.0-beta.4/puns/constant.AIM_PARTS.html
[`AimOf`]: https://docs.rs/puns/0.3.0-beta.4/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.aim_mut.html
[`Error::Limit`]: https://docs.rs/puns/0.3.0-beta.4/puns/enum.Error.html#variant.Limit
[`Error::Validity`]: https://docs.rs/puns/0.3.0-beta.4/puns/enum.Error.html#variant.Validity
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_bytes.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_tail.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.4/puns/struct.InPlace.html
[`Pointee`]: https://docs.rs/puns/0.3.0-beta.4/puns/trait.Pointee.html
[trait-pun]: https://docs.rs/puns/0.3.0-beta.4/puns/trait.Pun.html
[`Thin`]: https://docs.rs/puns/0.3.0-beta.4/puns/struct.Thin.html
[layouts#the-same-type]: layouts.md#the-same-type
[macro@Pun#aims]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#aims
[macro@Pun#regions]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#regions
[rules]: rules.md
[soundness#eager-aims]: soundness.md#eager-aims
