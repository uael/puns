# Testing

`puns` has `unsafe` code, and its analysis decides what that code may do, so the tests check both.
[Soundness][soundness] states what a pun guarantees, and what `puns` assumes to guarantee it.

## The model check

The *model check*, the crate [`puns-model`][model], compares every verdict of the analysis with
*oracles*, which decide without the analysis, from the language and the types' documentation,
whether bytes are a valid value. It takes every ordered pair of its types of the same size, with
every source value up to 2 bytes and a chosen set above. Its oracles of `Rust` enums follow `rustc`,
so they also check what the [experiments][soundness#the-tag-of-an-enum-of-the-rust-representation]
find. It runs in full every night and on demand, and in part on every push, with and without the
`unstable` feature, as its crate documentation describes.

## Miri

The tests of `puns` run under [Miri] on every push, with `-Zmiri-strict-provenance`: with tree
borrows on x86-64, and with stacked borrows on `i686-unknown-linux-gnu`, where `usize` has 32 bits
and a `u64` is aligned to 4, and on `s390x-unknown-linux-gnu`, which is big-endian. A test file that
reaches no `unsafe` code that the others do not, such as the examples other than `ethernet`, does
not run there, nor does the compile-fail test, since Miri cannot run the compiler. CI does not use
`-Zmiri-symbolic-alignment-check`, which would report a misaligned reference where `try_pun_ref`
checked bytes that happened to be aligned, since the check reads the address as an integer.

The safe reads of the pointees of [aims], the module `reads` of [`aims.rs`][aims-tests], run with
tree borrows only ([The provenance of a reference to a value with an eager
aim][soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]), on all three targets.
The model check runs under Miri, with tree borrows on x86-64 only, on a selection of pairs that
reaches each of its `unsafe` paths: [`miri_sample.rs`][sample] names those of `try_pun` and
`try_pun_ref`, and `parts.rs`, `dst.rs`, `views.rs` and `shapes.rs` the others. It does not check
`pun`, `pun_mut`, the checked `_mut` functions or regions there, which the tests of `puns` run.

## The record of verdicts

Without the `unstable` feature, [`tests/seeds.rs`][seeds] records in `tests/seeds.txt` the verdict
of every function on every ordered pair of its 35 types, whole and in part (by `&mut` and from the
end), and which byte patterns each type accepts. CI makes the record without `-Zrandomize-layout`
and under three seeds of it, and each must equal the one in the repository, which checks, for these
pairs, that no verdict depends on an [unspecified layout][layouts].

The layout that `puns` [assumes][layouts#what-puns-assumes] is checked in every build that evaluates
it. Without the feature, `tests/assumed.rs` reads `Option`, `Result` and derived enums through it,
and unit tests compare the values of niches with those that `rustc` gave in the measurements. With
the feature, CI runs the tests about it, such as `tests/rust_enums.rs`, and builds the example
`codegen`, which needs it.

## Compile-fail tests

The programs of [`puns/tests/`][compile-fail] must fail to compile, each with its expected message:
those of `compile-fail` with and without the feature, of `compile-fail-kept` without it, and of
`compile-fail-unstable` with it. Those of `compile-pass` and `compile-pass-kept` must compile.
`discover_reads_padding`, `discover_invalid_tag` and `structure_too_large` check the three [errors
of const evaluation][soundness#errors-of-const-evaluation] that `puns` relies on.

## The derive against other paths and rewritten items

These tests check each claim of [What the derive trusts][soundness#what-the-derive-trusts]:

- `::core` that names another crate: in `puns/tests/core_shadowed.rs` and
  `puns-model/tests/core_shadowed.rs`, its `offset_of!` swaps two fields and its `PhantomData` is
  aligned to 16 bytes, and in the compile-fail case `core_usize_max`, its `usize::MAX` is 1.
- `#[pun(crate = ..)]` that names other items: the compile-fail cases `crate_path_*`, and
  `the_crate_path_does_not_choose_the_functions` in `puns/tests/soundness.rs`.
- `Self`, or a macro, in the type of a field: the compile-fail case `derive_field_type_shadowed`,
  and `self_in_a_field_is_the_type` and `a_macro_in_a_field_names_the_type_of_the_field` in
  `puns/tests/soundness.rs`.
- Identities: the compile-fail case `aim_identity_of_another`, whose crate path names other items,
  `identities_are_not_made_with_core` in `puns-model/tests/core_shadowed.rs`, and
  `puns-model/src/identity_test.rs`, where a library and an executable that include one file give
  its type two identities, on Linux with glibc and with musl. The unit tests of the derive check
  how it reads the arguments of `rustc`.
- An attribute below the derive that changes the item: the compile-fail cases
  `derive_item_rewritten`, `derive_item_replaced` and `derive_enum_tag_rewritten`, and the tests of
  `puns/tests/soundness.rs` that use the attributes of `puns-model/rewrite`.

## Commands

```sh
cargo test -p puns --features verdict              # Without the feature, the record included
cargo test -p puns --features unstable             # With the feature
cargo test -p puns-model                           # The sample of the model check
cargo test --profile model -p puns-model --features full   # The full model check
RUSTFLAGS="-Zrandomize-layout -Zlayout-seed=1" cargo +nightly-2026-11-17 test -p puns --features verdict --test seeds
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --tests
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --lib $(MIRI=1 sh .github/tests.sh default) --target i686-unknown-linux-gnu -- --skip reads::
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --lib $(MIRI=1 sh .github/tests.sh default) --target s390x-unknown-linux-gnu -- --skip reads::
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --test aims --target i686-unknown-linux-gnu -- reads::
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --test aims --target s390x-unknown-linux-gnu -- reads::
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns-model
```

[Miri]: https://github.com/rust-lang/miri
[aims-tests]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns/tests/aims.rs
[compile-fail]: https://github.com/uael/puns/tree/v0.3.0-beta.5/puns/tests
[model]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns-model/src/lib.rs
[sample]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns-model/tests/miri_sample.rs
[seeds]: https://github.com/uael/puns/blob/v0.3.0-beta.5/puns/tests/seeds.rs

[aims]: aims.md
[layouts]: layouts.md
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[soundness]: soundness.md
[soundness#errors-of-const-evaluation]: soundness.md#errors-of-const-evaluation
[soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: soundness.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
[soundness#the-tag-of-an-enum-of-the-rust-representation]: soundness.md#the-tag-of-an-enum-of-the-rust-representation
[soundness#what-the-derive-trusts]: soundness.md#what-the-derive-trusts
