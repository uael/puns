# Aims

This chapter says how `puns` checks and reads an [aim][how_puns_decides#aims] and its pointee. An
aim ([`layout::Aim`]) says three things, and every combination of them is an aim that `puns` checks
and reads:

- Where the pointee is ([`layout::Start`]). It is at the address of the struct plus an offset, or at
  the *cursor* of the tail of the struct. The offset is an `i128` in two's complement that an
  expression over the struct gives, as for the self-relative pointers of [`nearest`]. The cursor is
  where the pointee of the aim at the cursor before it ends, from the start of the tail, as for
  regions. The value of a pointee at the cursor is aligned for it by its offset from the start of
  the struct, so that where a pointee is depends on the bytes, not on their address.
- How large it is ([`layout::Extent`]). Its size is the size of its value with its *metadata*, the
  length of its tail if it is unsized, as `size_of_val` gives. The metadata is given in one of
  three ways. The pointee stores it, as a length before its value or in its sized fields, or as
  nothing if it is sized. An expression over the struct gives the length. Or the length is the one
  of a size in bytes, which an expression gives, or which is what remains of the tail of the
  struct.
- When it is checked ([`layout::Check`]): with the struct (*eager*), or when it is read (*lazy*).
  A pointee at a stored place is eager, since nothing but the bytes that hold the struct bounds
  where it is, and a reference to the struct does not give them. Only a pointee at the cursor may
  be lazy.

The pointee is a [`Pointee`]: the value of a [`Pun`][trait-pun] type, or a [`Thin<T, M>`][`Thin`].
A `Thin<T, M>` stores the metadata of a pointer to `T` before it, as an `M`: the length of a list
or a text, or nothing for a sized `T`. So a pointer of one format points at any `T` as a
`Thin<T, M>`. The type of the pointee is named in the hidden list of the rules of the struct. A
check reaches the checks of the pointee through that list, so a type that points at itself is
checked by a recursive call. A read names the type that it returns through the same list.

## Checking an aim

- A check of a struct with an eager aim finds the pointee, in the bytes that the check reads:
  those of [`from_bytes`], [`from_head`] and [`from_tail`], or the source of a `try_` function.
  The pointee must be within them, aligned for its type, of a size that its type has, and every
  part of it is checked, what it stores before its value first, its own eager aims included, one
  level deeper. These functions check the pointees of a type that points at itself in place. In
  the same pass, they hand the deeper ones over to a loop for each type of pointee, so that their
  stack does not grow with the data, in a `const` too, and is small enough for an embedded target
  ([`AIM_PARTS`] says how much). A pointee that is claimed in the [order of a
  copy](#the-order-of-the-pointees) shares no byte with another, so the time of a check grows with
  the bytes. A pointee at the cursor is within its struct and shares no byte with the others
  there, and so is one that ends with the tail of a struct that holds no other eager aim. So
  regions, and such pointees, nest at any depth that the parts allow. These functions allocate
  nothing, and stop at a bound ([Bounds of the checks][limits#bounds-of-the-checks]).
- So a reference to a struct with an eager aim is a reference to a valid pointee, which code reads
  without a check, through a safe method that the derive writes. No function makes a value that
  holds an eager aim ([`pun`], [`try_pun`], [`zeroed`] and the other functions that return a
  value do not compile). No function gives a `&mut` to or from one ([`pun_mut`], [`try_pun_mut`],
  [`from_bytes_mut`] and the `_mut` parts). No function checks one from a source whose bytes may
  be padding ([`try_pun_ref`] from such a source). Only the same aim, at the same place of the
  source, of a pointee of the same identity, proves one, since its pointee was checked where the
  source was made. An instance of a generic type has an identity only if its parameters are
  bounded by `Pun` ([The same type][layouts#the-same-type]), so a `Pair<O: Pun>` that points at a
  `Pair<O>` proves itself, and a `Pair<O>` with an unbounded `O` does not. A union does not hold an
  eager aim: which of its fields its bytes are would depend on pointees that a check checks after
  it.
- A lazy aim, at the cursor, requires only that its pointee fits in the tail, since the next one
  starts where it ends. The type of the pointee does not affect the value of the struct, nor a
  proof, unless the pointee stores its length, which places the next one. What reads the pointee
  checks it then. Where safe code wrote the fields of the struct so that a region does not fit, the
  read truncates it to the tail, and a size whose expression fails takes what remains. That read
  is a check of its own, of the bytes of the struct. It claims the pointees of the eager aims of
  the region in the order of a copy, from the end of the region. It does not know what another
  check claimed, so the pointers of two lazy regions may lead to one pointee, and a pointer of a
  region may lead into a later region.

## The order of the pointees

The pointees of the aims at a stored place are in the *order of a copy*: depth first, each value
before its pointees, the elements of a list in order. In a struct, the pointees of the aims that
its fields hold come first, in the order of the fields, then those of its own aims, in the order of
the fields that declare them, since the fields are checked before the rules, which read them. What
a pointee stores before its value is checked before the pointee is claimed, so the pointee of an
aim that it holds comes before the pointee that stores it.

Each pointee, with what it stores before its value, starts at or after the end of every one before
it, and of the value that the check reads: after it for [`from_head`], [`from_bytes`] and the
`try_` functions, before it for [`from_tail`]. Bytes that no aim reaches may be between them. So no
two pointees share a byte, and none overlaps a value that holds the aim of another. A cycle, which
reaches a pointee again, is refused with [`Error::Validity`]. The pointees form a tree, which a
write of a pointee with [`aim_mut`] relies on. The check keeps one cursor, the end of the last
pointee, and, for a pointee that waits for a loop, where the pointees after it start, which bound
its own.

A pointee that ends where the tail of its struct ends (`size = ..`) is within the struct, as a
pointee at the cursor is, and is not counted in this order. One that starts before the struct is
refused.

An aim declared `shared` may lead to a pointee that other aims reach, anywhere in the bytes, within
the struct too. It and what it reaches are not counted, and are checked in place. So is the pointee
of an aim within what it reaches, shared or not, since other aims may reach that one as well.
[`aim_mut`] does not compile for a shared aim, and its caller answers for an aim within what a
shared aim reaches. So a cycle through shared aims, or many paths to one pointee, end with
[`Error::Limit`] when the pointees checked reach twice the bytes read, and not with
[`Error::Validity`]. Shared pointees do not use the loops, so their depth is bounded by
[`AIM_PARTS`].

## Declaring aims

The derive declares aims through two options ([Aims][macro@Pun#aims]), one for each place where a
pointee is. `pointer(..)` goes on a field, whose integer is where the pointee is unless an
expression of the option says otherwise. `regions(..)` goes on the last field, whose tail the
regions cut. A pointer is eager, and a region eager or lazy. They compose: a struct with regions
may hold pointers, and the pointee of a region may hold pointers too. The read of the region looks
for their pointees within the bytes of the struct, after the region unless the pointer is shared.
So a pointer in a region may point at another region, but not at a byte outside the struct.

A struct with an eager aim holds its field (the offset of a pointer, or the bytes of eager regions)
in an [`InPlace<T>`][`InPlace`], which no code makes. So no safe code makes a value of the struct.
Such a value exists only where `puns` checked its pointee, or where unsafe code put it, and that
code then upholds the same. A struct with an eager aim is not `Clone`, `Copy` or `Default`, since an
`InPlace` is none of these. [`tests/support/aims.rs`][support] declares a self-relative pointer
this way, as `nearest` does.

## Reading a pointee

The pointee is read by the methods that the derive writes for an aim with a name, which find it as
the check does. An eager one is safe and checks nothing: the value exists only with a valid pointee.
It reads the pointee through the reference to the value, which has the provenance of the bytes of
the pointee under the tree borrows model of Miri, the model that `puns` follows for the reads of
pointees ([The provenance of a reference to a value with an eager
aim][what_puns_relies_on#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]). Under
stacked borrows, a reference gives access to the bytes of its referent only, so such a read of a
pointee outside the value is not allowed there. Unsafe code that owns the bytes writes a pointee
with [`aim_mut`], from a pointer to the bytes that hold both. It names the aim by its name, a field
of the constant `AIMS` that the derive writes ([`AimOf`]). A lazy region checks its pointee when it
reads it.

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

[`nearest`]: https://docs.rs/nearest
[support]: https://github.com/uael/puns/blob/v0.2.4/puns/tests/support/aims.rs

[`AIM_PARTS`]: https://docs.rs/puns/0.2.4/puns/constant.AIM_PARTS.html
[`AimOf`]: https://docs.rs/puns/0.2.4/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.2.4/puns/fn.aim_mut.html
[`Error::Limit`]: https://docs.rs/puns/0.2.4/puns/enum.Error.html#variant.Limit
[`Error::Validity`]: https://docs.rs/puns/0.2.4/puns/enum.Error.html#variant.Validity
[`from_bytes_mut`]: https://docs.rs/puns/0.2.4/puns/fn.from_bytes_mut.html
[`from_bytes`]: https://docs.rs/puns/0.2.4/puns/fn.from_bytes.html
[`from_head`]: https://docs.rs/puns/0.2.4/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.2.4/puns/fn.from_tail.html
[`InPlace`]: https://docs.rs/puns/0.2.4/puns/struct.InPlace.html
[`layout::Aim`]: https://docs.rs/puns/0.2.4/puns/layout/struct.Aim.html
[`layout::Check`]: https://docs.rs/puns/0.2.4/puns/layout/enum.Check.html
[`layout::Extent`]: https://docs.rs/puns/0.2.4/puns/layout/enum.Extent.html
[`layout::Start`]: https://docs.rs/puns/0.2.4/puns/layout/enum.Start.html
[`Pointee`]: https://docs.rs/puns/0.2.4/puns/trait.Pointee.html
[`pun_mut`]: https://docs.rs/puns/0.2.4/puns/fn.pun_mut.html
[trait-pun]: https://docs.rs/puns/0.2.4/puns/trait.Pun.html
[`pun`]: https://docs.rs/puns/0.2.4/puns/fn.pun.html
[`Thin`]: https://docs.rs/puns/0.2.4/puns/struct.Thin.html
[`try_pun_mut`]: https://docs.rs/puns/0.2.4/puns/fn.try_pun_mut.html
[`try_pun_ref`]: https://docs.rs/puns/0.2.4/puns/fn.try_pun_ref.html
[`try_pun`]: https://docs.rs/puns/0.2.4/puns/fn.try_pun.html
[`zeroed`]: https://docs.rs/puns/0.2.4/puns/fn.zeroed.html
[how_puns_decides#aims]: how_puns_decides.md#aims
[layouts#the-same-type]: layouts.md#the-same-type
[limits#bounds-of-the-checks]: limits.md#bounds-of-the-checks
[macro@Pun#aims]: https://docs.rs/puns/0.2.4/puns/derive.Pun.html#aims
[what_puns_relies_on#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: what_puns_relies_on.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
