# Rust version and targets

## Minimum Rust version

`puns` needs Rust 1.99 or later, because its design depends on what stable Rust can do in `const`.
The table lists what such a design can use, and the release that made it stable, if any: `puns` does
without the first three rows.

| Feature | Stable |
|---|---|
| [`TransmuteFrom`], [`ptr::metadata`] | no |
| [const traits], [`generic_const_exprs`] | no |
| reflection, [`offset_of!`][offset_of] on enums and slices | no |
| loops in a `const fn` | [1.46][1.46] |
| dereferencing a raw pointer in a `const fn` | [1.58][1.58] |
| [`offset_of!`][offset_of] on sized fields, also in unsized structs | [1.77][1.77] |
| inline `const { .. }` in generic code | [1.79][1.79] |
| `&raw const`, which [the derive][soundness#what-the-derive-trusts] uses instead of `offset_of!` | [1.82][1.82] |
| `&mut` in a `const fn` | [1.83][1.83] |
| [`size_of_val_raw`] and [`align_of_val_raw`] in `const` | [1.99][1.99] |

The last row sets the minimum version: `puns` reads the layout of an unsized type, a struct that
ends with a slice or a `str`, in `const` from a raw pointer with an arbitrary length, which
`size_of_val` cannot do, since it needs a reference, and a reference needs a valid value. On 1.98,
`puns` does not build, because `layout_for_ptr` and its use in `const` are unstable there. CI tests
the crate on 1.99, so the constants that make and compare their layouts are evaluated by that
version too, and builds the library and its examples on 1.100 as well. Const evaluation is also
bounded ([Limits of Rust](#limits-of-rust)).

## Limits of Rust

- **Const evaluation is bounded.** The deny-by-default lint [`long_running_const_eval`] stops it
  after 2,000,000 basic blocks ([`LINT_TERMINATOR_LIMIT`] in `rustc`), with the error "constant
  evaluation is taking a long time". So the analysis cannot take a step for each byte of a type, nor
  a step or an instance for each element of an array, and its searches stop at the
  [bounds][how_puns_decides#bounds-of-the-analysis].
- **No function that a type chooses.** The check of a [rule][rules] is `const fn` code in `puns`,
  generic over the type it checks, where stable Rust cannot call a function that the type chooses. A
  call through a function pointer is refused ("function pointer calls are not allowed in constant
  functions"), and so is a call of a trait method or of an associated function of a trait (E0015,
  "cannot call non-const method" or "cannot call non-const associated function"), since const traits
  are unstable (E0658, "const trait impls are experimental"). The messages are the same on Rust
  1.99.0 and 1.100.0. A function of the user could be called only if the check stopped being
  `const`, or behind a check that runs only outside of `const`, which stable Rust cannot express. So
  a rule calls only the functions of rules. A [getter][macro@Pun#get] may call any `const fn`,
  because the derive writes its code in the deriving crate, which names the function directly. Since
  const traits are unstable, the implementations of standard traits, such as `Display` for [`Error`]
  and the types of [`num`], and `From` between these types and their integers, are not `const`.
- **No comparison of types in `const`.** So `puns` tells types apart by an
  [identity][layouts#the-same-type], which some types lack.
- **No unsized value by value.** Rust cannot return an unsized value by value, and `puns` never
  allocates, so no function returns a new value of an unsized type, such as a struct that ends with
  a slice. To make one, write its bytes, and read them with [`from_bytes`].
- **The tag of an enum of the `Rust` representation is found on values.** Stable Rust tells neither
  where the tag is nor its values: `offset_of!` on variants, `mem::variant_count` and
  `discriminant_value` are unstable. So the derive reads them on a value of each variant, and does
  not compile the enum where it cannot make one ([conditions][macro@Pun#enums-with-fields]), as
  where the variant holds a union none of whose fields has values. The message is then "a variant
  holds a union none of whose fields has values: a value of it may exist, but it has no sample to
  find its tag: unsupported layout".
- **The recursion limit.** The check of a struct recurses over its fields, and that of an enum over
  its variants. With the default [`recursion_limit`] of 128, on Rust 1.100.0, [`from_bytes`] of a
  `repr(C)` struct of 127 `bool`s compiles, and of 128 fails ("reached the recursion limit while
  instantiating"). [`from_bytes`] of a `repr(u16)` enum of 128 variants that each hold a `bool`
  compiles, and of 129 fails. A struct that holds the struct lowers that number of fields by 1, and
  by 1 more for each field before it. A larger type needs a higher `#![recursion_limit]` in the
  crate that calls the function.

## Targets

`puns` builds for every width of `usize` that Rust supports, 16 bits included. CI builds it for two
targets without `std`: `thumbv7em-none-eabihf`, and, on the pinned nightly, `msp430-none-elf`, whose
`usize` has 16 bits. Miri cannot run a 16-bit target, so what must hold there is asserted at compile
time. A value is at most `isize::MAX` bytes, as Rust guarantees, and an offset, a length or a range
that a rule reads is compared with the size of the value as a `u128` before it becomes a `usize`, so
no width overflows. A [`layout::Crc`] has one table instead of sixteen where `usize` has 16 bits,
and computes the same CRCs.

What `unsafe` code assumes of the target (the alignment of a primitive, the width of `usize` and of
`isize`, the byte order) is asserted in a `const` where it is used, or derived from the target.
[Miri][testing#miri] says on which targets the tests run.

[`TransmuteFrom`]: https://doc.rust-lang.org/nightly/core/mem/trait.TransmuteFrom.html
[`ptr::metadata`]: https://doc.rust-lang.org/nightly/core/ptr/fn.metadata.html
[const traits]: https://doc.rust-lang.org/nightly/unstable-book/language-features/const-trait-impl.html
[`generic_const_exprs`]: https://doc.rust-lang.org/nightly/unstable-book/language-features/generic-const-exprs.html
[offset_of]: https://doc.rust-lang.org/1.99.0/core/mem/macro.offset_of.html
[`size_of_val_raw`]: https://doc.rust-lang.org/1.99.0/core/mem/fn.size_of_val_raw.html
[`align_of_val_raw`]: https://doc.rust-lang.org/1.99.0/core/mem/fn.align_of_val_raw.html
[1.46]: https://blog.rust-lang.org/2020/08/27/Rust-1.46.0/
[1.58]: https://blog.rust-lang.org/2022/01/13/Rust-1.58.0/
[1.77]: https://blog.rust-lang.org/2024/03/21/Rust-1.77.0/
[1.79]: https://blog.rust-lang.org/2024/06/13/Rust-1.79.0/
[1.82]: https://blog.rust-lang.org/2024/10/17/Rust-1.82.0/
[1.83]: https://blog.rust-lang.org/2024/11/28/Rust-1.83.0/
[1.99]: https://blog.rust-lang.org/2026/10/01/Rust-1.99.0/

[`layout::Crc`]: https://docs.rs/puns/0.3.0-beta.2/puns/layout/struct.Crc.html
[soundness#what-the-derive-trusts]: soundness.md#what-the-derive-trusts
[testing#miri]: testing.md#miri
[`long_running_const_eval`]: https://doc.rust-lang.org/1.99.0/rustc/lints/listing/deny-by-default.html#long-running-const-eval
[`LINT_TERMINATOR_LIMIT`]: https://github.com/rust-lang/rust/blob/1.99.0/compiler/rustc_const_eval/src/const_eval/machine.rs
[`recursion_limit`]: https://doc.rust-lang.org/1.99.0/reference/attributes/limits.html#r-attributes.limits.recursion_limit
[`Error`]: https://docs.rs/puns/0.3.0-beta.2/puns/enum.Error.html
[`from_bytes`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_bytes.html
[`num`]: https://docs.rs/puns/0.3.0-beta.2/puns/num/index.html
[how_puns_decides#bounds-of-the-analysis]: how_puns_decides.md#bounds-of-the-analysis
[layouts#the-same-type]: layouts.md#the-same-type
[macro@Pun#enums-with-fields]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#enums-with-fields
[macro@Pun#get]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#get
[rules]: rules.md

