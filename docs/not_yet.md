# Not done yet

What is planned, each with what it would allow.

- **`Vec`, `String` and maps, through their contents.** The bytes of a `Vec` are a pointer and
  lengths, so today a pun reinterprets what it holds, as [`pun_ref`] of `v.as_slice()`. Planned: a
  pun of the contents that keeps the structure that holds them.
- **Precise `head_mut` and `tail_mut`.** They refuse a struct that has a rule even if the rule reads
  other fields, and an enum that they cover only partly even if all its variants accept what is
  written ([Writes leave a valid source][api#writes-leave-a-valid-source]). Both are planned.
- **Ranges from conditions.** A comparison that held does not narrow the range of a value
  ([Walks][rules#walks]), so a counter that only a comparison bounds, such as `i` in
  `|i| i < count`, is computed on 128 bits. Planned: ranges from the conditions of walks and `if`s.
- **Rules implied by other rules.** A rule of the target is proven only by the same rule, so
  `v % 6 == 0` does not prove `v % 3 == 0`. Planned: proving a rule from the rules that imply it.
- **A checked pun from an enum to a type that is not an enum.** As a source, `puns` knows an enum
  only by the bytes that every variant initializes, so a pun to a struct that requires a byte that
  one variant leaves as padding is refused, even where the check of the tag would exclude that
  variant. Planned: relating such a target to each variant.
- **Checking only what is not proven.** A proven part is read where it [shares a
  check][how_puns_decides#proven-checked-and-refused] with a part that is not, and the pun is
  refused if that read reaches a byte that may be padding. Planned: checking only the parts that are
  not proven.
- **Atomics, `Cell` and `UnsafeCell`.** They allow writes through a `&`, which the functions that
  return a `&` rule out for a [`Pun`] type, and an atomic's alignment is its size ([`Atomic`]).
  Planned: supporting them by value and through `&mut`.
- **More enums of the `Rust` representation assumed.** An enum with a variant whose fields have
  different alignments, one whose niche ties with another, and one whose niche is in a part whose
  fields `rustc` may reorder, are not [assumed][layouts#what-puns-assumes], so their puns need the
  `unstable` feature or a `repr`. Planned: assuming them.
- **`Wrapping` and `Saturating`.** They are `repr(transparent)` around their integer, and do not
  implement `Pun` yet. Planned: `Pun` for both.
- **`repr(transparent)` enums with fields.** Rust gives such an enum the layout of its only field of
  nonzero size, but the derive reads it as an enum of the `Rust` representation, so its puns compile
  only where `puns` [assumes][layouts#what-puns-assumes] its layout. Planned: reading its field.
- **A rule that two variants of a [view][macro@Pun#views] share.** Where neither variant accepts
  every value of the other, each computes the rule for bytes that fail it. Planned: computing each
  such rule once.
- **Checked front and back of a typed value** (`try_head` and so on). [`head`] and [`tail`] prove or
  are refused, and only [`from_head`] and [`from_tail`] check, on bytes. Planned: forms of `head`
  and `tail` that check what they cannot prove.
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

[`Atomic`]: https://doc.rust-lang.org/1.99.0/core/sync/atomic/struct.Atomic.html
[`encodings.rs`]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/examples/encodings.rs
[`from_head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_head.html
[`from_tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.from_tail.html
[`head`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.head.html
[`num`]: https://docs.rs/puns/0.3.0-beta.2/puns/num/index.html
[`Pun`]: https://docs.rs/puns/0.3.0-beta.2/puns/trait.Pun.html
[`pun_ref`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.pun_ref.html
[`tail`]: https://docs.rs/puns/0.3.0-beta.2/puns/fn.tail.html
[api#writes-leave-a-valid-source]: api.md#writes-leave-a-valid-source
[how_puns_decides#proven-checked-and-refused]: how_puns_decides.md#proven-checked-and-refused
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[macro@Pun#views]: https://docs.rs/puns/0.3.0-beta.2/puns/derive.Pun.html#views
[rules#fields-in-a-rule]: rules.md#fields-in-a-rule
[rules#functions]: rules.md#functions
[rules#walks]: rules.md#walks
