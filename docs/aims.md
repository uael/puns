# Aims

Binary formats point from one place of their bytes to another: a header gives the offset of a table,
and the self-relative pointers of [`nearest`] store the distance from their own address to what they
point at. An *aim* is the [rule][rules] of a struct that describes such a pointer, or a region of
the struct's tail, and the value that it points at is its *pointee*. An aim says three things:

- Where its pointee is ([`layout::Start`]): at a *stored place*, the struct's address plus an offset
  that an expression over the struct gives, or at the *cursor* of the struct's tail, which moves to
  the end of each pointee placed there.
- How large the pointee is ([`layout::Extent`]): what the pointee stores, a length that an
  expression gives, a size in bytes, or the rest of the tail.
- When the pointee is checked ([`layout::Check`]): with the struct (*eager*), as a pointee at a
  stored place always is, or when it is read (*lazy*).

The type of a pointee is a [`Pointee`], which is a [`Pun`][trait-pun] type, or a [`Thin<T,
M>`][`Thin`], which stores before it the metadata of a pointer to `T` as an `M`, so that a pointer
of one format points at any `T`. The derive declares aims with `pointer(..)` on a field and
`regions(..)` on the last field ([Aims][macro@Pun#aims]), and the field of an eager aim is an
[`InPlace<T>`][`InPlace`].

## Checking an aim

A check of a struct with an eager aim finds the pointee in the bytes it reads: those of
[`from_bytes`], [`from_head`] and [`from_tail`], or the source of a `try_` function. The pointee
must be within them, aligned, and of a size that its type has. All of it is checked, its own eager
aims included, and what it stores before its value first. A check allocates nothing, and its time
grows with the bytes, since no two pointees share a byte ([The order of the
pointees](#the-order-of-the-pointees)).

A value that holds an eager aim exists only where its pointee was checked, so a safe method that the
derive writes reads the pointee without a check ([Eager aims][soundness#eager-aims] says why). Only
the same aim, at the same place of the source, with a pointee of the same
[identity][layouts#the-same-type], proves one, since that pointee was checked where the source was
made. So a `Pair<O: Pun>` that points at a `Pair<O>` proves itself, but not with an unbounded `O`. A
union holds no eager aim, since which of its fields its bytes are would depend on pointees checked
after it.

### Bounds of a check

The stack of a check does not grow with the depth of the data, in a `const` too, so a check fits an
embedded target ([`AIM_PARTS`] gives the figures). The check returns [`Error::Limit`] at two bounds:
one on the bytes of the pointees of shared aims, so that a check of a cycle through shared aims
ends, and one on how deep pointees nest where they cannot wait for a check of their type, which
`AIM_PARTS` states.

In a `const`, Rust allows 128 frames of evaluation by default. A check in a `const` stays within
them whatever the depth of the data if the pointees that hold eager aims are of one type, two values
of that type fit in the 128 frames, and the value at the top is no deeper than such a value.
Otherwise the check nests values in place, up to `AIM_PARTS` parts, which may need a higher
[`recursion_limit`].

## The order of the pointees

The pointees of the aims at a stored place are in the *order of a copy*: depth first, each value
before its pointees, the elements of a list in order. In a struct, the pointees of the aims that its
fields hold come first, in field order, then those of its own aims, in the order of their fields,
since the fields are checked before the rules that read them. What a pointee stores before its value
is checked before the pointee, so the pointee of an aim held there comes first.

Each pointee, with what it stores before its value, starts at or after the end of every one before
it, and of the value that the check reads: after it for [`from_head`], [`from_bytes`] and the `try_`
functions, before it for [`from_tail`]. Bytes that no aim reaches may lie between them. So no two
pointees share a byte, none overlaps a value that holds another's aim, and a cycle fails with
[`Error::Validity`]. The pointees form a tree, which a write with [`aim_mut`] relies on: in bytes
that one check accepted, as `nearest` loads a region, a pointee is reached through its aim only.

An aim declared `shared` may lead to a pointee that other aims reach, anywhere in the bytes, the
struct included. What it reaches is checked once for each path to it, in a check of its own, and
shares bytes with other pointees. So [`aim_mut`] does not compile for a shared aim, its caller
answers for an aim within what a shared aim reaches, and a cycle through shared aims, or many paths
to one pointee, end with [`Error::Limit`] rather than [`Error::Validity`].

## Regions

A *region* is a named range of the last field of a struct, at the cursor: regions follow each other,
each as large as its size rule or its type says, and the last one without a size takes the rest of
the field ([`regions`][macro@Pun#regions]). A lazy region requires only that its pointee fits in the
tail, so its type affects neither the struct's value nor a proof, unless the pointee stores its
length, which places the next.

The read of a region with a type checks the region, as [`from_bytes`] checks bytes, and returns an
error if it is not a value of its type. Since safe code may write the fields after the check, a lazy
region that no longer fits is truncated, and a region whose expression fails takes the rest of the
field. The read looks for the pointees of the region's eager aims within the struct's bytes, after
the region unless the aim is shared. So a pointer in a region may point at a later region, but not
outside the struct. Each read is a check of its own, which does not know what another claimed, so
the pointers of two regions may lead to one pointee.

## Reading a pointee

The derive writes a method that reads the pointee of each named aim, and finds it as the check does.
That of an eager aim is safe and checks nothing, and relies on the provenance of the reference to
the value ([The provenance of a reference to a value with an eager
aim][soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]). Unsafe code that owns
the bytes writes a pointee with [`aim_mut`], from a pointer to the bytes that hold both, and names
the aim as [`AimOf`] says.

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
[support]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/tests/support/aims.rs
[`recursion_limit`]: https://doc.rust-lang.org/1.99.0/reference/attributes/limits.html#r-attributes.limits.recursion_limit

[`AIM_PARTS`]: https://docs.rs/puns/0.3.0-beta.2/puns/constant.AIM_PARTS.html
[`AimOf`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.aim_mut.html
[`Error::Limit`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html#variant.Limit
[`Error::Validity`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html#variant.Validity
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.InPlace.html
[`layout::Check`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Check.html
[`layout::Extent`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Extent.html
[`layout::Start`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/enum.Start.html
[`Pointee`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pointee.html
[trait-pun]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[`Thin`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.Thin.html
[layouts#the-same-type]: layouts.md#the-same-type
[macro@Pun#aims]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#aims
[macro@Pun#regions]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#regions
[rules]: rules.md
[soundness#eager-aims]: soundness.md#eager-aims
[soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: soundness.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim


