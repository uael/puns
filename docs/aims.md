# Aims

With [aims][how_puns_decides#aims], a struct describes a self-relative pointer, as [`nearest`]
stores them, or a region of its tail. An aim ([`layout::Aim`]) says where its pointee is
([`layout::Start`]): at a *stored place*, the struct's address plus an offset that an expression
over the struct gives, or at the *cursor* of the struct's tail, which moves to the end of each
pointee placed there. It says how large the pointee is ([`layout::Extent`]): its size with its
*metadata*, the length of its tail if it is unsized. It says when the pointee is checked
([`layout::Check`]): with the struct (*eager*), as a pointee at a stored place always is, or when it
is read (*lazy*). The pages of these types give the details.

The pointee is a [`Pointee`]: the value of a [`Pun`][trait-pun] type, or a [`Thin<T, M>`][`Thin`],
which stores before it the metadata of a pointer to `T` as an `M`, so that a pointer of one format
points at any `T`.

## Checking an aim

A check of a struct with an eager aim finds the pointee in the bytes it reads: those of
[`from_bytes`], [`from_head`] and [`from_tail`], or the source of a `try_` function. The pointee
must be within them, aligned, and of a size that its type has. All of it is checked, its own eager
aims one level deeper, and what it stores before its value first.

These functions check in place the pointees of a type that points at itself, and in the same pass
hand the deeper ones to a loop for each type of pointee: such a pointee *waits* for its type's loop.
So their stack does not grow with the data, in a `const` too, and fits an embedded target
([`AIM_PARTS`] says how much). They allocate nothing, and stop at a bound ([Bounds of the
checks][limits#bounds-of-the-checks]). A check *claims* a pointee by recording its bytes as taken,
so that no other pointee shares them. Pointees claimed in the [order of a
copy](#the-order-of-the-pointees) share no byte, so a check's time grows with the bytes. A pointee
at the cursor is within its struct and shares no byte with the other pointees there, so regions nest
as deep as the parts allow.

A value that holds an eager aim exists only where its pointee was checked, so a safe method that the
derive writes reads the pointee without a check ([Eager aims][soundness#eager-aims] says why). Only
the same aim, at the same place of the source, with a pointee of the same identity, proves one,
since that pointee was checked where the source was made. So a `Pair<O: Pun>` that points at a
`Pair<O>` proves itself, but not with an unbounded `O` ([Generic types][macro@Pun#generic-types]). A
union holds no eager aim, since which of its fields its bytes are would depend on pointees checked
after it.

A lazy aim, at the cursor, requires only that its pointee fits in the tail, since the next starts
where it ends. The pointee's type affects neither the struct's value nor a proof, unless the pointee
stores its length, which places the next. The read checks the pointee, and truncates a region that
does not fit ([`regions`][macro@Pun#regions]). It is a check of its own over the struct's bytes,
which claims the pointees of the region's eager aims in the order of a copy, from the end of the
region. It does not know what another check claimed, so the pointers of two lazy regions may lead to
one pointee, and a pointer of a region may lead into a later region.

## The order of the pointees

The pointees of the aims at a stored place are in the *order of a copy*: depth first, each value
before its pointees, the elements of a list in order. In a struct, the pointees of the aims that its
fields hold come first, in field order, then those of its own aims, in the order of their fields,
since the fields are checked before the rules that read them. What a pointee stores before its value
is checked before the pointee is claimed, so the pointee of an aim held there comes before the
pointee that stores it.

Each pointee, with what it stores before its value, starts at or after the end of every one before
it, and of the value that the check reads: after it for [`from_head`], [`from_bytes`] and the `try_`
functions, before it for [`from_tail`]. Bytes that no aim reaches may lie between them. So no two
pointees share a byte, none overlaps a value that holds another's aim, and a cycle fails with
[`Error::Validity`]. The pointees form a tree, which a write with [`aim_mut`] relies on: in bytes
that one check accepted, as `nearest` loads a region, a claimed pointee is reached through its aim
only, unless what a shared aim reaches overlaps it. The check keeps one cursor, the end of the last
pointee, and, for a pointee that waits for a loop, where the pointees after it start, which bounds
its own.

An aim declared `shared` may lead to a pointee that other aims reach, anywhere in the bytes, the
struct included. It and what it reaches, through shared aims or not, are not counted, and are
checked in a check of their own, whose loops take them at any depth. A shared pointee is checked
once for each path to it, so a claim within it would be made once per path, and telling a second
path from a second aim would take a memory of the bytes checked, which a check does not keep.
[`aim_mut`] does not compile for a shared aim, and its caller answers for an aim within what a
shared aim reaches. For the same reason, a cycle through shared aims, or many paths to one pointee,
end with [`Error::Limit`] at its bound, not with [`Error::Validity`]: the check stops there, before
the parts after it, valid or not.

## Declaring aims

The derive declares aims with `pointer(..)` and `regions(..)` ([Aims][macro@Pun#aims]). They
compose: a struct with regions may hold pointers, and so may the pointee of a region. The read of a
region looks for their pointees within the struct's bytes, after the region unless the pointer is
shared. So a pointer in a region may point at another region, but not outside the struct.

The field of an eager aim is an [`InPlace<T>`][`InPlace`], whose documentation says why no safe code
makes a value of the struct. [`tests/support/aims.rs`][support] declares a self-relative pointer
this way, as `nearest` does.

## Reading a pointee

The derive writes methods that read the pointee of an aim with a name, and find it as the check
does. That of an eager aim is safe and checks nothing, and relies on the provenance of the reference
to the value ([The provenance of a reference to a value with an eager
aim][what_puns_relies_on#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]). Unsafe code
that owns the bytes writes a pointee with [`aim_mut`], from a pointer to the bytes that hold both,
and names the aim as [`AimOf`] says.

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
[support]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/tests/support/aims.rs

[`AIM_PARTS`]: https://docs.rs/puns/0.3.0-beta.2/puns/constant.AIM_PARTS.html
[`AimOf`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.aim_mut.html
[`Error::Limit`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html#variant.Limit
[`Error::Validity`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html#variant.Validity
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.InPlace.html
[`layout::Aim`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Aim.html
[`layout::Check`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Check.html
[`layout::Extent`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Extent.html
[`layout::Start`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Start.html
[`Pointee`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pointee.html
[trait-pun]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[`Thin`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.Thin.html
[how_puns_decides#aims]: how_puns_decides.md#aims
[macro@Pun#generic-types]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#generic-types
[limits#bounds-of-the-checks]: limits.md#bounds-of-the-checks
[macro@Pun#aims]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#aims
[macro@Pun#regions]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#regions
[what_puns_relies_on#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: what_puns_relies_on.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
[soundness#eager-aims]: soundness.md#eager-aims
