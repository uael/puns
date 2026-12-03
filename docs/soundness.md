# Soundness

A pun gives a value of a type only from bytes that are a [valid] value of that type, which the
analysis proves at compile time, or a check at run time. A check reads only bytes that are
initialized in the source. `puns` relies for memory safety on one [rule], an eager aim, which its
type enforces ([Eager aims](#eager-aims)). Any other rule that no longer holds gives wrong values or
a panic, never undefined behavior.

The analysis compares the layouts that the implementations of [`Pun`] give: those of `puns` for the
types of `core` that it supports, and those of the derive for other types ([What the derive
trusts](#what-the-derive-trusts)). [What `puns` relies on](#what-puns-relies-on) lists what Rust
documents of these layouts, and what no documentation states, each with what checks it, and
[Testing][testing] describes the tests.

## Guarantees and requirements

Unsafe code may rely on what a type guarantees, but never on what it [requires][requirements] of a
value that the unsafe code did not check itself. `puns` proves or checks the requirements of a type
whenever it makes a value of that type, except that [`zeroed`] checks no rule.

A requirement of the target is proven only by the source ([Why the pair decides][pair]), and is not
checked again. So if the source does not meet its own requirements, because safe code wrote its
fields or `zeroed` made it, the target does not either.

## Eager aims

The safe method that reads the pointee of an eager [aim][aims] follows it without a check. So an
eager aim is not a requirement but a guarantee of its type, which holds for these reasons:

- No safe code makes a value that holds an eager aim, since the field of the aim is an [`InPlace`],
  which no safe code makes.
- No function of `puns` returns such a value, which would not be at the place where its pointee was
  checked, nor gives a `&mut` to or from one, since a write could move it away from its pointee.
- `puns` gives a `&` to such a value only after its check found the pointee in the bytes that hold
  both, which must then all be initialized, or where the same aim at the same place of the source
  proves it ([Checking an aim][aims#checking-an-aim]).
- The read follows the reference to the value, whose provenance covers the pointee under the model
  that `puns` follows ([The provenance of a reference to a value with an eager
  aim](#the-provenance-of-a-reference-to-a-value-with-an-eager-aim)).
- Unsafe code that makes such a value, or gives a `&mut` to one, takes the obligation that the
  [`InPlace`] states ([Values made by unsafe code][in-place-unsafe]), and writes a pointee with
  [`aim_mut`], under its `# Safety`.

The `# Safety` of [`Pun`] states this guarantee for every `Pun` type.

## What deriving `Pun` means

Deriving `Pun` makes every field as accessible as if it were public. A value can be made from any
bytes that are valid for its fields and meet its rules, reinterpreted as any type that its bytes
are, and written through a `&mut` to another type, since the functions check what the derive was
told, never what a constructor checks:

```rust
mod even {
  /// Only even numbers, says `new`.
  #[derive(puns::Pun, Clone, Copy)]
  #[repr(transparent)]
  pub struct Even(u32);

  impl Even {
    pub const fn new(value: u32) -> Option<Self> {
      if value % 2 == 0 { Some(Self(value)) } else { None }
    }

    pub const fn get(self) -> u32 {
      self.0
    }
  }
}

assert!(even::Even::new(3).is_none());
// What `new` refuses, `pun` makes.
let odd: even::Even = puns::pun(3u32);
assert_eq!(odd.get(), 3);
```

So a type whose private fields keep an invariant that the derive does not know must not derive
`Pun`, since unsafe code that relies on that invariant has undefined behavior on a value that a pun
made. For the same reason, a derived type cannot guarantee a pattern, as `str` does: `matches` in a
rule is a requirement.

[`PhantomData`][layouts#maybeuninit-and-phantomdata] has no bytes, so types that differ only in
phantom parameters or lifetimes convert to each other freely. A type must not derive `Pun` if its
parameters mark something about its values, such as a unit, an invariant lifetime that ties a value
to a scope, or what a value was checked against. The pun is sound, but the marker no longer means
anything:

```rust
use core::marker::PhantomData;

#[derive(Clone, Copy)]
struct Meters;
#[derive(Clone, Copy)]
struct Feet;

#[derive(puns::Pun, Clone, Copy)]
#[repr(C)]
struct Length<U> {
  value: u32,
  unit: PhantomData<U>,
}

// Not what a unit is for: 3 meters are 3 feet.
let feet: Length<Feet> = puns::pun(Length::<Meters> { value: 3, unit: PhantomData });
assert_eq!(feet.value, 3);
```

## What the derive trusts

`#[derive(Pun)]` writes `unsafe impl`s in the crate that derives it, where safe code can make any
path name something else, with `#[pun(crate = ..)]` or `extern crate other as core;`. The layout and
the identity of a type depend on no path that the deriving crate can redefine:

- Sizes and alignments come from the compiler, and the offset of each field is measured on the type
  as compiled, in const evaluation.
- The tags and the offsets of an enum with fields are read on a value of each variant. A
  discriminant that a macro changes, or variants in another order than the derive read, fail the
  build.
- Every function that makes a layout is fixed by its type, so a path that names other items does not
  compile ("not where the field is", "not the rules of the struct", "not the operations of the
  expression"). The functions of a view, the methods that read pointees and the getters call
  functions through the path in code that holds no `unsafe` block, so another path changes what they
  return, but always to a valid value.
- The field of each eager aim is tied to the [`InPlace`] of `puns`, so a struct with an eager aim
  has no value that safe code makes, whatever the path says.
- A macro in the type of a field gives the field one type, or the type does not compile.

The derive trusts the compiler for what it parses, such as `repr`, and trusts that the arguments of
the process that runs it, if they name a crate, are those of the `rustc` that compiles that crate.
`Pun` must not be implemented by hand.

An attribute macro written below `#[derive(Pun)]` is expanded after the derive read the item. The
derive does not compile if such an attribute adds, removes or renames a field, changes the type of a
field, or adds or removes a variant; a field that it adds to a union is not refused, which is sound.
Where it changes the order of the fields or the `repr`, the layout is that of the type as compiled,
or the build fails. Two things it can still change without failing the build: the offsets of a
variant without a value to measure on, with the width of the tag of an enum none of whose variants
has one; and the offsets of a struct or a union whose `repr(C)` it removes, which are those of this
compilation and are taken to hold in every compilation, which Rust does not promise.

The crate documentation of `puns-derive` says how the derive meets each claim, and [The derive
against other paths and rewritten items][testing#the-derive-against-other-paths-and-rewritten-items]
how each is tested.

## What `puns` relies on

`puns` builds each layout in `const fn`s from what the compiler reports: `size_of` and `align_of`,
the offsets of fields, and `size_of_val_raw` for an unsized type. What it concludes relies on what
Rust documents, and on facts that no documentation states. A message of the derive that starts with
"unsupported compiler", or says that the discriminant of an enum is not what `puns` takes it to be,
means that `rustc` does not behave as this section says: the version of `rustc` is the cause, and no
change of the type fixes it.

### What Rust documents

Each row is a guarantee that `puns` relies on, and where Rust states it: "R" is the [Rust
Reference][rust-reference] and "C" the documentation of [`core`], both of Rust 1.99, the minimum
version of `puns`.

| Guarantee | Where |
|---|---|
| A size is a multiple of the alignment, and the stride of an array | R [`r-layout.properties.size`][size] |
| `bool`, the integers, the floats and `char` have the sizes that the Rust Reference lists, and `usize` and `isize` the same size | R [`r-layout.primitive.size`][primitive size], [`r-layout.primitive.size-align`][primitive size-align] |
| The alignment of a primitive is that of the platform, so `puns` reads it | R [`r-layout.primitive.platform-specific-alignment`][primitive align] |
| Any initialized bytes are an integer or a float | R [`r-type.numeric.validity`][numeric validity] |
| `bool` is one byte, 0 or 1 | R [`r-type.bool.layout`][bool layout], [`r-type.bool.repr`][bool repr] |
| `char` is a `u32` that is a Unicode scalar value | R [`r-type.char.value`][char value], [`r-type.char.layout`][char layout] |
| `[T; N]` is `N` elements one after the other, `[T]` is laid out as the array, and `str` as `[u8]` | R [`r-layout.array`][array], [`r-layout.slice`][slice], [`r-layout.str`][str] |
| `()` has size 0 and alignment 1 | R [`r-layout.tuple.unit`][unit] |
| A struct, a tuple and an array require their fields or elements to be valid, and padding may be uninitialized | R [`r-undefined.validity.struct`][validity struct], [`r-undefined.validity.undef`][validity undef] |
| An enum requires a valid discriminant, and valid fields of the variant that it indicates | R [`r-undefined.validity.enum`][validity enum] |
| A `repr(C)` struct has its fields in order, each at the next offset that its alignment allows | R [`r-layout.repr.c.struct`][c struct] |
| A `repr(C)` union has every field at 0, and `packed(N)` lowers its alignment without moving a field | R [`r-layout.repr.c.union.size-align`][c union], [`r-layout.repr.alignment.packed-fields`][packed fields] |
| An enum without fields of `repr(C)` has the size of a C enum of the target. One of a primitive representation has the size of that integer, and holds its discriminant there | R [`r-layout.repr.c.enum`][c enum], [`r-layout.repr.primitive.enum`][primitive enum], [`r-items.enum.discriminant.access-memory`][discriminant memory] |
| An enum with fields of a primitive representation is a `repr(C)` union of `repr(C)` structs, one for each variant, each of which starts with the tag ([RFC 2195]) | R [`r-layout.repr.primitive.adt`][primitive adt] |
| An enum with fields of `repr(C)`, alone or with a primitive representation, is a `repr(C)` struct of the tag and of a `repr(C)` union of `repr(C)` structs of the fields of each variant ([RFC 2195]) | R [`r-layout.repr.c.adt`][c adt], [`r-layout.repr.primitive-c`][primitive c] |
| `repr(transparent)` has the layout of its field | R [`r-layout.repr.transparent.layout-abi`][transparent] |
| `packed(N)` lowers the alignment of each field to at most `N`, and `align(N)` raises the alignment of the type to at least `N` | R [`r-layout.repr.alignment`][alignment] |
| The `Rust` representation puts each field at a multiple of its alignment, and the type is at least as aligned as its fields | R [`r-layout.repr.rust.layout`][rust layout] |
| The fields of a struct of the `Rust` representation do not overlap, in an order that is not specified | R [`r-layout.repr.rust.layout.struct`][rust struct] |
| A struct of the `Rust` representation whose fields have size 0 has size 0, as does an enum of one such variant | R [`r-layout.repr.rust.struct-zst`][struct zst], [`r-layout.repr.rust.enum-struct-like-zst`][enum struct-like] |
| The `Rust` representation guarantees nothing else | R [`r-layout.repr.rust.unspecified`][rust unspecified] |
| A tuple has the `Rust` representation | R [`r-layout.tuple.def`][tuple] |
| The representation of a type does not change the layout of its fields | R [`r-layout.repr.inter-field`][inter-field] |
| `NonZero<T>` is `T`, except zero | C [`NonZero`, "Layout"][nonzero layout] |
| `Option<T>` is `T`, and `None` is zeros, for a `NonZero` and a `repr(transparent)` struct around one | C [`option`, "Representation"][option representation] |
| `Result<T, E>` has the size of `T`, and `Ok(t)` the bytes of `t`, when `T` is such a type and `E` has size 0 and alignment 1, or the reverse | C [`result`, "Representation"][result representation] |
| `ManuallyDrop<T>` has the layout and the valid values of `T` | C [`ManuallyDrop`] |
| `MaybeUninit<T>` has the size and the alignment of `T`, and any bytes are a value | C [`MaybeUninit`, "Layout"][maybe-uninit layout], [`MaybeUninit`, "Validity"][maybe-uninit validity] |
| `PhantomData<T>` has size 0 and alignment 1 | C [`PhantomData`, "Layout"][phantom layout] |

Which bytes a union may hold is not decided ([Unions][layouts#unions]). Rust also documents that an
"option-like" enum, as [`core` defines it][abi compatibility], is ABI-compatible with the type that
it holds, but this gives the size of the enum and not which bytes its other variant is, so `puns`
takes no layout from it. `Option<bool>` is one byte with `None` at 2 only because `rustc` does it
today, so `puns` assumes such layouts, and checks them when compiling ([What `puns`
assumes][layouts#what-puns-assumes]).

### What no documentation states

Each fact below is one that `puns` relies on and no documentation promises, with what checks it.

#### A value whose fields are valid

The Rust Reference lists what validity requires of a struct, a tuple, an array and an enum, and
warns that its list of undefined behavior "is not exhaustive; it may grow or shrink"
([`r-undefined`][undefined]). `puns` takes these conditions to be all that validity requires: a
struct, a tuple, an array or a slice is valid if its fields or its elements are, whatever its
padding holds, and an enum if its tag is that of a variant whose fields are valid. It describes by
their fields only arrays, slices, tuples, `Option`, `Result`, and the types that derive `Pun`;
`NonZero`, whose field is restricted by an attribute that stable Rust does not accept, is described
by its documentation. No test checks this; the oracles of the model check and Miri take it too.

#### The tag of a `repr(C)` enum

The Rust Reference gives an enum without fields of `repr(C)` alone, and the tag of a `repr(C)` enum
with fields, the size and the alignment of a C enum of the target ([`r-layout.repr.c.enum`][c
enum]), and does not say that each of their bytes is initialized. `rustc` stores the tag as an
integer of that size, so every byte is. A byte that is not initialized fails the build where the
derive reads the tag, and Miri, which reports a read of an uninitialized byte, runs the test
`a_repr_c_tag_made_at_run_time` of `puns/tests/enums.rs`, which reads such a tag at run time.

#### The layout in const evaluation

The layout of a type in const evaluation is the one that it has at run time on the target of the
compilation, since `rustc` computes both with the same code. `puns` measures offsets and finds tags
in const evaluation and uses them at run time. The tests and the model check use these layouts on
values made at run time, natively.

#### Pointers to unsized types

A pointer to a struct that ends with a slice or a `str` has the representation of a pointer to a
slice: an address and the length of its trailing slice. For each unsized type, a pointer made from a
pointer to a slice by `as` casts must give back its address and its length, or the build fails.

#### The tag of an enum of the `Rust` representation

`rustc` tells the variant of such an enum by its tag, a direct tag or a niche ([Enums and their
tags][layouts#enums-and-their-tags]), and has used a niche for several variants with fields since
Rust 1.65 ([#94075][niche-pr]). The derive finds the tag by *experiments* in const evaluation on a
value of each variant, so the tag is where `rustc` put it. The experiments verify what they assume,
among which that no byte outside the tag tells the variant, and one that fails stops the build, so
no wrong layout is used. If `rustc` places the fields of an uninhabited variant before those of the
other variants, the build fails, because `puns` cannot observe where those fields are.

#### The size of an enum without variants

An enum without variants, such as `Infallible`, has size 0. The Rust Reference states it from Rust
1.100 ([`r-layout.repr.rust.enum-empty-zst`][enum empty]), and `rustc` 1.99 gives it. `puns` asserts
that `size_of` gives 0, so another size fails the build.

#### The discriminant of an enum of the `Rust` representation

`mem::Discriminant<E>` of an enum of the `Rust` representation holds the index of the variant as an
`isize`. `core` documents it only as an opaque type ([`Discriminant`]), and stable Rust cannot
compare two of them in `const`, so the experiments read it as an `isize`. Its size is asserted, and
the discriminant of each value they measure is checked to be the index of its variant.

#### Errors of const evaluation

Const evaluation reports an error where it would otherwise have undefined behavior, in three cases:
a read of an uninitialized byte, a read of the variant of a value whose tag is not that of a variant
that has values, and the size of a slice larger than an object can be. Code that relies on them runs
only at compile time: the experiments of the derive, the check of the representation of each pointer
to an unsized type, and the derive's checks of tags and of unsized structs. [Compile-fail
tests][testing#compile-fail-tests] check each of the three errors.

#### The padding of a new value

A value made in const evaluation, such as `E::A(x)`, has its padding uninitialized, because making a
variant writes its fields and its tag and nothing else. So a byte outside the fields that the
experiments read is a byte of the tag, and a byte of padding that they would take for the tag fails
the build, as the compile-fail test `discover_reads_padding` checks.

#### The variant read from the tag

Const evaluation reads the variant of a value from its tag alone, when the tag is that of a variant,
and reads no other byte of the value, though `mem::discriminant` takes a reference to the whole
value and the Rust Reference requires a reference to point to a valid value
([`r-undefined.validity.reference-box`][validity reference]). The experiments rely on it when they
move the tag of one variant into a value of another, and the derive when it checks the width of a
tag. The [model check][testing#the-model-check] checks the layouts that the experiments find.

#### The address read as an integer

To check the alignment of an address at run time, `puns` reinterprets the pointer as a `usize`
through a union, since no stable `const fn` gives the address on Rust 1.99. Of this, `core` says
([`transmute`][transmute]):

> Transmuting pointers to integers in a const context is undefined behavior, unless the pointer was
> originally created from an integer. [...] (And even outside `const`, such transmutation is
> touching on many unspecified aspects of the Rust memory model and should be avoided. [...])

At run time, `core` does not call it undefined behavior, but says to avoid it, and no documentation
promises that the integer is the address, which is never made into a pointer again. A check of an
address does not compile in a constant ([In a constant][api#in-a-constant]). The tests run it under
Miri with strict provenance.

#### The provenance of a reference to a value with an eager aim

The safe method that reads the pointee of an eager aim reads it through the reference to the value
that holds the aim, and the pointee may be outside that value. Under the tree borrows model of Miri,
the reference has the provenance of the pointee's bytes there. Under stacked borrows it does not, so
such a read is not allowed there. Rust has not decided its aliasing model. `puns` follows tree
borrows for the reads of pointees, and their tests run under Miri with tree borrows only
([Miri][testing#miri]).

#### How `rustc` places fields

`rustc` places the fields of a struct of the `Rust` representation one after another, in an order of
its choosing, each at the first offset that its alignment allows. So the sizes that it may give are
those of the orders of the fields, which `puns` tries up to a
[bound][how_puns_decides#bounds-of-the-analysis]. Rust only bounds the offsets
([`r-layout.repr.rust.layout`][rust layout]), and a compiler could put padding where no alignment
needs it. The size that `puns` reads would then match no order, so the struct would no longer count
as the same in every layout, and the pun would fail to compile rather than change what it does. The
[record of verdicts][testing#the-record-of-verdicts] runs under [`-Zrandomize-layout`][randomize],
which on `nightly-2026-11-17` shuffles the order of the fields and does nothing else
([`rustc_abi`][shuffle]).

[valid]: how_puns_decides.md#what-is-a-valid-value
[rule]: rules.md
[requirements]: how_puns_decides.md#requirements
[pair]: how_puns_decides.md#why-the-pair-decides
[aims]: aims.md
[aims#checking-an-aim]: aims.md#checking-an-aim
[api#in-a-constant]: api.md#in-a-constant
[how_puns_decides#bounds-of-the-analysis]: how_puns_decides.md#bounds-of-the-analysis
[layouts#enums-and-their-tags]: layouts.md#enums-and-their-tags
[layouts#maybeuninit-and-phantomdata]: layouts.md#maybeuninit-and-phantomdata
[layouts#unions]: layouts.md#unions
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[testing]: testing.md
[testing#compile-fail-tests]: testing.md#compile-fail-tests
[testing#miri]: testing.md#miri
[testing#the-derive-against-other-paths-and-rewritten-items]: testing.md#the-derive-against-other-paths-and-rewritten-items
[testing#the-model-check]: testing.md#the-model-check
[testing#the-record-of-verdicts]: testing.md#the-record-of-verdicts

[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.aim_mut.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.InPlace.html
[in-place-unsafe]: https://docs.rs/puns/0.3.0-beta.2/puns/struct.InPlace.html#values-made-by-unsafe-code
[`Pun`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[`zeroed`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.zeroed.html

[rust-reference]: https://doc.rust-lang.org/1.99.0/reference/
[`core`]: https://doc.rust-lang.org/1.99.0/core/
[RFC 2195]: https://rust-lang.github.io/rfcs/2195-really-tagged-unions.html
[randomize]: https://doc.rust-lang.org/nightly/unstable-book/compiler-flags/randomize-layout.html
[shuffle]: https://github.com/rust-lang/rust/blob/5df8c02afdf6b882bc301442cea70f026e3d3974/compiler/rustc_abi/src/layout.rs#L616-L638
[transmute]: https://doc.rust-lang.org/1.99.0/core/mem/fn.transmute.html#transmutation-between-pointers-and-integers
[size]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.properties.size
[primitive size]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.primitive.size
[primitive size-align]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.primitive.size-align
[primitive align]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.primitive.platform-specific-alignment
[numeric validity]: https://doc.rust-lang.org/1.99.0/reference/types/numeric.html#r-type.numeric.validity
[bool layout]: https://doc.rust-lang.org/1.99.0/reference/types/boolean.html#r-type.bool.layout
[bool repr]: https://doc.rust-lang.org/1.99.0/reference/types/boolean.html#r-type.bool.repr
[char value]: https://doc.rust-lang.org/1.99.0/reference/types/char.html#r-type.char.value
[char layout]: https://doc.rust-lang.org/1.99.0/reference/types/char.html#r-type.char.layout
[array]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.array
[slice]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.slice
[str]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.str
[unit]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.tuple.unit
[validity struct]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.struct
[validity undef]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.undef
[validity enum]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.enum
[undefined]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined
[validity reference]: https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.reference-box
[c struct]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.c.struct
[c union]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.c.union.size-align
[packed fields]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.alignment.packed-fields
[c enum]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.c.enum
[primitive enum]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.primitive.enum
[discriminant memory]: https://doc.rust-lang.org/1.99.0/reference/items/enumerations.html#r-items.enum.discriminant.access-memory
[c adt]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.c.adt
[primitive adt]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.primitive.adt
[primitive c]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.primitive-c
[transparent]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.transparent.layout-abi
[alignment]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.alignment
[rust layout]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.layout
[rust struct]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.layout.struct
[struct zst]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.struct-zst
[enum struct-like]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.enum-struct-like-zst
[enum empty]: https://doc.rust-lang.org/1.100.0/reference/type-layout.html#r-layout.repr.rust.enum-empty-zst
[rust unspecified]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.rust.unspecified
[tuple]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.tuple.def
[inter-field]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.inter-field
[nonzero layout]: https://doc.rust-lang.org/1.99.0/core/num/struct.NonZero.html#layout-1
[option representation]: https://doc.rust-lang.org/1.99.0/core/option/index.html#representation
[result representation]: https://doc.rust-lang.org/1.99.0/core/result/index.html#representation
[`ManuallyDrop`]: https://doc.rust-lang.org/1.99.0/core/mem/struct.ManuallyDrop.html
[maybe-uninit layout]: https://doc.rust-lang.org/1.99.0/core/mem/union.MaybeUninit.html#layout-1
[maybe-uninit validity]: https://doc.rust-lang.org/1.99.0/core/mem/union.MaybeUninit.html#validity
[phantom layout]: https://doc.rust-lang.org/1.99.0/core/marker/struct.PhantomData.html#layout-1
[abi compatibility]: https://doc.rust-lang.org/1.99.0/core/primitive.fn.html#abi-compatibility
[`Discriminant`]: https://doc.rust-lang.org/1.99.0/core/mem/struct.Discriminant.html
[niche-pr]: https://github.com/rust-lang/rust/pull/94075

