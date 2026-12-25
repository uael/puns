# Layouts

`puns` decides a pun by comparing the *layouts* of its two types. The layout of a type is its size,
its alignment and the offsets of its fields, [as the Rust Reference defines them][type-layout],
together with the values that each scalar may hold and the [rules] of each struct. [`Pun`] gives it
as the constant `Pun::LAYOUT`, which the [analysis][how_puns_decides#the-analysis] reads.

## Padding and extent

A byte that may be uninitialized is *padding*, such as a byte of a struct that no field covers. A
pun is refused if its target requires such a byte to be initialized ([Initialized
bytes][api#initialized-bytes]).

The *extent* of a value is its size up to the end of its trailing slice. It leaves out the padding
that may follow the slice, which [`size_of_val`] counts. A `repr(C)` struct of a `u32` and a `[u8]`
of one element has an extent of 5 bytes, and a size of 8 where `u32` has alignment 4. A `size` rule
gives the extent of a value, and [`from_head`] reads it to know how many bytes the value takes. A
struct whose last field has such a rule ends where that field ends. So for an Ethernet frame that
holds an IPv4 packet with a `size` rule, [`from_head`] returns the padding of the frame as the rest.

## Scalars

A *scalar* is bytes read as one unsigned integer in a byte order, with a set of valid values. A
`bool` is 0 or 1, a `char` is in one of two ranges, and a `NonZero` is anything but 0. A scalar that
restricts its values has 1 to 16 bytes, and one that accepts any bytes may have any size. A [`Spec`]
describes a scalar. A scalar that [`Spec::maybe_uninit`] describes is padding wherever a source is
read.

## Patterns

A *pattern* is a trailing slice of bytes that an automaton must accept ([`Dfa`]). A `str` is one,
whose automaton accepts UTF-8. To prove a pattern, the analysis runs its automaton over what the
source holds there. Where that does not prove it, the whole string is checked at run time.

## Enums and their tags

An enum with fields tells the variant of a value by one scalar at a fixed place, its *tag*. A check
reads the tag first, then the fields of its variant. The tag is of one of two kinds:

- A *direct tag* is an unsigned integer at the start of the enum, before the fields of every variant,
  with one value for each variant.
- A *niche* is a scalar of the largest variant whose values Rust restricts, and that no field of
  another variant covers. The other variants are the values that this scalar never holds.

A tag is never padding. In an enum of a primitive representation, such as `repr(u8)`, it holds the
discriminant. In a `repr(C)` enum, it has the size of a C enum ([The tag of a `repr(C)`
enum][soundness#the-tag-of-a-reprc-enum]). In an enum of the `Rust` representation, the derive finds
it by experiments ([The tag of an enum of the `Rust`
representation][soundness#the-tag-of-an-enum-of-the-rust-representation]).

### Niches

An `Option<bool>` is one byte. `Some` holds the `bool`, 0 or 1, which leaves 2 for `None`:

```rust
assert_eq!(size_of::<Option<bool>>(), 1);
assert_eq!(puns::try_pun::<u8, Option<bool>>(2), Ok(None));
assert_eq!(puns::try_pun::<u8, Option<bool>>(1), Ok(Some(true)));
```

A crate cannot restrict the values of a type on stable Rust, so every niche comes from the language
or the standard library: `bool`, `char`, `NonZero`, pointers that are never null, the tags of enums,
and a few types of `std`. A struct has the niches of its fields. `puns` does not know the niche of a
scalar declared by hand ([`Scalar`]), unless its `Spec` declares the type that its bytes are
([`Spec::stored_as`]), such as a `NonZero`.

[What `puns` assumes](#what-puns-assumes) says which niche `rustc` takes, and which of its values.

## Unions

The language has not decided which bytes a union may hold. The Rust Reference states only this
([`r-undefined.validity.union`][union validity]):

> Obviously, all values that can be created entirely in safe code are valid. If the union has a
> zero-sized field, then every possible value is valid.

Some proposals let a union hold any bytes, and others require its bytes to be one of its fields
([Validity of unions][ucg-73], [Adopt Minimum Union Validity Rules][ucg-494]). Safe code may also
write one field over another. `puns` accepts only what is sound under all of them:

- As a target, a union needs the bytes of one of its fields to be a valid value of that field. The
  bytes past that field are not checked, since the narrowest proposal asks for no more, and safe
  code that writes the field cannot always make them. A union is proven by any one field that the
  source proves, and is otherwise checked field by field.
- As a source, a union tells nothing about its bytes, not even that they are initialized, as the
  Reference says of one with a field of size 0. Only the same union proves it. It may hold a value
  even if none of its fields has one, though safe code cannot make such a value. So neither the
  union nor a variant or a struct that holds it is uninhabited as a source.

The check of a union tries its fields in order, and stops at the first one that the source proves
whatever safe code writes. A field that only a [requirement][how_puns_decides#requirements] of the
source proves does not stop it, because the field fails where safe code broke the requirement, and
the check then goes on to the later ones. The pun is refused if one of the fields tried would read a
byte that may be padding in the source, as every byte of a union there may be. A field reads the
bytes that it checks, those that a rule in it reads, and all the bytes of a struct whose rule [reads
them by offset][rules#reading-the-bytes-of-the-value].

A field of a `packed` union may be unaligned ([`r-layout.repr.c.union.size-align`][c union],
[`r-layout.repr.alignment.packed-fields`][packed fields]), so `puns` checks its bytes, and makes no
reference to it.

## `MaybeUninit` and `PhantomData`

`MaybeUninit<T>` is padding with the size and the alignment of `T`. It accepts any bytes,
uninitialized ones included, and as a source it proves only a target that accepts those too. What is
written through a `&mut` stays in the source, so a pun of a `&mut` is decided in both directions: a
`&mut T` is made from a `&mut MaybeUninit<T>` only if `T` requires no byte initialized, and a
`&mut MaybeUninit<T>`, which may write uninitialized bytes, only from a source that accepts them
there. `MaybeUninit<T>` is `Pun` only if `T` is, so that it never holds an `UnsafeCell`.

`PhantomData<T>` is a scalar with no bytes, so types that differ only in phantom parameters or
lifetimes have the same layout ([What deriving `Pun` means][soundness#what-deriving-pun-means]).

## Uninhabited types

A type is *[uninhabited]* if it has no values. `Infallible` and an enum without variants are, and so
is a struct, a variant or a non-empty array that holds an uninhabited type.

- A pun from an inhabited type to an uninhabited one is refused.
- In a target, an uninhabited variant or union field matches no bytes. The analysis and the check
  leave it out, so bytes with the tag of such a variant fail the check. If they compared it like the
  others, a variant of a `repr(u8)` enum whose field is uninhabited would be proven from a variant
  whose field is not, since no byte of a type of size 0 is compared.
- In a source, an uninhabited variant needs no proof against an enum. Against another target, its
  tag is read as a value that the source may hold, and a struct that holds an uninhabited type is
  compared field by field.
- A slice of an uninhabited type has one value, the empty one. A pun that may give it an element is
  refused, unless the source ends with a slice of the same elements at the same place.

## Unspecified layouts

Rust leaves some layouts to the compiler, which may choose differently in its next version
([`r-layout.guarantees`], [`r-layout.repr.rust.unspecified`]). A part of a type with such a layout
has an *unspecified layout*:

- The order of the fields of a struct or a tuple of the `Rust` representation, and so its size.
  Where `u16` has alignment 2, `struct Triple(u8, u16, u8)` may be 4 or 6 bytes: `rustc` makes it 4,
  and [`-Zrandomize-layout`] on `nightly-2026-11-17` makes it 6 under some seeds. The order that
  this flag chooses depends on the seed and on the type's path, its crate included. It does not move
  the fields of a tuple, though Rust allows it.
- The tag of an enum of the `Rust` representation: where and how its discriminant is stored, and its
  values ([`r-items.enum.discriminant.repr-rust`], [`mem::discriminant`]).
- The niches of `Option` and `Result`, except where `core` documents them.

By default, a pun depends only on layouts that Rust documents ([What Rust
documents][soundness#what-rust-documents]) and on those that `puns` [assumes](#what-puns-assumes).
Any other unspecified layout is proven only by the same type, or field by field. So bytes cannot be
checked as this struct, since nothing tells which byte is the `bool`:

```rust,compile_fail,E0080
// This example is about the default build, without the `unstable` feature.
const _: () = assert!(!puns::layout::UNSTABLE);

#[derive(puns::Pun)]
struct Flagged {
  value: u8,
  flag: bool,
}

let flagged: &Flagged = puns::from_bytes(&[1u8, 1]).unwrap();
```

```text
cannot pun: the pun depends on a part of the source or of the target with an unspecified layout
(a struct or a tuple of the `Rust` representation, or an enum of it, `Option` and `Result`
included, whose layout `puns` does not assume): another compiler, or `-Zrandomize-layout`,
could arrange it otherwise. Only the same type at the same place proves it.
Add `#[repr(C)]` (or `#[repr(u8)]` to an enum), or enable the `unstable` feature of `puns`.
This is at byte 0 of the target.
```

To fix it, add `#[repr(C)]`, which fixes the order of the fields:

```rust
#[derive(puns::Pun)]
#[repr(C)]
struct Flagged {
  value: u8,
  flag: bool,
}

let flagged: &Flagged = puns::from_bytes(&[7u8, 1]).unwrap();
assert!(flagged.flag);
```

### Writing to an unspecified layout

A `&mut` has two other messages, which suggest the same fixes. A tuple takes no `repr`, so they
suggest a `repr(C)` struct in its place. The first message is that of [`pun_mut`] and the other
functions of a whole value:

```rust,compile_fail,E0080
let _: &mut [u8; 2] = puns::pun_mut(&mut (true, 1u8));
```

```text
cannot pun: what may be written through the `&mut` must leave a valid source,
which has a part with an unspecified layout (a struct, a tuple or an enum of the
`Rust` representation): the analysis does not tell what a write leaves there.
Add `#[repr(C)]` (or `#[repr(u8)]` to an enum), or enable the `unstable` feature of `puns`. A
tuple takes no `repr`: put a `repr(C)` struct in its place, or take a `&` if nothing is written.
```

A `repr(C)` struct does not fix this pun, since a `u8` written over the `bool` may be 2. Neither
does the `unstable` feature. Reading the bytes needs no `&mut`:

```rust
let bytes: &[u8; 2] = puns::pun_ref(&(true, 1u8));
assert_eq!(bytes, &[1, 1]);
```

The second message is that of [`head_mut`] and [`tail_mut`], here over a tuple:

```rust,compile_fail,E0080
use core::mem::MaybeUninit;

#[derive(puns::Pun)]
#[repr(C)]
struct Record {
  pair: (u8, u16),
  last: u8,
}

let _ = puns::head_mut::<Record, [MaybeUninit<u8>; 4]>(&mut Record { pair: (1, 2), last: 3 });
```

```text
cannot pun: the `&mut` covers a part of the source with an unspecified layout (a struct, a
tuple or an enum of the `Rust` representation), which only a `&mut` to the same type may write.
Add `#[repr(C)]` (or `#[repr(u8)]` to an enum), or enable the `unstable` feature of `puns`. A
tuple takes no `repr`: put a `repr(C)` struct in its place, or take a `&` if nothing is written.
```

This pun too is refused with the feature, since uninitialized bytes written over the tuple would not
be a valid `(u8, u16)`. Take the tuple as itself:

```rust
#[derive(puns::Pun)]
#[repr(C)]
struct Record {
  pair: (u8, u16),
  last: u8,
}

let mut record = Record { pair: (1, 2), last: 3 };
let pair: &mut (u8, u16) = puns::head_mut(&mut record);
pair.1 = 7;
assert_eq!(record.pair, (1, 7));
```

### The `unstable` feature

With the `unstable` feature, `puns` relies on the layout that `rustc` chose, and
[`layout::UNSTABLE`] is `true`. A pun that compiles without the feature does the same with it, and
more puns compile, such as the one of `Flagged` above without its `#[repr(C)]`. A pun stays sound
for the build that compiles it, but may stop compiling, or check other bytes, with the next `rustc`
or under `-Zrandomize-layout`.

Prefer a `repr` where you can choose one. The feature is for types that cannot have one, such as an
`Option` of a tuple whose niche depends on the order of its fields, or the types of another crate.

### Layout independence

Without the `unstable` feature, `puns` has *layout independence*: whether a pun is proven, checked
or refused, what it checks, and which values a check accepts are the same in every layout that Rust
allows. A pun that would depend on an unspecified layout is refused. One that depends on the layout
of an [assumed](#what-puns-assumes) enum fails to compile if `rustc` lays the enum out otherwise,
rather than change what it does.

This holds of a pun, not of a type. Some of the puns of `(u8, u8)` below are proven, and others are
refused:

| Function and pair, without the feature | Kind | Why |
|---|---|---|
| `pun` of `[u8; 2]` as `(u8, u8)`, and back | proven | any bytes, in either order |
| [`as_bytes`] of a `(bool, u8)`, or `pun` of it as `[u8; 2]` | proven | both bytes are initialized, in either order |
| `pun` of `[u8; 4]` as `(u8, u16)` | proven | it requires only initialized bytes, wherever its padding is |
| `pun` of a `repr(C)` struct that holds a `Rust` struct `M` as itself, or `head` of it as that `M` | proven | the [same type](#the-same-type) at the same place |
| `pun` of a non-generic enum of the `Rust` representation as itself | proven | the [same type](#the-same-type) |
| `pun` of a generic enum of the `Rust` representation, such as `enum E<T> { A(T), B(u16) }`, as itself | proven | the layout that `puns` assumes, or else the same type with the same parameters |
| `pun` of `[bool; 2]` as `(bool, u8)` | proven | either byte may be the `bool`, and both are one |
| `pun` of `[NonZero<u16>; 2]` as `(NonZero<u16>, u16)` | proven | both places hold a `NonZero<u16>` |
| `pun` of `(u8, u8)` as a `repr(C)` union of a `Rust` struct and a `[u8; 2]` | proven | the `[u8; 2]` takes any bytes |
| `pun` of `Option<u16>` as a `repr(C)` struct of a `u16` tag and a `MaybeUninit<u16>` | proven | the tag 0 or 1, then the value, as assumed |
| `try_pun` of bytes as `Option<bool>` | checked | the layout is [assumed](#what-puns-assumes), and checked when compiling |
| `pun` of a generic enum whose parameter is only in a `PhantomData`, such as `enum P<T> { A(u8, PhantomData<T>), B(u16) }`, as itself | refused | the layout is not assumed, since `PhantomData<T>` has size 0, and the derive cannot name the identity of `T` |
| `try_pun` of `[u8; 2]` as `(bool, u8)` | refused | the byte that must be 0 or 1 is either byte |
| `head` of `(u16, u8)` as `[u8; 2]` | refused | the second byte is padding where the `u8` comes first, which Rust allows and `rustc` does not choose |
| `try_pun` of bytes as `struct P { a: u8, b: u8 }` with the rule `a < b` | refused | the rule reads `a`, which is either byte |
| `try_pun` of `(u8, u8)` as a `repr(C)` struct of a `bool` and a `u8` | refused | `(0, 2)` passes in one order only |
| `try_pun` of `(u8, u8)` as `NonZero<u16>` | refused | each byte that the check reads may hold either field |
| any pun of a `Triple` as another type, or of another type as a `Triple` | refused | it may be 4 or 6 bytes |
| `try_pun` of bytes as `Option<(bool, u16)>`, or as an enum with a variant `A(bool, bool)` | refused | where the niche is depends on the order of the fields |

Two things may still differ between two layouts. One is the message of a refusal: `pun` of a
`Triple` as a `[u8; 4]` is refused for its unspecified layout, or, where it has 6 bytes, because the
source is larger. The other is which field each byte holds, since the compiler chooses it, as for
[`transmute`]:

```rust
let pair: (u8, u8) = puns::pun([1u8, 2]);
assert!(pair == (1, 2) || pair == (2, 1));
```

Layout independence assumes that the compiler places the fields of a struct as `rustc` does ([How
`rustc` places fields][soundness#how-rustc-places-fields]), and that two types that derive `Pun`
have two identities ([How the derive names a type](#how-the-derive-names-a-type)).

### What a check may read

A pun is refused if its check would read a byte of the source that holds a different field in some
layout that Rust allows, even where both orders accept the same values. So `try_pun` of a `(u8, u8)`
as a `[bool; 2]` is refused. Each byte of an array holds the same element in every layout, so from
an array the pun is allowed:

```rust
assert!(puns::try_pun::<[u8; 2], (bool, bool)>([1, 0]).is_ok());
assert!(puns::try_pun::<[u8; 2], (bool, bool)>([1, 2]).is_err());
```

Only the bytes that a check reads count:

- An enum reads its tag, then the fields of its variant. Where the source has an enum whose tag has
  the same place, size and byte order, a byte under a variant counts only for the source values of
  that variant.
- The elements of an array [share their check][how_puns_decides#parts-that-share-a-check]. Where the
  source has elements of the same size at the same places, each reads the same bytes of its element.
  Otherwise, every byte under the array counts.
- A checked [rule][rules] may read any byte of its struct.

### How a part with an unspecified layout is proven

Without the feature, `puns` uses only what every order of the fields of a `Rust` struct or tuple has
in common. It uses every byte of the struct where every order makes the same bytes, which needs both
of these:

- The struct's size is the sum of its fields' sizes, rounded up to its alignment, and no rule reads
  its bytes by offset.
- At most one field has a size. Or the struct has no rule, each field's size is a multiple of every
  field's alignment, and the fields with a size are all bytes of any value without rules, as in
  `(u8, [u8; 3])`, or all of the same layout, fixed at any depth, without an eager aim, as in
  `(bool, bool)`. A field with an eager aim is excluded because the check takes the pointees in the
  order in which the fields are declared, so two orders of the fields may not accept the same bytes.

A field of size 0 has no byte, so its place does not count, unless it has a rule: the struct is then
proven only by itself.

Otherwise, less is known of the struct:

- As a source, it holds initialized bytes if it does in every order.
- As a target with no rule, whose size is the same in every order, it is proven field by field, each
  field at every place where it may be, as the rows of `[bool; 2]` and `[NonZero<u16>; 2]` above
  show.
- Any other struct, such as one with a rule, is proven only by itself. A `Rust` enum that is not
  assumed proves and is proven only by itself.

No check replaces a proof there, except that of a target union of which the source proves a field
after the first. That field accepts whatever the earlier ones do not, so the answer is the same in
every layout. The pun then compiles only if every byte under the part is initialized in the source.

### What `puns` assumes

Rust does not document how an enum of the `Rust` representation stores its tag. Without the
`unstable` feature, `puns` assumes the algorithm of `rustc` where `-Zrandomize-layout` cannot change
its result, for `Option`, `Result` and derived enums alike. So
`enum Ticket { Free, Paid(NonZero<u32>) }` is assumed to be laid out as `Option<NonZero<u32>>`,
though Rust documents only the second.

An enum is laid out as follows:

- **An enum without fields** is its discriminant, in the least integer of 1, 2, 4, 8 or 16 bytes
  that holds every discriminant, signed if one is negative, in the byte order of the target. It has
  no byte if it has one variant or none.
- **A variant is absent** if it has no values and each of its fields has size 0 and alignment 1. It
  takes no value of the tag. If only one variant is not absent, the enum is its fields.
- **A direct tag** is an unsigned integer at offset 0 that holds the index of the variant. It is as
  wide as the least alignment of the first field of each variant (among those that are not of size 0
  and alignment 1), and at least wide enough for every index. If no integer of that width has that
  alignment on the target, as for 32, or for 8 on `i686`, it is the least integer that holds every
  index. The fields of each variant start at the first offset after the tag that their alignment
  allows. So `Option<u16>` is a `u16` tag, 0 for `None` and 1 for `Some`, then the value, and
  `Result<u32, u8>` is a `u8` tag, with `Ok` at 4 and `Err` at 1.
- **A niche** is in the largest variant, the last one if several are as large. The niche of a type
  is its scalar with the most free values, and that of an array is its first element's. Of several
  such scalars of a struct, it is the first in memory. It is the last one instead if the first is
  not at the start of the struct, and the last is farther from the start than the first is from the
  end, unless the last field of the type may be unsized, as in `struct S<T: ?Sized>(u8, bool, T)`. A
  layout does not tell whether that field may be unsized, so `puns` accepts either of the two
  scalars, whichever the experiments find.

  Each other variant starts at 0 if it ends before the niche, and otherwise after it, where its
  alignment allows, and all must fit in the size of the largest variant. The enum uses the niche if
  that makes it smaller than with a tag, or as large with more free values left, and the tag
  otherwise.

The *valid range* of a niche is the shortest range of values, wrapping past the greatest one to 0,
that holds every value that Rust allows. The other variants, from the first to the last, take
consecutive values outside it:

- One other variant takes the value next to the range that is nearest to zero as a signed integer,
  or the one before the range on a tie. After the range 0 to 1 of a `bool`, it takes 2 instead. So
  `None` is 2 in `Option<bool>`, 255 in `Option<Option<bool>>`, and `0xFFFF_FFFF` in `Option<char>`.
- Several other variants take the values after the range. If the range does not wrap, they take the
  values before it in two cases: its start is no farther from zero than its end is from the greatest
  value, and they fit there; or its start is farther, and the last of the values after it would be
  past zero.

The assumption applies to an enum that meets all of these conditions:

- Each variant has at most one field, or several fields that all have the same alignment, none of
  which has size 0, and that give the same bytes in every order: all bytes of any value without
  rules, or all of the same layout, fixed at any depth.
- Each scalar of the largest variant whose type restricts its values is a `bool`, a `char`, a
  `NonZero`, an enum without fields, the tag of an enum whose layout Rust specifies or `puns`
  assumes, or a scalar whose bytes are one of these ([`Spec::stored_as`]). So an enum whose largest
  variant holds a [`u8in`] is not assumed.
- That niche is at the same place in every layout that Rust allows. A largest variant of several
  fields, one of which has a niche, is not assumed.
- Where a struct has several scalars with the most free values, none of them is in a field that
  itself has two places for its niche.
- Each variant without values is absent.

`puns` does not trust the assumption. A `const` compares the computed layout with the one that the
derive's experiments found: the size, the alignment, the place and the width of the tag, the value
of each variant, and where the fields of each variant start. If they differ, the enum fails to
compile ([Compile-time errors of the derive][macro@Pun#compile-time-errors]). The layout that `puns`
uses is the one that the experiments found. So a wrong assumption, or a false [`Spec::stored_as`]
that gives an enum another layout, fails to compile and is not unsound.

The assumption was compared with the layouts of Rust 1.100.0 and `nightly-2026-11-17`, without
`-Zrandomize-layout` and with it under 16 seeds, on `aarch64-apple-darwin`, `i686-unknown-linux-gnu`
and `s390x-unknown-linux-gnu`. Across the seeds, only the variants of several fields vary: the order
of their fields, and the width of the tag where their alignments differ, which is why the assumption
requires one alignment. The layouts differ between the targets only where the alignments of their
integers do, which `puns` reads from the target.

### The same type

A part with an unspecified layout that is neither proven field by field nor assumed is proven only
by the same type at the same place. A type has one layout in a program, but two types, however
alike, may be arranged differently ([`offset_of!`, "Layout is subject to change"][offset_of layout],
[`r-type.struct.layout`]). For `struct Wrapper<A, B> { a: A, b: B, c: u16 }`, `-Zrandomize-layout`
on `nightly-2026-11-17` orders `Wrapper<u8, u8>` and `Wrapper<u8, i8>` alike under some seeds and
differently under others.

Stable Rust cannot compare types in `const`: a `TypeId` cannot be compared there, and `type_name`
cannot be called. So `puns` gives a type an *identity*, which is a name together with the identities
of the types it is made of. It has two uses only: to tell whether two such parts are of the same
type, if their layouts are the same too, and whether the pointees of two eager aims are ([Checking
an aim][aims#checking-an-aim]). For an aim, the analysis reads no layout of the pointee, so two
types must never share an identity. An identity holds no layout itself, so that a type that holds
itself through a generic type has one.

A layout that Rust specifies, or that `puns` assumes, is compared by its parts, never by an
identity. So a type whose parts all have the same layout in every build, such as a generic `repr(C)`
struct of a `u8` and a `PhantomData<T>`, needs none.

These types have an identity:

- the primitive types, `NonZero`, `Infallible`, `PhantomPinned` and the types of [`num`];
- arrays, slices, tuples, `Option`, `Result`, `MaybeUninit` and `ManuallyDrop`;
- the types that derive `Pun`, and for a generic one, only where each type parameter is bounded by
  `Pun`, in its bounds, its `where` clause, `#[pun(bound(..))]` or the bound that the derive adds
  for a field of that type. So a `Pair<i32>` proves a `Pair<i32>`, and not a `Pair<u32>`.

A `PhantomData`, a [`Scalar`] implemented by hand, and a type with a parameter that has none, have
no identity. The message of a refusal says where a part has none. Bound each type parameter by
`Pun`, or use the fixes of [Unspecified layouts](#unspecified-layouts). A part that holds a scalar
that may be uninitialized is the same type as nothing, itself included.

A part that is a `ManuallyDrop<T>` is of the same type as a part that is a `T`, since `core` gives
them one layout. But a type made of a `ManuallyDrop<T>` is not made of a `T`: for
`struct Three<A, B, C> { a: A, b: B, c: C }`, `-Zrandomize-layout` arranges
`Three<ManuallyDrop<u8>, u16, u32>` and `Three<u8, u16, u32>` differently.

#### How the derive names a type

The derive writes the identity of a type as a literal that no path of the deriving crate can change,
and names the crate by the inputs of its `StableCrateId`. The [crate docs of
`puns-derive`][puns-derive] state its parts, and where the derive cannot make one, and [What the
derive trusts][soundness#what-the-derive-trusts] what it trusts of `rustc` there.

[`pun_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.pun_mut.html
[how_puns_decides#parts-that-share-a-check]: how_puns_decides.md#parts-that-share-a-check
[how_puns_decides#requirements]: how_puns_decides.md#requirements
[type-layout]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html
[`size_of_val`]: https://doc.rust-lang.org/1.99.0/core/mem/fn.size_of_val.html
[union validity]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.union
[ucg-73]: https://github.com/rust-lang/unsafe-code-guidelines/issues/73
[ucg-494]: https://github.com/rust-lang/unsafe-code-guidelines/issues/494
[c union]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.c.union.size-align
[packed fields]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.alignment.packed-fields
[uninhabited]: https://doc.rust-lang.org/1.99.0/reference/glossary.html#uninhabited
[`-Zrandomize-layout`]: https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/randomize-layout.html
[`mem::discriminant`]: https://doc.rust-lang.org/1.99.0/core/mem/fn.discriminant.html
[`r-items.enum.discriminant.repr-rust`]: https://doc.rust-lang.org/1.99.0/reference/items/enumerations.html#r-items.enum.discriminant.repr-rust
[`r-layout.guarantees`]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.guarantees
[`r-layout.repr.rust.unspecified`]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.unspecified
[`r-type.struct.layout`]: https://doc.rust-lang.org/1.99.0/reference/types/struct.html#r-type.struct.layout
[`transmute`]: https://doc.rust-lang.org/1.99.0/core/mem/fn.transmute.html
[offset_of layout]: https://doc.rust-lang.org/1.99.0/core/mem/macro.offset_of.html#layout-is-subject-to-change
[puns-derive]: https://docs.rs/puns-derive/0.3.0-beta.5/puns_derive/

[`as_bytes`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.as_bytes.html
[`Dfa`]: https://docs.rs/puns/0.3.0-beta.5/puns/layout/struct.Dfa.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.from_head.html
[`head_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.head_mut.html
[`layout::UNSTABLE`]: https://docs.rs/puns/0.3.0-beta.5/puns/layout/constant.UNSTABLE.html
[`num`]: https://docs.rs/puns/0.3.0-beta.5/puns/num/index.html
[`Pun`]: https://docs.rs/puns/0.3.0-beta.5/puns/trait.Pun.html
[`Scalar`]: https://docs.rs/puns/0.3.0-beta.5/puns/trait.Scalar.html
[`Spec`]: https://docs.rs/puns/0.3.0-beta.5/puns/layout/struct.Spec.html
[`Spec::maybe_uninit`]: https://docs.rs/puns/0.3.0-beta.5/puns/layout/struct.Spec.html#method.maybe_uninit
[`Spec::stored_as`]: https://docs.rs/puns/0.3.0-beta.5/puns/layout/struct.Spec.html#method.stored_as
[`tail_mut`]: https://docs.rs/puns/0.3.0-beta.5/puns/fn.tail_mut.html
[`u8in`]: https://docs.rs/puns/0.3.0-beta.5/puns/num/struct.u8in.html
[aims#checking-an-aim]: aims.md#checking-an-aim
[api#initialized-bytes]: api.md#initialized-bytes
[macro@Pun#compile-time-errors]: https://docs.rs/puns/0.3.0-beta.5/puns/derive.Pun.html#compile-time-errors
[how_puns_decides#the-analysis]: how_puns_decides.md#the-analysis
[rules]: rules.md
[rules#reading-the-bytes-of-the-value]: rules.md#reading-the-bytes-of-the-value
[soundness#how-rustc-places-fields]: soundness.md#how-rustc-places-fields
[soundness#the-tag-of-an-enum-of-the-rust-representation]: soundness.md#the-tag-of-an-enum-of-the-rust-representation
[soundness#the-tag-of-a-reprc-enum]: soundness.md#the-tag-of-a-reprc-enum
[soundness#what-deriving-pun-means]: soundness.md#what-deriving-pun-means
[soundness#what-rust-documents]: soundness.md#what-rust-documents
[soundness#what-the-derive-trusts]: soundness.md#what-the-derive-trusts
