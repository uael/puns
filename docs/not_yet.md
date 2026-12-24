# Not done yet

What is planned, each with what it would allow. How each item would be done, and what it would
cost, is in [Not done yet][not-done] of `puns/CLAUDE.md`, under the same title.

- **`Vec`, `String` and maps, through their contents.** The bytes of a `Vec` are a pointer and
  lengths, so today a pun reinterprets what it holds, as [`pun_ref`] of `v.as_slice()`. Planned: a
  pun of the contents that keeps the structure that holds them.
- **Precise `head_mut` and `tail_mut`.** They refuse a struct that has a rule even if the rule reads
  other fields, and an enum that they cover only partly even if all its variants accept what is
  written ([Writes leave a valid source][api#writes-leave-a-valid-source]), and look at no more
  than 64 elements of an array whose elements have rules. All three are planned.
- **Ranges from conditions.** A comparison that held does not narrow the range of a value
  ([Walks][rules#walks]), so a counter that only a comparison bounds, such as `i` in
  `|i| i < count`, is computed on 128 bits unless the expression also reads the value at that
  offset (`be(i, 1)`), and so is the state of a walk inside two other walks, which makes the check
  longer. Planned: ranges from the conditions of walks and `if`s.
- **Rules implied by other rules.** A rule of the target is proven only by the same rule, so
  `v % 6 == 0` does not prove `v % 3 == 0`, and `a != b` in a struct of 2 bytes does not prove it
  in one of 3, though it does not read the [extent][layouts#padding-and-extent]. Nor does the
  analysis reason about walks, variable-length integers, CRCs or sums, since a checksum only makes
  a check stricter. Planned: proving a rule from the rules that imply it.
- **A checked pun from an enum to a type that is not an enum.** As a source, `puns` knows an enum
  only by the bytes that every variant initializes, so a pun to a struct that requires a byte that
  one variant leaves as padding is refused, even where the check of the tag would exclude that
  variant. Planned: relating such a target to each variant.
- **Checking only what is not proven.** A proven part is read where it [shares a
  check][how_puns_decides#parts-that-share-a-check] with a part that is not, and the pun is
  refused if that read reaches a byte that may be padding, as a proven union or a struct whose rule
  reads its padding may. Planned: checking only the parts that are not proven, and in a target
  union, only the fields that require no such byte initialized.
- **An eager aim in an array, from another shape.** The eager aims in the elements of an array or a
  slice are proven by those of an array or a slice of the same element only, so a struct of two
  pointers does not prove an array of two. Planned: proving them element by element.
- **Atomics, `Cell` and `UnsafeCell`.** They allow writes through a `&`, which the functions that
  return a `&` rule out for a [`Pun`] type. An atomic integer has the size and the bit validity of
  its integer, and an alignment "always equal to its size, even on targets where `T` has alignment
  less than its size" ([`Atomic`]). `Cell<T>` and `UnsafeCell<T>` have "the same in-memory
  representation as" `T` ([`UnsafeCell`]). Planned: supporting them by value and through `&mut`.
- **More enums of the `Rust` representation assumed.** An enum with a variant whose fields have
  different alignments, where the width of the tag follows the field that `rustc` puts first, one
  whose niche is in one of several fields of a variant, or ties with another where a field has two
  such niches itself, and one whose niche is in a part whose fields `rustc` may reorder, are not
  [assumed][layouts#what-puns-assumes], so their puns need the `unstable` feature or a `repr`.
  Planned: assuming them.
- **`Wrapping` and `Saturating`.** They are `repr(transparent)` around their integer, and do not
  implement `Pun` yet. Planned: `Pun` for both.
- **`repr(transparent)` enums with fields.** Rust gives such an enum the layout of its only field of
  nonzero size ([`r-layout.repr.transparent.layout-abi`]), but the derive reads it as an enum of the
  `Rust` representation, so without the `unstable` feature its puns compile only where `puns`
  [assumes][layouts#what-puns-assumes] its layout. Planned: reading its field.
- **A rule that two variants of a [view][macro@Pun#views] share.** Where neither variant accepts
  every value of the other, each computes the rule for bytes that fail it, unless a later variant
  computes it once for both. Planned: computing each such rule once.
- **Checked front and back of a typed value.** [`head`] and [`tail`] prove or are refused, and only
  [`from_head`] and [`from_tail`] check, on bytes. Planned: forms of `head` and `tail` that check
  what they cannot prove, such as `try_head`.
- **A byte order that a value gives.** A type has one byte order, so today a view chooses between a
  type of each byte order ([Views][macro@Pun#views]). Planned: fields whose byte order a value
  gives.
- **A value from what its type fixes.** Today each field is written by hand, as `Default::default()`
  for a constant of [`num`] such as `u8c<7>`. Planned: a function that fills in the constants and
  the length that a rule reads.
- **Fields of fields, and floating-point fields, in rules.** Today a rule reads them with `le` or
  `be` at their offsets ([Fields in a rule][rules#fields-in-a-rule]). Planned: naming
  `header.length` or `magic[0]` in rules.
- **The functions of rules in getters.** A getter has none of the [functions][rules#functions] of
  rules, so today a variable-length integer is decoded by a `const fn` of the user. Planned: these
  functions in getters.
- **A size to the end of what holds the value.** A rule cannot name the end of the bytes that hold
  the value, which an MP4 box of size 0 extends to. Planned: a rule that names it.
- **Choices and recursion in a sequence of types.** A struct, or a chain such as `Then<A, B>` of
  [`encodings.rs`], reads one fixed sequence of types. Planned: a choice among types at one place
  (`OPTIONAL` and `CHOICE` of ASN.1), and a type that holds itself (CBOR, MessagePack).

[how_puns_decides#parts-that-share-a-check]: how_puns_decides.md#parts-that-share-a-check
[`Atomic`]: https://doc.rust-lang.org/1.99.0/core/sync/atomic/struct.Atomic.html
[`UnsafeCell`]: https://doc.rust-lang.org/1.99.0/core/cell/struct.UnsafeCell.html#memory-layout
[`r-layout.repr.transparent.layout-abi`]: https://doc.rust-lang.org/1.99.0/reference/type-layout.html#r-layout.repr.transparent.layout-abi
[not-done]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/CLAUDE.md#not-done-yet
[`encodings.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/encodings.rs
[`from_head`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.from_tail.html
[`head`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.head.html
[`num`]: https://docs.rs/puns/0.3.0-beta.4/puns/num/index.html
[`Pun`]: https://docs.rs/puns/0.3.0-beta.4/puns/trait.Pun.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.pun_ref.html
[`tail`]: https://docs.rs/puns/0.3.0-beta.4/puns/fn.tail.html
[api#writes-leave-a-valid-source]: api.md#writes-leave-a-valid-source
[layouts#padding-and-extent]: layouts.md#padding-and-extent
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[macro@Pun#views]: https://docs.rs/puns/0.3.0-beta.4/puns/derive.Pun.html#views
[rules#fields-in-a-rule]: rules.md#fields-in-a-rule
[rules#functions]: rules.md#functions
[rules#walks]: rules.md#walks
