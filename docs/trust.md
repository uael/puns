# What the derive trusts

`#[derive(Pun)]` writes `unsafe impl`s in the crate that derives it, where safe code can make any
path name something else, with `#[pun(crate = ..)]`, `#[pun(crate)]` or `extern crate other as
core;`. The generated code names `::core` and the root of `puns`, yet what a layout is made of,
and the identity of the type, depend on no path that the deriving crate can redefine. [The derive
against other paths and rewritten items][testing#the-derive-against-other-paths-and-rewritten-items]
says how each of these claims is tested.

## Sizes and offsets

The derive takes sizes and alignments from the compiler, and measures the offset of each field on
the type as compiled, except in a variant without a sample ([Enums with
fields](#enums-with-fields)). It does not use `offset_of!`, a macro named by a path, but projects a
pointer (`&raw const (*p).field`) and subtracts with `byte_offset_from`, which run only in const
evaluation. For a struct of the `Rust` representation and for a union, which are `Sized`, the
pointer is to an uninitialized value. A `repr(C)` or `repr(transparent)` struct may be unsized, so
the pointer is into uninitialized bytes that hold it with a trailing slice of no element: the
smallest power of two from 4096 bytes up, a local of const evaluation. A struct of any size is
measured, and if const evaluation cannot allocate those bytes, the build fails.

## Enums with fields

The derive reads offsets and tags on the [sample] of each variant, which a function of [`Layout`]
makes. A fake `MaybeUninit` or `Option`, named by a path, does not have the type that the functions
of `Layout` take or return, and does not compile.

With a primitive or `C` representation, the derive computes the layout that [RFC 2195] specifies
from the sizes and alignments of the fields, and checks it against the size and alignment of the
enum. It finds the offsets of the fields of a variant on its sample, by code that matches on it
with `byte_offset_from`, a pointer method that no path names. A variant without a sample has the
offsets that RFC 2195 specifies.

The tags are those of an enum without fields that the derive declares next to its implementation,
with the same representation and discriminants, `Self` replaced with the enum. There, a name that a
macro writes may name another item, so a discriminant may have another value. A function of
[`Variant`] compares each tag with the first bytes of the sample of its variant, so such a
discriminant, or reordered variants, fail the build.

A variant without a sample holds a union none of whose fields has values. If a value of it may
exist, its tag must be known from its declaration, as [the derive's conditions on enums with
fields][enums] say, or the build fails (E0080) with "the tag of a variant without a sample is not
known". Such a tag has the same value in both enums, because the items that the derive declares
there all have names that start with `__Pun`, which it refuses in the input.

With the `Rust` representation, the derive finds the layout that `rustc` chose by
[experiments][what_puns_relies_on#the-tag-of-an-enum-of-the-rust-representation] on the samples.
Each sample is written as a constructor expression, `Enum::Variant { field: .. }`, with the names
that the derive read, and the derive asserts that its discriminant is the index of its variant in
the item that it read. So reordered variants fail the build.

## The generated code

The functions that the generated code calls to make a layout are associated functions of [`Layout`],
[`Spec`], [`Rule`], [`Op`], [`Field`], [`Enum`], [`Variant`], [`Crc`], [`Checksum`], [`Varint`],
[`Aim`][struct-aim], [`Start`], [`Extent`], [`Check`] and the identity of a type, and methods of the
values that they return. Hidden constants of `Layout` fix these types with `fn(T)` types that no
path can replace, so a path that names a module or another type for one of them does not compile.
`Layout` itself is the type of `LAYOUT` in the implementation of [`Pun`]. The description of an enum
of the `Rust` representation, whose type the generated code names, is what a function of `Layout`
returns, and the samples of an enum (`layout::Samples`) are what functions of `Layout` take, so only
the real types compile.

Nothing else that the derive names through the path of `puns` makes a layout. A trait that it
implements through the path is the trait of `puns`: otherwise the type does not implement that
trait of `puns`, or the implementation of `Pun` does not compile. The lists of fields and of rules
that it writes as types are checked against the layout. The functions of a view, the methods that
read the pointees of aims and the getters call functions named through the path, in code that
holds no `unsafe` block. A path that names other functions there changes what they return, but
whatever it is, it is a valid value of its type, and an `unsafe` function does not compile there.
The read of an eager pointee is a safe function of `puns`, whose soundness rests on the `# Safety`
of `Pun` alone, which the field of the aim meets. The constant `AIMS` holds values of a type named
through the path, which [`aim_mut`] takes only if it is the [`AimOf`] of `puns`.

The field of each eager aim has the type [`InPlace<T>`][`InPlace`], where `T` is its type in the
layout, `<F as InPlaceOf>::Inner` for a field of type `F`. A trait is named by a path, which may
name another trait than the one of `puns`, and a path may name a type `InPlace<T>` that safe code
makes for some `T`. So the function that ties the fields to the type as compiled, below, gives a
function of `Layout` a `&mut` to a pointer to the field. This compiles only if the field is the
`InPlace<T>` of `puns` for that very `T`, since a `&mut` to a raw pointer admits no coercion. So a
struct to which the derive gives an eager aim has no value that safe code makes, as the `# Safety`
of `Pun` requires of a type with an eager aim.

The trait that says where a field is, `Path`, is sealed, and where a list of fields says that a
field is, counted in the parts of the layout that a check may read, is checked against the layout.
A list of fields, of rules or of the operations of an expression that is not the layout's fails the
build, with "not where the field is", "not the rules of the struct" or "not the operations of the
expression".

The derive writes the type of each field once, as an associated type of a trait that it declares and
implements for the type, where `Self` is the type, as in its declaration. The rest of the generated
code names that associated type. A function that is never called compiles only under two conditions.
The type as compiled must have the fields and variants that the derive read and no other, which an
exhaustive pattern checks. And each field must have exactly its associated type, since a `&mut` to a
`*mut` to the field admits no coercion and no subtype. So a macro in the type of a field, which
expands where `Self` and the names that start with `__Pun` name other items, gives the field one
type, or the type does not compile.

## The identity of a type and the compiler

The identity of a type says whether two parts, or the pointees of two eager aims, are of the same
type ([The same type][same]). It is a literal that the derive writes, passed to an associated
function of the type of identities, which `Layout::PIN` fixes. No path chooses it, neither the
path of `puns` nor `::core`. The literal names:

- The crate being compiled, by the inputs of its `StableCrateId`, which the derive reads from the
  arguments of the `rustc` process that runs it: the name of the crate, whether it is an
  executable, the values of `-C metadata`, and `RUSTC_FORCE_RUSTC_VERSION`. A crate is an
  executable with `--test`, or with `bin` among the types of `--crate-type`. Without either, as
  Cargo compiles a test or a bench without a harness, its types are those of the `#![crate_type]`
  attributes of its root file, which the derive reads as `rustc` does, and it is an executable
  without them. `rustc` refuses two crates of one `StableCrateId` in a program (E0519 for the
  crate it compiles and a dependency, "colliding `StableCrateId` values" for two dependencies), and
  two identities are compared only in a crate that names both types, of one program. So the
  library and the executables of a package, and two packages of one name and one version from two
  sources, are other crates.
- The name of the type, and the number of its derive in that compilation.
- The copy of the derive, as a hash of a `TypeId` of it. A compilation may load two copies, such
  as a `puns-derive` of the registry and one of a git repository, which each number their derives.

An instance of a generic type is named, in addition, by the identity of each of its type
parameters, `<T as Pun>::ID` of the `Pun` that the type implements, and the value of each of its
const parameters, in order. Its lifetimes do not count.

The derive is a library in `rustc`, with its own `std`, which has the arguments of the process on
Windows, on Apple systems and on Linux with glibc. Elsewhere the derive reads them where the system
keeps them: `/proc/self/cmdline` on Linux with another C library (musl), on Android and on another
system with a `/proc` of that format, and `sysctl` on FreeBSD, DragonFly, NetBSD and OpenBSD. CI
runs it on Linux with glibc and with musl, and under Miri. The other systems are not tested.

So two types that derive `Pun` have two identities, unless two copies of the derive in one
compilation have hashes of 64 bits that collide. A type that derives `Pun` has no identity, which
only refuses, where the derive cannot read the arguments as `rustc` does:

- It cannot read them: where rust-analyzer expands the derive, on a system other than those above
  (illumos and Solaris without such a `/proc`, Haiku, AIX), or where `/proc/self/cmdline` may be
  cut (a length that is a multiple of 4096 bytes, as before Linux 4.2).
- They are not what `rustc` reads: not exactly one `--crate-name`, an argument that is not UTF-8,
  an `@file` that cannot be read, an `@shell:` file after `-Z shell-argfiles`, or an option that no
  `rustc` from 1.99 to 1.100 has, such as one of a later version.
- The crate has neither `--crate-type` nor `--test`, and the derive cannot read the types of its
  root file: it is standard input, it cannot be read or parsed, a `crate_type` is not a string of a
  known type, a comment follows a first `#!`, `-Z crate-attr` adds attributes, or the arguments
  have another file, such as the path of `rustc` that `clippy-driver` is given.

`Pun` must not be implemented by hand (the `# Safety` of [`Pun`]), and an implementation of
`Scalar` by hand leaves its identity at none.

The derive names no other item of `::core` than these:

- `Option` with `Some` and `None`, `MaybeUninit`, and the integers `u8`, `u128` and `usize`, as
  types only, which are checked by the types of the traits that it implements and of the functions
  of `puns` that it calls.
- `PhantomData`, only as the field of the types that the derive declares as markers, whose bytes
  nothing reads.
- `Result`, only in the signatures of safe functions, the methods that read the pointees of aims
  and the functions of a view. A fake one changes only these signatures.
- `Sized`, only as a bound. An unsized type still fails to build where the generated code passes it
  to a function of `puns` that needs the real `Sized`.
- `ptr::null()`, the probe of a sized type, which nothing reads, and `panic!`, written only next to
  a compile error of the derive.

It also names `bool`, `u128` and `usize` without a path, where an item of the deriving crate may
have one of these names: they are checked by the types as the integers above. And it derives
`Clone` and `Copy`, by these names, for the enum of tags that it declares next to the
implementation, of which no function of `puns` requires either trait.

The derive trusts the compiler for what it parses, such as `repr`. From the `repr` that it read, it
takes whether Rust specifies the layout, on which a verdict without the `unstable` feature may rely
([Layout independence][independence]). It also trusts that the arguments of the process that runs
it, if they name a crate, are those of the `rustc` that compiles that crate.

## Attribute macros below the derive

An attribute macro written below `#[derive(Pun)]` is expanded after the derive read the item, and
can change what `rustc` compiles. The derive does not compile if such an attribute adds, removes or
renames a field, changes the type of a field, or adds or removes a variant. A field that it adds to
a union is not refused, which is sound: the layout does not accept the field's values in a target
union, and guarantees nothing of a source union.

Where such an attribute changes the order of the fields or the `repr`, the layout is that of the
type as compiled, or the build fails, since the derive measures the offsets and checks the tags and
the variants on the samples, as above. It also checks the width of the tag of an enum of a primitive
or `C` representation. In a copy of each sample, the byte after the tag that the derive read is set
to 0, then to 255. The variant of the copy must stay the same. Const evaluation reads it from the
tag alone ([The variant read from the tag][what_puns_relies_on#the-variant-read-from-the-tag]). So a
wider tag fails the build. A narrower one leaves a byte of padding or of a field where the derive
reads its tag, so the comparison with the samples or the size of the enum fails the build.

What such an attribute can still change without failing the build:

- The offsets of a variant without a sample, and the width of the tag of an enum none of whose
  variants has a sample, which are not checked.
- The offsets of a struct or a union whose `repr(C)` such an attribute removes. They are those of
  this compilation, and are taken to hold in every compilation, which Rust does not promise.

[RFC 2195]: https://rust-lang.github.io/rfcs/2195-really-tagged-unions.html
[enums]: https://docs.rs/puns/0.3.0-beta.1/puns/derive.Pun.html#enums-with-fields
[sample]: https://docs.rs/puns/0.3.0-beta.1/puns/derive.Pun.html#enums-with-fields
[struct-aim]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Aim.html
[`AimOf`]: https://docs.rs/puns/0.3.0-beta.1/puns/struct.AimOf.html
[`aim_mut`]: https://docs.rs/puns/0.3.0-beta.1/puns/fn.aim_mut.html
[`Check`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Check.html
[`Checksum`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Checksum.html
[`Crc`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Crc.html
[`Enum`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Enum.html
[`Extent`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Extent.html
[`Field`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Field.html
[`InPlace`]: https://docs.rs/puns/0.3.0-beta.1/puns/struct.InPlace.html
[`Layout`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Layout.html
[`Op`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Op.html
[`Pun`]: https://docs.rs/puns/0.3.0-beta.1/puns/trait.Pun.html
[`Rule`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Rule.html
[`Spec`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Spec.html
[`Start`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Start.html
[`Varint`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/enum.Varint.html
[`Variant`]: https://docs.rs/puns/0.3.0-beta.1/puns/layout/struct.Variant.html
[independence]: layouts.md#layout-independence
[what_puns_relies_on#the-tag-of-an-enum-of-the-rust-representation]: what_puns_relies_on.md#the-tag-of-an-enum-of-the-rust-representation
[what_puns_relies_on#the-variant-read-from-the-tag]: what_puns_relies_on.md#the-variant-read-from-the-tag
[same]: layouts.md#the-same-type
[testing#the-derive-against-other-paths-and-rewritten-items]: testing.md#the-derive-against-other-paths-and-rewritten-items
