# `puns-derive`

`#[derive(Pun)]`, re-exported as `puns::Pun`.

`puns` documents it, on `pub use puns_derive::Pun` in [`puns/src/lib.rs`](../puns/src/lib.rs): what
it implements, each attribute and its conditions, and, in its section "Compile-time errors", where
each error is reported. Read that page before changing the derive, and keep it true. What the code
that the derive generates trusts, and what it does not, is in [What the derive
trusts](../docs/soundness.md#what-the-derive-trusts), and how the derive meets it in the crate docs,
in `src/lib.rs`.

Its unit tests (`cargo test -p puns-derive --lib`) check how it reads the arguments of `rustc` that
name the crate of an identity (`src/args.rs`), and CI runs them on Rust 1.99, on 1.100 and on Linux
with musl. The rest of the derive is tested from the other crates: by the tests and the
compile-fail cases of `puns`, by the model check, and against a `core` whose items give wrong
answers and an attribute that changes the item after the derive has read it
([`puns-model/CLAUDE.md`](../puns-model/CLAUDE.md)).

The code that the derive writes names each item that is not its own by its whole path, such as
`::core::primitive::usize`, since a name means what the module of the type gives it. The case
`names_shadowed` in `puns/tests/compile-pass/` derives each kind of type where no short name means
what it usually does, and gives each type constants of its own named as those of `Pun`, which is why
the derive writes `<Self as Pun>::ID` and not `Self::ID`. Where a literal, a method of a primitive
type or a type that `rustc` infers does the same, the derive writes that, since
`extern crate .. as core` replaces what a path names. Each name that this code binds starts with
`__`, since a pattern takes a static of that name in the module of the type: a unit test in
`src/lib.rs` looks for others in the templates. The cases `core_usize_max` and
`enum_discriminant_through_a_macro` rest on that.
