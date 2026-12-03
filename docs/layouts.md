# Layouts

The [layout that the Rust Reference defines][type-layout] is a size, an alignment and the offset of
each field. The layout that `puns` reads holds more: the values that each scalar may hold, and the
[rules] of each struct. A type's implementation of [`Pun`] gives it as a `const` value,
`Pun::LAYOUT`, and the [analysis][how_puns_decides#the-analysis] compares two of them. This chapter
says what each kind of type is in a layout, then which parts of a layout Rust leaves to the
compiler.

## Padding and extent

A byte that may be uninitialized, such as a byte of a struct that no field covers, is *padding*. A
pun is refused if a byte that the target requires initialized may be padding in the source.

The *extent* of a value is its size up to the end of its trailing slice, without the padding that
may follow that slice, which [`size_of_val`] counts. A `size` rule gives the extent of a value, and
[`from_head`] reads it to know how many bytes the value takes.

## Scalars

A *scalar* is bytes in a byte order, whose value is those bytes read as an unsigned integer in that
order, with a set of valid values: `bool` is 0 and 1, `char` two ranges, `NonZero` everything but 0.
A scalar that restricts its values is 1 to 16 bytes; one that accepts any bytes may have any size. A
[`Spec`] describes a scalar, and its page says which values a target accepts and which a source is
known to hold.

A scalar may also accept some values while nothing is known of it as a source, not even that it is
initialized ([`Spec::maybe_uninit`]). Such a scalar is padding wherever a source is read.

## Patterns

A *pattern* is a byte tail that an automaton accepts, such as `str`, whose automaton is UTF-8
([`Dfa`]). The analysis proves a pattern by running its automaton over what the source holds there,
and checks the whole string at run time where it cannot.

## Enums and their tags

An enum with fields tells the variant of a value by one scalar at a fixed place, its *tag*. Making a
value from another type checks the tag, then what the fields of its variant require. A *direct tag*
is all the bytes before the first field of any variant, with one value for each variant. A *niche*
is a scalar inside the fields of one variant whose invalid values tell the other variants.

The tag of an enum is never padding. That of an enum of a primitive representation is that integer,
which holds its discriminant. Of the tag of a `repr(C)` enum, Rust gives only the size and the
alignment, and `puns` relies on `rustc` storing it as an integer ([The tag of a `repr(C)`
enum][soundness#the-tag-of-a-reprc-enum]). The derive finds the tag of an enum of the `Rust`
representation by experiments, which fail the build on a byte of padding ([The padding of a new
value][soundness#the-padding-of-a-new-value]).

### Niches

`Option<bool>` is one byte: `Some` holds the `bool`, 0 or 1, and `None` is 2.

```rust
assert_eq!(size_of::<Option<bool>>(), 1);
assert_eq!(puns::try_pun::<u8, Option<bool>>(2), Ok(None));
assert_eq!(puns::try_pun::<u8, Option<bool>>(1), Ok(Some(true)));
```

The `bool` there is a *niche*: a scalar of the largest variant, whose values Rust restricts, and
that no field of another variant covers. Its *valid range* is the shortest range of values, wrapping
past the greatest one to 0, that holds every value that Rust allows. The other variants take values
outside it: `None` is 2 in `Option<bool>`, 255 in `Option<Option<bool>>`, and `0xFFFF_FFFF` in
`Option<char>`. Each other variant starts at 0 if it ends before the niche, and otherwise after it,
where its alignment allows.

The niches of a type are those that the language and the standard library give: `bool`, `char`,
`NonZero`, references and other pointers that are never null, the tags of enums, and a few types of
`std`. A struct has the niches of its fields. On stable Rust, a crate cannot declare that the values
of a type are restricted, so a scalar declared by hand ([`Scalar`]) gives no niche of its own. Its
`Spec` may declare the type that its bytes are ([`Spec::stored_as`]), such as the `NonZero` that a
`repr(transparent)` struct holds, and the niche is then that type's.

## Unions

The language has not decided which bytes a union may hold. The Rust Reference states only this
([`r-undefined.validity.union`][union validity]):

> Obviously, all values that can be created entirely in safe code are valid. If the union has a
> zero-sized field, then every possible value is valid.

Some proposals ([Validity of unions][ucg-73], [Adopt Minimum Union Validity Rules][ucg-494]) let a
union hold any bytes, others require its bytes to be one of its fields, and safe code may write one
field over another. `puns` accepts only what is sound under every one of these proposals:

- As a target, bytes are a union if the bytes of one of its fields are a valid value of that field.
  The bytes past that field are not checked, since the narrowest proposal asks only that. A union is
  proven by any one field that the source proves, and is otherwise checked field by field at run
  time.
- As a source, nothing is known of a union, not even that its bytes are initialized, and only the
  same union proves a union. A union may hold a value even if none of its fields has one, though
  safe code cannot make such a value, so it is not uninhabited as a source.

A target union that no field proves is checked field by field only if no field requires initialized
a byte that may be padding in the source, and is otherwise refused. The check tries the fields in
order and stops at the first one that the source proves whatever safe code writes. The pun is
refused if the check would read a byte that may be padding in the source, or a byte of the same
union.

A `repr(C)` union may be `packed` or `packed(N)`, which lowers its alignment and may lower its size;
every field stays at offset 0 ([`r-layout.repr.c.union.size-align`][c union],
[`r-layout.repr.alignment.packed-fields`][packed fields]). A field may then be unaligned for its
type, so `puns` checks it by reading its bytes, and makes no reference to it.

## `MaybeUninit` and `PhantomData`

`MaybeUninit<T>` is padding with the size and the alignment of `T`. It is `Pun` only if `T` is, so
that it never holds an `UnsafeCell`. As a target, it accepts any bytes. As a source, it proves only
a target that accepts any bytes, so a `&mut T` is made from a `MaybeUninit<T>` only if `T` requires
no byte initialized. What is written through a `&mut MaybeUninit<T>` may be uninitialized, so such a
reference is made only from a source that accepts any bytes there, uninitialized ones included.

`PhantomData<T>` is a scalar with no bytes, for any `T`. So types that differ only in phantom
parameters or lifetimes have the same layout ([What deriving `Pun`
means][soundness#what-deriving-pun-means] says what this costs).

## Uninhabited types

A type, a variant or a field is *[uninhabited]* if it has no values, as `Infallible` and an enum
without variants are. A variant or a struct that holds an uninhabited type is uninhabited too. No
value of an inhabited type is a value of an uninhabited one, so such a pun is refused.

No bytes are an uninhabited variant of a target enum, or an uninhabited field of a target union, so
bytes with the tag of such a variant fail the check whatever its other fields hold. As a source, an
uninhabited variant needs no proof where the target is an enum, since the two enums are compared
variant by variant. Against any other target, the tag is read as a scalar that may also hold the tag
of that variant.

A slice of an uninhabited type has one value, the empty one. A pun that may give it an element is
refused, unless the source ends with a slice of the same elements at the same place.

## Unspecified layouts

A part of a type has an *unspecified layout* where Rust leaves its layout to the compiler, which may
choose differently in its next version ([`r-layout.guarantees`],
[`r-layout.repr.rust.unspecified`]):

- The order of the fields of a struct or a tuple of the `Rust` representation, and so its size.
  Where `u16` has alignment 2, `struct Triple(u8, u16, u8)` may be 4 or 6 bytes: `rustc` makes it 4,
  and [`-Zrandomize-layout`] on `nightly-2026-11-17` makes it 6 under some seeds. The order that
  this flag chooses depends on the seed and on the type's path. The flag does not move the fields of
  a tuple, though Rust allows it.
- The tag of an enum of the `Rust` representation: where and how its discriminant is stored, and its
  values ([`r-items.enum.discriminant.repr-rust`], [`mem::discriminant`]).
- The niches of `Option` and `Result`, except where `core` documents them.

`puns` always reads the layout that `rustc` chose for the build. Without the `unstable` feature, a
pun may depend only on layouts that Rust documents ([What Rust
documents][soundness#what-rust-documents]) and on the layouts of `Rust` enums that `puns` assumes
and checks when compiling ([What `puns` assumes](#what-puns-assumes)). Any other unspecified layout
is proven only by the same type, or field by field.

### Layout independence

Without the `unstable` feature, `puns` has *layout independence*: whether a pun is proven, checked
or refused, what it checks, and which values a check accepts are the same in every layout that Rust
allows. A pun that would depend on an unspecified layout is refused, except for the enums that
`puns` assumes, which fail to compile under a compiler that lays one out otherwise.

Layout independence holds of a pun, a function and a pair, not of a type. It does not cover the
message of a refusal, which may name what `rustc` chose, nor which field each byte holds, which is
the compiler's choice with or without `puns`. A pun returns a valid value whose fields depend on the
layout, as [`transmute`] does:

```rust
let pair: (u8, u8) = puns::pun([1u8, 2]);
assert!(pair == (1, 2) || pair == (2, 1));
```

It assumes that the compiler places the fields of a struct as `rustc` does ([How `rustc` places
fields][soundness#how-rustc-places-fields]), and that two types that derive `Pun` have two
identities ([How the derive names a type](#how-the-derive-names-a-type)).

| Function and pair, without the feature | Kind | Why |
|---|---|---|
| `pun` of `[u8; 2]` as `(u8, u8)`, and back | proven | any bytes, in either order |
| [`as_bytes`] of a `(bool, u8)` | proven | both bytes are initialized, in either order |
| `pun` of `[u8; 4]` as `(u8, u16)` | proven | it requires only initialized bytes, wherever its padding is |
| `pun` of a `repr(C)` struct that holds a `(bool, u8)` as itself | proven | the same type at the same place |
| `pun` of a generic enum of the `Rust` representation, such as `enum E<T> { A(T), B(u16) }`, as itself | proven | the layout that `puns` assumes, or else the same type with the same parameters |
| `pun` of a generic enum whose parameter is only in a `PhantomData`, such as `enum P<T> { A(u8, PhantomData<T>), B(u16) }`, as itself | refused | the layout is not assumed, and the derive cannot name the identity of `T` |
| `pun` of `[bool; 2]` as `(bool, u8)` | proven | either byte may be the `bool`, and both are one |
| `try_pun` of `[u8; 2]` as `(bool, u8)` | refused | the byte that must be 0 or 1 is either byte |
| `head` of `(u16, u8)` as `[u8; 2]` | refused | the second byte is padding where the `u8` comes first, which Rust allows and `rustc` does not choose |
| `try_pun` of bytes as `struct P { a: u8, b: u8 }` with the rule `a < b` | refused | the rule reads `a`, which is either byte |
| any pun of a `Triple` as another type, or of another type as a `Triple` | refused | it may be 4 or 6 bytes |
| `try_pun` of bytes as `Option<bool>` | checked | the layout is [assumed](#what-puns-assumes), and checked when compiling |
| `try_pun` of bytes as `Option<(bool, u16)>` | refused | where the niche is depends on the order of the fields |

The fields of a struct of the `Rust` representation may be in any order, so `puns` cannot tell which
byte is the `bool`, and refuses this pun:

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
cannot pun: the pun depends on a part of the source or of the target with an unspecified layout (a struct or a tuple of the `Rust` representation, or an enum of it, `Option` and `Result` included, whose layout `puns` does not assume): another compiler, or `-Zrandomize-layout`, could arrange it otherwise. Only the same type at the same place proves it.
Add `#[repr(C)]` (or `#[repr(u8)]` to an enum), or enable the `unstable` feature of `puns`.
This is at byte 0 of the target.
```

It compiles with the feature, or with `#[repr(C)]`, which puts the fields in declaration order:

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

A `&mut` gives two other messages, with the same fixes. A tuple takes no `repr`, so put a `repr(C)`
struct in its place, or take a `&` if nothing is written:

- "what may be written through the `&mut` must leave a valid source, which has a part with an
  unspecified layout (a struct, a tuple or an enum of the `Rust` representation): the analysis does
  not tell what a write leaves there", for `pun_mut` and the other functions of a whole value.
- "the `&mut` covers a part of the source with an unspecified layout (a struct, a tuple or an enum
  of the `Rust` representation), which only a `&mut` to the same type may write", for `head_mut` and
  `tail_mut`. Take the part as its own type instead, as `head_mut::<Record, (u8, u16)>`.

### The `unstable` feature

With the `unstable` feature, `puns` relies on the layout that `rustc` chose, including the tag that
the derive finds for an enum, and [`layout::UNSTABLE`] is `true`. With the same compiler and target,
a pun that compiles without the feature compiles with it and does the same, and more puns compile.

The feature does not make a pun unsound, since a pun is sound for the build that compiles it, whose
layout `puns` reads. It gives up layout independence: with the next `rustc`, or under
`-Zrandomize-layout`, a pun may stop compiling, or check other bytes. Prefer a `repr` where you can
choose one, and the feature for types that you cannot give one, such as an `Option` of a tuple whose
niche depends on the order of its fields, or the types of another crate.

### What a check may read

A pun is refused if its check would read a byte of the source that holds a different field in some
layout that Rust allows, since the check would then read another field of the same value. `puns`
does not compare the answers of the orders, so a pun is refused even where they agree: `try_pun` of
`(u8, u8)` as `[bool; 2]` is refused, though each byte must be 0 or 1 in either order. Each byte of
an array holds the same element in every layout, so the same check is allowed from an array:

```rust
assert!(puns::try_pun::<[u8; 2], (bool, bool)>([1, 0]).is_ok());
assert!(puns::try_pun::<[u8; 2], (bool, bool)>([1, 2]).is_err());
```

Only the bytes that a check reads count:

- The check of an enum reads its tag, then the fields of the variant that the tag selects. Where the
  source has an enum whose tag is at the same place, with the same size and byte order, a byte under
  a variant counts only for the values of the source whose tag is that variant's.
- The elements of an array [share their check][how_puns_decides#proven-checked-and-refused]. Where
  the source has elements of the same size at the same places, each element's check reads the same
  bytes of its element as the first one's. Otherwise, every byte under the array counts.
- A checked [rule][rules] may read any byte of its struct, so every byte of that struct counts.

### How a part with an unspecified layout is proven

Without the feature, `puns` uses only what every order of the fields of a struct or a tuple of the
`Rust` representation has in common. Where every order makes the same bytes, as for `(u8, [u8; 3])`
or `(bool, bool)`, it uses every byte. Otherwise, as a source, the struct holds initialized bytes if
it does in every order, and nothing more. As a target, a struct whose size is the same in every
order, with no rule, is proven field by field, each field at every place where it may be. A struct
with a rule, which names fields, is proven only by itself. An enum of the `Rust` representation
whose layout `puns` does not assume proves only the same type, and only the same type proves it.

No check replaces a proof in such a part, since the check would read where the compiler may not have
put the field, so what is not proven there is refused. One check still reads such a part, because
its answer is the same in every layout: that of a target union of which the source proves a field
after the first. That field accepts whatever the earlier fields do not, so the union accepts every
value of the source. The pun then compiles only if every byte under the part is initialized in the
source.

### What `puns` assumes

Rust documents neither where the tag of an enum of the `Rust` representation is, nor its values, nor
how an enum without fields is stored. Without the `unstable` feature, `puns` assumes the algorithm
of `rustc` where `-Zrandomize-layout` cannot change its result. `Option`, `Result` and the enums
that derive `Pun` follow it alike. So the niche of `enum Ticket { Free, Paid(NonZero<u32>) }` is
assumed as that of `Option<NonZero<u32>>`, though Rust documents only the second.

- An enum without fields is its discriminant, in the least integer of 1, 2, 4, 8 or 16 bytes that
  holds every discriminant, signed if one is negative, in the byte order of the target. It has no
  byte if it has one variant or none.
- A variant is *absent* if its fields have no values and each has size 0 and alignment 1. It takes
  no byte and no value of the tag. If only one variant is not absent, the enum is the fields of that
  variant.
- A direct tag is at offset 0, an unsigned integer as wide as the least alignment of the first field
  of each variant (among those that are not of size 0 and alignment 1), and at least wide enough for
  every variant's index, which is its value. The fields of each variant start at the first offset
  after the tag that their alignment allows. So `Option<u16>` is a `u16` tag, 0 for `None` and 1 for
  `Some`, then the value, and `Result<u32, u8>` a `u8` tag with `Ok` at 4 and `Err` at 1.
- A niche is in the largest variant, the last one if several are as large ([Niches](#niches)). The
  enum uses the niche if it makes the enum smaller than the tag, or as large with more free values
  left, and the tag otherwise.

The assumption applies to an enum that meets all of these conditions:

- Each variant has at most one field, or several fields that all have the same alignment, none of
  which has size 0, and that give the same bytes in every order: all bytes of any value without
  rules, or all of the same layout, fixed at any depth.
- If the largest variant holds a scalar whose values Rust restricts, its niche is in a `bool`, a
  `char`, a `NonZero`, an enum without fields, or the tag of an enum whose layout Rust specifies or
  `puns` assumes.
- That niche is at the same place in every layout that Rust allows, and no other such scalar of the
  variant has as many free values.
- Each variant without values is absent.

Every other enum of the `Rust` representation has an unspecified layout.

Where the assumption applies, `puns` computes the layout of the enum from the layouts of its fields
and the alignments of the target's integers, and a `const` compares it with the layout that the
derive's experiments found. If they differ, `Pun::LAYOUT` of the enum fails to compile with "an enum
of the `Rust` representation is not laid out as `puns` assumes", and the note of `rustc` names the
enum; enable the feature then. `puns` always uses the layout that the experiments found, so a wrong
assumption, or a false [`Spec::stored_as`], fails to compile, and is not unsound. The rule was
measured on Rust 1.100.0 and `nightly-2026-11-17`, under `-Zrandomize-layout`, and on three targets
of different alignments and byte orders.

### The same type

Without the feature, a part with an unspecified layout that is proven neither field by field nor by
the layout that `puns` assumes is proven only by the same type at the same place. A type has one
layout in a program, but two types, however alike, may be arranged differently ([`offset_of!`,
"Layout is subject to change"][offset_of layout], [`r-type.struct.layout`]).

Stable Rust cannot compare types in `const`, so `puns` gives a type an *identity*, a name together
with the identities of the types it is made of. An identity has two uses, and no other:

- It tells whether two parts with an unspecified layout, proven neither field by field nor by the
  layout that `puns` assumes, are of the same type. Two such parts are of one type only if their
  layouts are the same as well.
- It tells whether the pointees of two eager aims are of the same type, so that the same aim proves
  itself ([Checking an aim][aims#checking-an-aim]). The analysis reads no layout of a pointee there,
  so two types must never have one identity.

A layout that Rust specifies, or that `puns` assumes, is compared by its parts, never by an
identity. These types have an identity: the primitive types, `NonZero`, `Infallible`,
`PhantomPinned`, the types of [`num`], arrays, slices, tuples, `Option`, `Result`, `MaybeUninit`,
`ManuallyDrop`, and the types that derive `Pun`. A generic type that derives `Pun` has one only
where each of its type parameters is bounded by `Pun`, in the type's bounds, its `where` clause,
`#[pun(bound(..))]` or a field of that type, so a `Pair<i32>` proves a `Pair<i32>`, and not a
`Pair<u32>`. A `PhantomData`, a [`Scalar`] implemented by hand, and a type with a parameter that has
none, have no identity, and a part that holds a scalar that may be uninitialized is the same type as
nothing, itself included. A part that is a `ManuallyDrop<T>` is of the same type as a part that is a
`T`, since `core` gives them one layout, but a type made of a `ManuallyDrop<T>` is not made of a
`T`.

Where a part has no identity, the message of [Layout independence](#layout-independence) goes on
with "The source or the target has such a part that has no identity, so that not even the same type
proves it", and says which types have none. Bound each type parameter by `Pun`, or use the fixes
above.

#### How the derive names a type

The identity of a type that derives `Pun` is a literal that the derive writes, which no path of the
deriving crate can change. It names the crate being compiled by the inputs of its `StableCrateId`,
which the derive reads from the arguments of `rustc`, the name of the type, the number of its derive
in that compilation, and the copy of the derive; an instance of a generic type adds the identities
of its type parameters and the values of its const parameters. `rustc` refuses two crates of one
`StableCrateId` in a program, so two types that derive `Pun` have two identities. Where the derive
cannot read the arguments of `rustc`, as where rust-analyzer expands it or on a system whose process
arguments it does not know, the type has no identity, which only makes some puns refused. The crate
docs of `puns-derive` say how it reads them, and on which systems.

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

[`as_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.as_bytes.html
[`Dfa`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Dfa.html
[`from_head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[`layout::UNSTABLE`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/constant.UNSTABLE.html
[`num`]: https://docs.rs/puns/0.3.0-beta.2/puns/num/index.html
[`Pun`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[`Scalar`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Scalar.html
[`Spec`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Spec.html
[`Spec::maybe_uninit`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Spec.html#method.maybe_uninit
[`Spec::stored_as`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Spec.html#method.stored_as
[aims#checking-an-aim]: aims.md#checking-an-aim
[how_puns_decides#proven-checked-and-refused]: how_puns_decides.md#proven-checked-and-refused
[how_puns_decides#the-analysis]: how_puns_decides.md#the-analysis
[rules]: rules.md
[soundness#how-rustc-places-fields]: soundness.md#how-rustc-places-fields
[soundness#the-padding-of-a-new-value]: soundness.md#the-padding-of-a-new-value
[soundness#the-tag-of-a-reprc-enum]: soundness.md#the-tag-of-a-reprc-enum
[soundness#what-deriving-pun-means]: soundness.md#what-deriving-pun-means
[soundness#what-rust-documents]: soundness.md#what-rust-documents

