# How `puns` decides

[`transmute`][core::mem::transmute] checks only that two types have the same size, and leaves to the
caller whether every value of the first is a valid value of the second. `puns` answers that question
while your program compiles, and leaves to run time only what it cannot answer there.

## Pun, source and target

A *pun* reinterprets the bytes of a value of one type, the *source* `S`, as a value of another type,
the *target* `D`, through a function of `puns`. The two types are the pun's *pair*.

`puns` knows a type only by its [layout][layouts], with the values that each scalar may hold and the
[rules] of each struct, never by what a constructor checks ([What deriving `Pun`
means][soundness#what-deriving-pun-means]).

## What is a valid value?

A *valid* value of a type is [valid] in the sense of the Rust Reference, and meets the invariants
that its type *guarantees*, whatever code does. A `str` is UTF-8, a [`u8in<MIN, MAX>`][num::u8in]
holds a value from `MIN` to `MAX`, and a [`u16bec<V>`][num::u16bec] holds `V`. The types of [`num`]
keep their fields private, and their constructors check these invariants.

## Requirements

What a struct asks of its values with `#[pun(valid(..))]` and with its rules is a *requirement*. The
type does not enforce it, since code can write any field, so a field `#[pun(valid(0..=1))] u8` is
not a `bool`. `puns` checks a requirement only when it reads bytes, so after a write a
[getter][macro@Pun#get] may panic and a [region][aims#regions] may no longer fit in its field. An
eager [aim][aims] is not a requirement but a guarantee ([Eager aims][soundness#eager-aims]).

A pun makes a `D` only from bytes that are a valid `D`, at an address [properly aligned] for `D` if
it gives a reference, and the requirements of `D` hold if those of the source held. But a
requirement never proves what another type guarantees. Bytes that a struct requires to be ASCII are
not a `str`, since code may have written 0xff to one of them after the check:

```rust,compile_fail,E0080
use puns::Pun;

#[derive(Pun)]
#[repr(transparent)]
struct Required(#[pun(valid(..=0x7f))] pub u8);

let required: &[Required] = puns::from_bytes(b"hi").unwrap();
let text: &str = puns::pun_ref(required); // Refused.
```

```text
cannot pun: some values of the source are not valid for the target, or do not prove one of its rules.
Use a `try_*` function to check them at run time.
This is at byte 0 of the target.
```

To fix this pun, check it at run time, or read the bytes as a type that guarantees ASCII:

```rust
use puns::{Pun, num::u8in};

#[derive(Pun)]
#[repr(transparent)]
struct Required(#[pun(valid(..=0x7f))] pub u8);

let required: &[Required] = puns::from_bytes(b"hi").unwrap();
assert_eq!(puns::try_pun_ref::<[Required], str>(required), Ok("hi"));

// Reinterpreting bytes as `u8in<0, 0x7f>` is checked, and that as a `str` is proven.
let guaranteed: &[u8in<0, 0x7f>] = puns::from_bytes(b"hi").unwrap();
let text: &str = puns::pun_ref(guaranteed);
assert_eq!(text, "hi");
```

## Proven, checked and refused

At compile time, `puns` puts each pun in one of three kinds:

- *Proven*: every value of the source is a valid target, and proves the target's requirements.
  Nothing is checked at run time.
- *Checked*: some values of the source are not valid targets, or may not meet the target's
  requirements. The `try_` and `from_` functions check them at run time, and return an [`Error`] if
  the bytes fail. A check never allocates and never panics.
- *Refused*: the pun does not compile. The pair can never be valid, or some [part](#the-analysis)
  of it can be neither proven nor checked, such as a byte that may be
  [padding][layouts#padding-and-extent] in the source, or the pair needs a check and the function
  checks nothing.

A proven pun compiles to no check:

```rust
// Proven, since every `u16` is two initialized bytes. The length of the result is computed.
let bytes: &[u8] = puns::pun_ref(&[1u16, 2, 3][..]);
assert_eq!(bytes.len(), 6);
```

A proven part is still read where it *shares a check* with a part that is not proven:

- The elements of an array share one check, so if one element needs a check, all are checked.
- An enum whose variants are not all proven, or where some values of the source are not a tag, is
  checked by its tag, then every field of its variant. The check of a union tries its fields in
  order, up to one that the source proves whatever safe code writes ([Unions][layouts#unions]).
- The parts past the first 1,024 that a check may test share one check ([Bounds of the
  analysis](#bounds-of-the-analysis)).
- Every part of the target is checked where the source ends with a [pattern][layouts#patterns],
  unless the target ends there with a pattern, or with bytes of any value outside an enum.

So a pun is refused if such a shared check would read a byte that may be padding in the source,
though the part that holds the byte is proven ([Not done yet][not_yet]).

## Why the pair decides

The kind of a pun depends on its function and on both of its types. With the `Switch` of the [crate
page][crate], `&[Switch]` as `&[bool]` is proven by [`pun_ref`] and [`try_pun_ref`] alike, since a
pair that is proven is proven with either function. `&[u8]` as `&[bool]` is refused by `pun_ref`
and checked by `try_pun_ref`, since a byte may be 2. The two layouts tell what holds of every value
of the source, and what depends on one value, such as a length that a rule reads, is left to a
check.

A `#[pun(valid(..))]` of the target is proven by any source whose values it accepts, as a `bool`
proves `#[pun(valid(0..=1))]`. A rule is proven only by the same rule of the source at the same
place. The two structs must have the same sized part and trailing slice, and without the `unstable`
feature, be of the same type or have layouts that Rust specifies. The other rules of the two structs
and the names of their fields do not matter, except for an aim at the [cursor][aims]: the aims at
the cursor before it must be the same in both, since they decide where it is.

```rust
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(assert(low <= high))]
struct Range {
  low: u8,
  high: u8,
}

/// The same rule as `Range`, on fields of other names.
#[derive(Pun)]
#[repr(C)]
#[pun(assert(a <= b))]
struct Pair {
  a: u8,
  b: u8,
}

// From bytes, the rule is checked.
assert!(puns::from_bytes::<Range>(&[5, 1]).is_err());
let range: &Range = puns::from_bytes(&[1, 5]).unwrap();

// From a `Range`, the rule of `Pair` is proven.
let pair: &Pair = puns::pun_ref(range);
assert_eq!((pair.a, pair.b), (1, 5));
```

## The analysis

The analysis is `const fn` code that compares the two layouts of a pair *part* by part: scalars,
elements, fields, variants and trailing slices. It runs once for each pair that a function is used
with, and a refused pun is a panic of it ([Compile-time errors][api#compile-time-errors]).

### Bounds of the analysis

Const evaluation is bounded ([Limits of Rust][rust_version_and_targets#limits-of-rust]), so the
analysis stops at bounds, past which what is not proven is checked, or refused where it cannot be,
and nothing is proven wrongly.

- **Nesting.** At most 31 levels of arrays, slices and structs around a scalar: `try_pun` of
  `[u8; 1]` as 31 nested arrays around a `bool` compiles, and as 32 is refused ("type is nested too
  deeply").
- **Fields of a `Rust` struct.** Without the `unstable` feature, another type proves such a struct
  only if its fields have at most 1,024 possible offsets in all. `puns` tries every order of up to 6
  fields that are not of size 0 and alignment 1. With more, unless no order needs padding, its size
  is taken to depend on the order, so it proves and is proven only by itself.
- **A scalar over several fields**, such as a `u16` over two `u8`s, is proven only if its values are
  found within 16,384 combinations of the ranges of those fields.
- **A string over the source.** A `str`, or another type that an automaton accepts, is proven over
  at most 4,096 stretches of the source, each of padding, of any bytes, or of a restricted scalar.
  Over any bytes, the automaton is followed for at most 257 bytes, and the string is checked if its
  possible states still change after them.
- **The values of a tag.** The analysis knows the values that the source holds at the tag of a
  target enum as at most 8 ranges, past which what only they prove, such as a niche of the target
  over padding of the source variant, is not proven.
- **Elements under a `&mut`.** A `&mut` to a part of an array whose elements have rules looks at no
  more than 64 elements, and is refused past them.
- **What a check can single out.** The analysis tells apart the first 1,024 parts of a target that a
  check may test: its restricted scalars, strings, enums, unions and rules. Those after them share
  one check.

The bounds of rules are in [Limits of the evaluator][rules#limits-of-the-evaluator] and
[Walks][rules#walks].

[valid]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity

[`Error`]: https://docs.rs/puns/0.3.0-beta.4/puns/enum.Error.html
[`num`]: https://docs.rs/puns/0.3.0-beta.4/puns/num/index.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.pun_ref.html
[`try_pun_ref`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.try_pun_ref.html
[core::mem::transmute]: https://doc.rust-lang.org/1.99.0/core/mem/fn.transmute.html
[crate]: ../README.md
[num::u16bec]: https://docs.rs/puns/0.3.0-beta.4/puns/num/struct.u16bec.html
[num::u8in]: https://docs.rs/puns/0.3.0-beta.4/puns/num/struct.u8in.html
[properly aligned]: https://doc.rust-lang.org/1.99.0/core/ptr/index.html#alignment
[aims]: aims.md
[aims#regions]: aims.md#regions
[api#compile-time-errors]: api.md#compile-time-errors
[layouts]: layouts.md
[layouts#padding-and-extent]: layouts.md#padding-and-extent
[layouts#patterns]: layouts.md#patterns
[layouts#unions]: layouts.md#unions
[not_yet]: not_yet.md
[rules]: rules.md
[rules#limits-of-the-evaluator]: rules.md#limits-of-the-evaluator
[rules#walks]: rules.md#walks
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[soundness#eager-aims]: soundness.md#eager-aims
[soundness#what-deriving-pun-means]: soundness.md#what-deriving-pun-means
[macro@Pun#get]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#get
