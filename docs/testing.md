# Testing

`puns` has `unsafe` code, and its analysis decides what that code may do, so the tests check both.
[Soundness][soundness] states what a pun guarantees, and what `puns` assumes to guarantee it.

## The model check

The *model check*, the crate [`puns-model`][model], compares every verdict of the analysis with
*oracles*. An oracle decides whether some bytes are a valid value of a type from what the language
and the type's documentation say, without the analysis. The model check takes every ordered pair of
its types of the same size, with every value of the source up to 2 bytes and a chosen set above. Its
oracles of enums of the `Rust` representation follow how `rustc` lays them out, so they also check
the layouts that the [experiments][soundness#the-tag-of-an-enum-of-the-rust-representation] find.
The model check runs in full every night and on demand, and in part on every push, with and without
the `unstable` feature. Its crate documentation describes its types, its oracles and what runs
where.

## Miri

The tests of `puns` run under [Miri] on every push, with `-Zmiri-strict-provenance`. They run with
tree borrows on x86-64, and with stacked borrows on `i686-unknown-linux-gnu`, where `usize` has 32
bits and a `u64` is aligned to 4, and on `s390x-unknown-linux-gnu`, which is big-endian. A test file
that reaches no `unsafe` code that the other files do not, such as the examples other than
`ethernet`, does not run there, nor does the compile-fail test, since Miri cannot run the compiler.
[Commands](#commands) gives the command of each run.

The tests of the safe reads of the pointees of [aims], the module `reads` of
[`aims.rs`][aims-tests], run with tree borrows only ([The provenance of a reference to a value with
an eager aim][soundness#the-provenance-of-a-reference-to-a-value-with-an-eager-aim] says why): on
x86-64, and apart on the 32-bit and big-endian targets, whose runs with stacked borrows skip them.

CI does not use `-Zmiri-symbolic-alignment-check`. It reports a misaligned reference where
`try_pun_ref` checked bytes that happened to be aligned, since the check reads the address as an
integer, which symbolic alignment cannot follow.

The model check runs under Miri too, with tree borrows on x86-64 only, on a selection of pairs that
reaches each of its `unsafe` paths. [`miri_sample.rs`][sample] names the paths of `try_pun` and
`try_pun_ref`, and `parts.rs`, `dst.rs`, `views.rs` and `shapes.rs` the others. There, it does not
check `pun`, `pun_mut`, the checked `_mut` functions or regions, which the tests of `puns` run under
Miri, and calls `pun_mut` only to fill a buffer.

## The record of verdicts

Without the `unstable` feature, `tests/seeds.rs` records in `tests/seeds.txt` the verdict of every
function on every ordered pair of 35 types, whole and in part (by `&mut` and from the end), and
which byte patterns each type accepts from bytes. The types include structs, tuples and enums of the
`Rust` representation, `Option` and `Result`, whose layouts `puns`
[assumes][layouts#what-puns-assumes], unions, rules and aims. CI makes the record without
`-Zrandomize-layout` and under three seeds of it, and each must equal the one in the repository,
which checks, for these pairs, that no verdict depends on an [unspecified layout][layouts] without
the feature.

The layout that `puns` assumes of an enum of the `Rust` representation is checked in every build
that evaluates the layout of such an enum, the tests included. Without the feature,
`tests/assumed.rs` reads `Option`, `Result` and derived enums of the `Rust` representation through
it, and unit tests compare the values of niches with the ones that `rustc` gave in the measurements.

With the feature, the tests that need it run too: enums of the `Rust` representation, `Option` and
`Result`, and the layout that `rustc` chose. CI also builds the example `codegen`, which needs the
feature, as does the benchmark, which is run by hand.

## Compile-fail tests

The programs of [`puns/tests/`][compile-fail] must fail to compile, each with its expected message:
those of `compile-fail` with and without the feature, of `compile-fail-kept` without it, and of
`compile-fail-unstable` with it. `discover_reads_padding`, `discover_invalid_tag` and
`structure_too_large` check the three [errors of const
evaluation][soundness#errors-of-const-evaluation] that `puns` relies on.

## The derive against other paths and rewritten items

[What the derive trusts][soundness#what-the-derive-trusts] states what the generated code
withstands. Tests check each claim: `puns/tests/core_shadowed.rs` and
`puns-model/tests/core_shadowed.rs` give `::core` another crate, whose `offset_of!` swaps two
fields; the compile-fail cases `crate_path_*` and `puns/tests/soundness.rs` give `#[pun(crate =
..)]` other items, and put `Self` or a macro in the type of a field; `aim_identity_of_another` and
`puns-model/src/identity_test.rs` check identities, the second on Linux with glibc and with musl;
and `derive_item_rewritten`, `derive_enum_tag_rewritten` and the attribute of `puns-model/rewrite`
change an item after the derive read it.

## Commands

```sh
cargo test -p puns --features verdict              # Without the feature, the record included
cargo test -p puns --features unstable             # With the feature
cargo test -p puns-model                           # The sample of the model check
cargo test --profile model -p puns-model --features full   # The full model check
RUSTFLAGS="-Zrandomize-layout -Zlayout-seed=1" cargo +nightly-2026-11-17 test -p puns --features verdict --test seeds
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --tests
MIRIFLAGS="-Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --lib $(MIRI=1 sh .github/tests.sh default) --target i686-unknown-linux-gnu -- --skip reads::
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" cargo +nightly-2026-11-17 miri test -p puns --test aims --target i686-unknown-linux-gnu -- reads::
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


