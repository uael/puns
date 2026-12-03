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
not run there, nor does the compile-fail test, since Miri cannot run the compiler.

The safe reads of the pointees of [aims], the module `reads` of [`aims.rs`][aims-tests], run with
tree borrows only ([The provenance of a reference to a value with an eager
aim][soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]), on all three targets.
CI does not use `-Zmiri-symbolic-alignment-check`, which cannot follow an address read as an
integer. The model check runs under Miri, with tree borrows on x86-64 only, on a selection of pairs
that reaches each of its `unsafe` paths, which [`miri_sample.rs`][sample] names. It does not check
`pun`, `pun_mut`, the checked `_mut` functions or regions there, which the tests of `puns` run.

## The record of verdicts

Without the `unstable` feature, `tests/seeds.rs` records in `tests/seeds.txt` the verdict of every
function on every ordered pair of 35 types, whole and in part, and which byte patterns each type
accepts. CI makes the record without `-Zrandomize-layout` and under three seeds of it, and each must
equal the one in the repository, which checks, for these pairs, that no verdict depends on an
[unspecified layout][layouts].

The layout that `puns` [assumes][layouts#what-puns-assumes] is checked in every build that evaluates
it. `tests/assumed.rs` reads `Option`, `Result` and derived enums through it, and unit tests compare
the values of niches with those that `rustc` gave in the measurements.

## Compile-fail tests

The programs of [`puns/tests/`][compile-fail] must fail to compile, each with its expected message:
those of `compile-fail` with and without the feature, of `compile-fail-kept` without it, and of
`compile-fail-unstable` with it. Those of `compile-pass` and `compile-pass-kept` must compile.
`discover_reads_padding`, `discover_invalid_tag` and
`structure_too_large` check the three [errors of const
evaluation][soundness#errors-of-const-evaluation] that `puns` relies on.

## The derive against other paths and rewritten items

Tests check each claim of [What the derive trusts][soundness#what-the-derive-trusts].
`puns/tests/core_shadowed.rs` and `puns-model/tests/core_shadowed.rs` give `::core` another crate,
whose `offset_of!` swaps two fields and whose `PhantomData` is aligned to 16, and the case
`core_usize_max` gives it a `usize::MAX` of 1. The compile-fail cases `crate_path_*` and
`puns/tests/soundness.rs` give `#[pun(crate = ..)]` other items, and put `Self` or a macro in the
type of a field. `aim_identity_of_another` and `puns-model/src/identity_test.rs` check identities,
the second on Linux with glibc and with musl, and the unit tests of the derive check how it reads
the arguments of `rustc`. `derive_item_rewritten`, `derive_enum_tag_rewritten`
and the attribute of `puns-model/rewrite` change an item after the derive read it.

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
[aims-tests]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns/tests/aims.rs
[compile-fail]: https://github.com/uael/puns/tree/v0.3.0-beta.2/puns/tests
[model]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns-model/src/lib.rs
[sample]: https://github.com/uael/puns/blob/v0.3.0-beta.2/puns-model/tests/miri_sample.rs

[aims]: aims.md
[layouts]: layouts.md
[layouts#what-puns-assumes]: layouts.md#what-puns-assumes
[soundness]: soundness.md
[soundness#errors-of-const-evaluation]: soundness.md#errors-of-const-evaluation
[soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim]: soundness.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim
[soundness#the-tag-of-an-enum-of-the-rust-representation]: soundness.md#the-tag-of-an-enum-of-the-rust-representation
[soundness#what-the-derive-trusts]: soundness.md#what-the-derive-trusts
