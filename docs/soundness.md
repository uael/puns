# Soundness

A pun gives a value of a type only from bytes that are a [valid] value of that type. Either the
analysis proves it at compile time, or a check finds it at run time, and a check reads only
initialized bytes.

For memory safety, `puns` relies on one kind of [rule] only, an eager aim, which its type enforces
([Eager aims](#eager-aims)). Any other rule that no longer holds gives wrong values or a panic,
never undefined behavior.

The layouts come from the implementations of [`Pun`], those of `puns` and those that the derive
writes ([What the derive trusts](#what-the-derive-trusts)). [Testing][testing] describes how all of
this is tested.

## Guarantees and requirements

Unsafe code may rely on what a type guarantees. It must never rely on what a type
[requires][requirements], unless it checked the value itself.

`puns` proves or checks the requirements of a type whenever it makes a value of it, except that
[`zeroed`] checks no rule. A requirement that the source proves is not checked again ([Why the pair
decides][pair]). So a source that safe code or `zeroed` left breaking its own requirements gives a
target that breaks them too. Such a part is still read where it [shares a
check][how_puns_decides#parts-that-share-a-check] with another part, and that check fails.

## Eager aims

The safe method that reads the pointee of an eager [aim][aims] follows it without a check. So an
eager aim must be a guarantee of its type, and it is one for these reasons:

- No safe code makes a value that holds one, since the field of the aim is an [`InPlace`], which no
  safe code makes.
- No function of `puns` returns such a value by value, since the copy would not be where its pointee
  was checked. None gives a `&mut` to or from one, through which a write could move it away from its
  pointee ([No eager aim][api#no-eager-aim]).
- `puns` gives a `&` to such a value in two cases only. Either its check found the pointee in the
  bytes that hold both, which must then all be initialized ([Bytes for a
  pointee][api#bytes-for-a-pointee]), or the same aim at the same place of the source proves it
  ([Checking an aim][aims#checking-an-aim]).
- The read follows the reference to the value, whose provenance covers the pointee under the model
  that `puns` follows ([The provenance of a reference to a value with an eager
  aim](#the-provenance-of-a-reference-to-a-value-with-an-eager-aim)).
- Unsafe code that makes such a value, or gives a `&mut` to one, takes the obligation that
  [`InPlace`] states ([Values made by unsafe code][in-place-unsafe]), and writes a pointee with
  [`aim_mut`], under its `# Safety`.

The `# Safety` of [`Pun`] states this guarantee for every `Pun` type.

## What deriving `Pun` means

Deriving `Pun` makes every field as accessible as if it were public. A value can be made from any
bytes that are valid for its fields and meet its rules. It can be reinterpreted as any type that its
bytes are, and written through a `&mut` to another type. `puns` never knows what a constructor
checks:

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

So a type whose private fields keep an invariant that unsafe code relies on must not derive `Pun`,
and a derived type cannot guarantee a pattern as `str` does.

Nor should a type whose parameters mark something about its values, such as a unit, an invariant
lifetime or what a value was checked against. Types that differ only in such parameters [have the
same layout][layouts#maybeuninit-and-phantomdata], so a pun between them is sound, but the marker no
longer means anything:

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

`#[derive(Pun)]` writes `unsafe impl`s in the crate that derives it. In that crate, any path can
name something else, through `#[pun(crate = ..)]` or `extern crate other as core;`. No such path
changes a layout or an identity:

- Sizes, alignments and offsets are measured on the type as compiled, in const evaluation, and the
  tags of an enum on a value of each variant.
- Every function that makes a layout is fixed by its type, so a path to other items does not
  compile. The views, the reads of pointees and the getters call through the path without `unsafe`,
  so another path changes what they return, but only to a valid value.
- The field of each eager aim is tied to the [`InPlace`] of `puns`.
- A macro in the type of a field gives the field one type, or the type does not compile.

The derive trusts the compiler for what it parses, such as `repr`, from which it takes whether Rust
specifies the layout ([Layout independence][layouts#layout-independence]). It trusts that the
arguments of its process, if they name a crate, are those of the `rustc` that compiles it ([How the
derive names a type][layouts#how-the-derive-names-a-type]). With `-Z cache-proc-macros`, `rustc` may
keep what the derive wrote in an earlier build, so the derive gives no type an identity there, and a
pun that needs one does not compile. `Pun` must not be implemented by hand.

An attribute macro below `#[derive(Pun)]` runs after the derive has read the item, and may change
it. The build fails if the macro puts an item of another kind in place of it, such as a union in
place of a struct, if it adds, removes or renames a field or a variant, or if it changes the type of
a field. Two of these changes are accepted, since they are sound: a field added to a union, and a
struct of one field in place of a union of that field. The build of an enum with fields also fails
if the macro changes a discriminant, or reorders variants whose discriminants are implicit. Under a
new order of the fields or a new `repr`, the layout is that of the type as compiled, or the build
fails. Two changes of a macro are not found:

- the offsets of a variant without a [sample][sample], and the width of the tag of an enum none of
  whose variants has one, which are not checked;
- the offsets of a struct or a union whose `repr(C)` it removes, which are then taken to hold in
  every compilation, though Rust does not promise it.

The [crate documentation of `puns-derive`][puns-derive] says how the derive meets each claim, and
why the two accepted changes are sound. [The derive against other paths and rewritten
items][testing#the-derive-against-other-paths-and-rewritten-items] says how each claim is tested.

## What `puns` relies on

`puns` builds layouts in `const fn`s, from what the compiler reports about each type. What it
concludes from them relies on what Rust documents, and on a few facts that no documentation states.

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

Which bytes a union may hold is not decided ([Unions][layouts#unions]).

The other "option-like" enums are not in the table. `core` [defines them][abi compatibility] as
ABI-compatible with the type that they hold when that type is one of those of the `Option` row,
which gives their size but not their other variant. `Option<bool>` is one byte with `None` at 2 only
because `rustc` does it today, and the documentation of `MaybeUninit` and `UnsafeCell` says that
such layouts vary. So `puns` assumes these layouts, and checks them when compiling ([What `puns`
assumes][layouts#what-puns-assumes]).

### What no documentation states

Each fact below is one that `puns` relies on and no documentation promises, with what checks it.

#### A value whose fields are valid

The Rust Reference lists what validity requires of a struct, a tuple, an array and an enum, in a
list that "is not exhaustive; it may grow or shrink" ([`r-undefined`][undefined]). `puns` takes this
list as complete. So a struct, a tuple or an array is valid if its fields or elements are, whatever
its padding holds, and an enum is valid if its tag is that of a variant whose fields are valid.

Only arrays, slices, tuples, `Option`, `Result` and derived types are described by their fields.
`NonZero` restricts its field with an attribute that stable Rust does not accept, so `puns`
describes it by its documentation.

No test checks this fact, since the oracles of the model check ([`types.rs`][model types]) and Miri
take it too.

#### The tag of a `repr(C)` enum

The Rust Reference gives the tag of a `repr(C)` enum the size and the alignment of a C enum
([`r-layout.repr.c.enum`][c enum]), and does not say that its bytes are initialized. `rustc` stores
it as an integer, so they are. The derive reads the tag at compile time, where an uninitialized byte
fails the build. A pun reads it at run time, such as `pun::<C, u32>` for such an enum `C` without
fields, which Miri runs in the test `a_repr_c_tag_made_at_run_time` of `puns/tests/enums.rs`.

#### The layout in const evaluation

`puns` measures offsets and finds tags in const evaluation, and uses them at run time. No
documentation says that const evaluation sees the bytes of a value, such as the tag of an enum,
where they are at run time, though `rustc` computes both layouts with the same code. The tests and
the model check use these layouts on values made at run time.

#### Pointers to unsized types

A pointer to a struct that ends with a slice or a `str` is an address and the length of its trailing
slice, as a pointer to a slice is. The build fails for an unsized type whose pointer, made by `as`
casts from a pointer to a slice, does not give back both.

#### The tag of an enum of the `Rust` representation

`rustc` tells the variant of such an enum by a direct tag or a niche ([Enums and their
tags][layouts#enums-and-their-tags]), with a niche for several variants with fields since Rust 1.65
([#94075][niche-pr]). The derive finds the tag by *experiments* in const evaluation on a value of
each variant. They verify what they assume, such as that no byte outside the tag tells the variant,
and one that fails stops the build, so no wrong layout is used and a layout of another shape is
refused. The build also fails where `rustc` places the fields of an uninhabited variant before the
others, which `puns` cannot observe.

#### The size of an enum without variants

An enum without variants, such as `Infallible`, has size 0, which the Rust Reference states from
Rust 1.100 ([`r-layout.repr.rust.enum-empty-zst`][enum empty]) and `rustc` 1.99 gives. `puns` relies
on it to count its size as the same in every layout, and asserts it.

#### The discriminant of an enum of the `Rust` representation

`mem::Discriminant<E>` of such an enum holds the index of the variant as an `isize`. `core`
documents it as opaque ([`Discriminant`]), and stable Rust cannot compare two in `const`, so the
experiments read it as an `isize`, assert its size, and check it against the index of each variant.

#### Errors of const evaluation

Const evaluation reports an error where it would otherwise have undefined behavior: a read of an
uninitialized byte, a read of the variant of a value whose tag is not that of a variant with values,
and a slice larger than an object can be. Code that relies on them runs only at compile time:

- The experiments rely on the first two.
- The check of [pointers to unsized types](#pointers-to-unsized-types) relies on the first.
- The derive relies on the first where it reads all the bytes of an enum without fields, to refuse
  one whose `align` gives it padding, and of one of `repr(C)` alone, and where it compares the tags
  of an enum of a primitive or `C` representation with the first bytes of a value of each variant.
- The derive relies on the second where it checks the width of the tag of such an enum.
- The derive relies on the third where it compares an unsized struct with the sizes that `rustc`
  gives for trailing slices of up to 8 elements, which may overflow an `isize`.

[Compile-fail tests][testing#compile-fail-tests] check each of the three.

#### The padding of a new value

A value made in const evaluation, such as `E::A(x)`, has its padding uninitialized, since making it
writes its fields and its tag only. So a byte outside the fields that the experiments read is of the
tag, and one of padding fails the build, as the compile-fail test `discover_reads_padding` checks.

#### The variant read from the tag

Const evaluation reads the variant of a value from its tag alone, though `mem::discriminant` takes a
reference, which must point to a valid value ([`r-undefined.validity.reference-box`][validity
reference]). The experiments rely on it when they move the tag of one variant into a value of
another, and the derive when it checks the width of a tag. The [model
check][testing#the-model-check] checks the layouts that the experiments find.

#### The address read as an integer

To check the alignment of an address at run time, `puns` reinterprets the pointer as a `usize`
through a union, since no stable `const fn` gives the address on Rust 1.99. Of this, `core` says
([`transmute`][transmute]):

> Transmuting pointers to integers in a const context is undefined behavior, unless the pointer was
> originally created from an integer. [...] (And even outside `const`, such transmutation is
> touching on many unspecified aspects of the Rust memory model and should be avoided. [...])

At run time, `core` does not call it undefined behavior, but says to avoid it. No documentation
promises that the integer is the address. `puns` only reads the alignment from it, and never makes a
pointer of it again. A check of an address does not compile in a constant ([In a
constant][api#in-a-constant]), and runs under Miri with strict provenance.

#### The provenance of a reference to a value with an eager aim

The safe read of the pointee of an eager aim goes through the reference to the value that holds the
aim, and the pointee may be outside that value. The reference has the provenance of the pointee's
bytes under tree borrows, not under stacked borrows, and Rust has not decided its aliasing model.
`puns` follows tree borrows, under which these reads are tested ([Miri][testing#miri]).

#### How `rustc` places fields

`rustc` places the fields of a `Rust` struct one after another, in an order of its choosing, each at
the first offset that its alignment allows. So the possible sizes of the struct are those of the
orders, which `puns` tries up to a [bound][how_puns_decides#bounds-of-the-analysis]. Rust only
bounds the offsets ([`r-layout.repr.rust.layout`][rust layout]). If a compiler put padding where no
alignment needs it, the size could be that of no order, and the pun would fail to compile rather
than change what it does.

The [record of verdicts][testing#the-record-of-verdicts] runs under
[`-Zrandomize-layout`][randomize]. The flag rearranges fields "within the degrees of freedom
provided by the largely unspecified default representation", and this "also affects type sizes and
padding". On `nightly-2026-11-17` it only shuffles the order of the fields, so it changes no
alignment ([`rustc_abi`][shuffle]). Its comment says that it may do more in the future.

[how_puns_decides#parts-that-share-a-check]: how_puns_decides.md#parts-that-share-a-check
[valid]: how_puns_decides.md#what-is-a-valid-value
[rule]: rules.md
[requirements]: how_puns_decides.md#requirements
[pair]: how_puns_decides.md#why-the-pair-decides
[aims]: aims.md
[aims#checking-an-aim]: aims.md#checking-an-aim
[api#bytes-for-a-pointee]: api.md#bytes-for-a-pointee
[api#in-a-constant]: api.md#in-a-constant
[api#no-eager-aim]: api.md#no-eager-aim
[how_puns_decides#bounds-of-the-analysis]: how_puns_decides.md#bounds-of-the-analysis
[layouts#enums-and-their-tags]: layouts.md#enums-and-their-tags
[layouts#how-the-derive-names-a-type]: layouts.md#how-the-derive-names-a-type
[layouts#layout-independence]: layouts.md#layout-independence
[layouts#maybeuninit-and-phantomdata]: layouts.md#maybeuninit-and-phantomdata
[layouts#unions]: layouts.md#unions
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[testing]: testing.md
[testing#compile-fail-tests]: testing.md#compile-fail-tests
[testing#miri]: testing.md#miri
[testing#the-derive-against-other-paths-and-rewritten-items]: testing.md#the-derive-against-other-paths-and-rewritten-items
[testing#the-model-check]: testing.md#the-model-check
[testing#the-record-of-verdicts]: testing.md#the-record-of-verdicts

[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.aim_mut.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.4/puns/struct.InPlace.html
[in-place-unsafe]: https://docs.rs/puns/0.3.0-beta.4/puns/struct.InPlace.html#values-made-by-unsafe-code
[`Pun`]: https://docs.rs/puns/0.3.0-beta.4/puns/trait.Pun.html
[`zeroed`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.zeroed.html
[puns-derive]: https://docs.rs/puns-derive/0.3.0-beta.4/puns_derive/
[sample]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#enums-with-fields
[model types]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns-model/src/types.rs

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
