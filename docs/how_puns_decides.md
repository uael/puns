# How `puns` decides

[`transmute`][core::mem::transmute] reinterprets the bytes of a value as another type. The compiler
checks only that the two types have the same size, and leaves to the caller whether every value of
the first is a valid value of the second. `puns` answers that question while your program compiles,
and leaves to run time only what it cannot answer there.

## Pun, source and target

A *pun* reinterprets the bytes of a value of one type, the *source* `S`, as a value of another type,
the *target* `D`, through a function of `puns`. The two types are the pun's *pair*.

`puns` knows a type only by its [layout][layouts]: its size, its alignment, where its fields are,
the values that each scalar may hold, and the [rules] of each struct. It never knows what a
constructor checks ([What deriving `Pun` means][soundness#what-deriving-pun-means]).

## What is a valid value?

A *valid* value of a type is [valid] in the sense of the Rust Reference, and meets the invariants
that its type *guarantees*, whatever code does. A `str` is UTF-8, a [`u8in<MIN, MAX>`][num::u8in]
holds a value from `MIN` to `MAX`, and a [`u16bec<V>`][num::u16bec] holds `V`. The types of [`num`]
keep their fields private, and their constructors check these invariants.

## Requirements

What a struct asks of its values with `#[pun(valid(..))]` and with its rules is a *requirement*. The
type does not enforce it: code can write any field, directly or through a pun, private fields
included. `puns` checks a requirement only when it reads bytes, so after a write a getter of
`#[pun(get(..))]` may panic and a [region][aims#regions] may no longer fit in its field.

A pun makes a `D` only from bytes that are a valid `D`, and a reference to a `D` only at an address
[properly aligned] for `D`. The requirements of `D` hold of the result if those of the source held,
since the pun checks them or proves them from the source.

A requirement never proves what another type guarantees. Bytes that a struct requires to be ASCII
are not a `str`, because code may have written 0xff to one of them since they were checked:

```rust,compile_fail,E0080
use puns::Pun;

#[derive(Pun)]
#[repr(transparent)]
struct Required(#[pun(valid(..=0x7f))] pub u8);

let required: &[Required] = puns::from_bytes(b"hi").unwrap();
let text: &str = puns::pun_ref(required); // Refused.
```

To fix this pun, check it at run time, or read the bytes as a type that guarantees ASCII:

```rust
use puns::{Pun, num::u8in};

#[derive(Pun)]
#[repr(transparent)]
struct Required(#[pun(valid(..=0x7f))] pub u8);

let required: &[Required] = puns::from_bytes(b"hi").unwrap();
assert_eq!(puns::try_pun_ref::<[Required], str>(required), Ok("hi"));

// Reading bytes as `u8in<0, 0x7f>` is checked. Reinterpreting that as a `str` is proven.
let guaranteed: &[u8in<0, 0x7f>] = puns::from_bytes(b"hi").unwrap();
let text: &str = puns::pun_ref(guaranteed);
assert_eq!(text, "hi");
```

## Proven, checked and refused

At compile time, `puns` puts each pun in one of three kinds:

- *Proven*: every value of the source is a valid target, and the source proves the requirements of
  the target. Nothing is checked at run time.
- *Checked*: some values of the source are not valid targets, or may not meet the requirements of
  the target. The `try_` and `from_` functions check at run time what could not be proven, and
  return an [`Error`] if the bytes fail. A check never allocates and never panics.
- *Refused*: the pun does not compile. The pair can never be valid, or some part of it can be
  neither proven nor checked, such as a byte that may be padding in the source, or the pair needs a
  check and the function checks nothing.

A proven pun compiles to no check, though it may still compute an address or a length:

```rust
// Proven, since every `u16` is two initialized bytes. The length of the result is computed.
let bytes: &[u8] = puns::pun_ref(&[1u16, 2, 3][..]);
assert_eq!(bytes.len(), 6);
```

A proven part is still read where it *shares a check* with a part that is not proven. The elements
of an array share one check, so if one element needs a check, all are checked. An enum or a union is
checked whole, with every part of its variant. The parts after the first 1,024 that a check may test
share one check too ([Bounds of the analysis](#bounds-of-the-analysis)). So a pun is refused if such
a shared check would read a byte that may be padding in the source, though the part that holds the
byte is proven ([Not done yet][not_yet]).

## Why the pair decides

The kind of a pun depends on its function and on both of its types, never on one type alone. With
the `Switch` of the [crate page][crate], `&[Switch]` as `&[bool]` is proven by [`pun_ref`] and
[`try_pun_ref`] alike. `&[u8]` as `&[bool]` is refused by `pun_ref`, which checks nothing, and
checked by `try_pun_ref`, since a byte may hold the value 2. What holds of every value of the source
is decided at compile time; what depends on one value, such as its bytes or a length that a rule
reads from them, is left to a check.

A `#[pun(valid(..))]` of the target is proven by any source whose values it accepts, as a `bool`
proves `#[pun(valid(0..=1))]`. A rule of a struct is proven only by the same rule of the source, at
the same place, in a struct with the same sized part and the same trailing slice. Without the
`unstable` feature, the two structs must also be the same type, or both have a layout that Rust
specifies. Neither their other rules nor the names of their fields matter, except before an aim at
the [cursor][aims]: the aims at the cursor before it decide where it is, so the source must have the
same ones.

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

The analysis is ordinary `const fn` code that compares the two layouts of a pair *part* by part. A
part is a scalar, an element of an array, a field, a variant or a trailing slice. The compiler runs
the analysis once for each pair that a function of `puns` is used with, and a refused pun is a panic
of that code ([Compile-time errors][api#compile-time-errors]).

### Bounds of the analysis

Const evaluation is bounded ([Limits of Rust][rust_version_and_targets#limits-of-rust]), so the
searches of the analysis stop at bounds. Past a bound, what is not proven is checked at run time, or
the pun is refused where it cannot be checked. Nothing is proven wrongly.

- **Nesting.** At most 31 levels of arrays, slices and structs around a scalar: `try_pun` of `[u8;
  1]` as 31 nested arrays around a `bool` compiles, and as 32 is refused ("type is nested too
  deeply").
- **Offsets of fields.** Without the `unstable` feature, a struct of the `Rust` representation is
  proven by another type only if its fields have at most 1,024 offsets in all, counting each offset
  that a field may have in some order. Otherwise only the same struct proves it.
- **Orders of fields.** `puns` tries every field order of a `Rust` struct that has up to 6 fields
  with a size or an alignment greater than 1. With more, it takes the size to depend on the order,
  unless the fields need no padding in any order, and without the feature a pun of the struct then
  compiles only to itself.
- **A scalar over several fields.** A scalar of the target that covers several fields of the source,
  such as a `u16` over two `u8`s, is proven only if its values are found within 16,384 combinations
  of those fields' ranges of values.
- **A string over the source.** A `str` of the target, or another type that guarantees what an
  automaton accepts, is proven by running the automaton over at most 4,096 stretches of the source,
  each of padding, of bytes of any value, or of a scalar with restricted values. Over a stretch of
  bytes of any value, it follows the automaton for at most 257 bytes, and checks the string if the
  states that it may be in still change after them.
- **The values of a tag.** Where a variant of an enum of the target is related to the source, the
  analysis knows the values that the source holds where the tag is as at most 8 ranges. Past them,
  what only these values prove, such as a niche of the target over padding of the source variant, is
  not proven.
- **Elements under a `&mut`.** A `&mut` to a part of an array whose elements have rules looks at no
  more than 64 of its elements, and is refused past them.
- **What a check can single out.** The analysis tells apart the first 1,024 parts of a target that a
  check may test: its scalars with restricted values, strings, enums, unions and rules. Those after
  them share one check.

The bounds of rules are in [Limits of the evaluator][rules#limits-of-the-evaluator] and
[Walks][rules#walks].

[valid]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity

[`Error`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html
[`num`]: https://docs.rs/puns/0.3.0-beta.2/puns/num/index.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_ref.html
[`try_pun_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.try_pun_ref.html
[core::mem::transmute]: https://doc.rust-lang.org/1.99.0/core/mem/fn.transmute.html
[crate]: ../README.md
[num::u16bec]: https://docs.rs/puns/0.3.0-beta.2/puns/num/struct.u16bec.html
[num::u8in]: https://docs.rs/puns/0.3.0-beta.2/puns/num/struct.u8in.html
[properly aligned]: https://doc.rust-lang.org/1.99.0/core/ptr/index.html#alignment
[aims]: aims.md
[aims#regions]: aims.md#regions
[api#compile-time-errors]: api.md#compile-time-errors
[layouts]: layouts.md
[not_yet]: not_yet.md
[rules]: rules.md
[rules#limits-of-the-evaluator]: rules.md#limits-of-the-evaluator
[rules#walks]: rules.md#walks
[rust_version_and_targets#limits-of-rust]: rust_version_and_targets.md#limits-of-rust
[soundness#what-deriving-pun-means]: soundness.md#what-deriving-pun-means

