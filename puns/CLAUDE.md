# `puns`

The library: `#![no_std]`, no dependency but the derive.

## Where the design is written

- Each chapter of the reference is a file of [`docs/`](../docs), included by
  `src/reference/<chapter>.rs`, which only documents and imports the crate under `#[cfg(doc)]` for
  its links.
- The derive page, on `pub use puns_derive::Pun` in [`src/lib.rs`](src/lib.rs), states each
  attribute, [The language of rules](../docs/rules.md) what a rule means and reads, and
  [What the derive trusts](../docs/trust.md) what the derive trusts.
- `Scalar`, in [`src/lib.rs`](src/lib.rs), states the contract of a scalar declared by hand, and
  [Aims](../docs/aims.md) what `puns` guarantees a type that holds an eager aim, such as a
  self-relative pointer, which derives `Pun` with `#[pun(pointer(..))]`. So `nearest` depends on
  `puns`, not the reverse.
- [Unspecified layouts and the `unstable` feature](../docs/layouts.md) states the design of the
  `unstable` feature and what `puns` assumes, and [What Rust
  documents](../docs/what_puns_relies_on.md#what-rust-documents) lists what Rust documents and
  where.
- The invariants that cross modules are in [Soundness](../docs/soundness.md),
  [Layout independence](../docs/layouts.md#layout-independence),
  [Requirements](../docs/how_puns_decides.md#requirements), `Scalar`, the "Safety" of `Pun`, and
  [What the derive trusts](../docs/trust.md).
- What is not done yet is in [Not yet](../docs/limits.md#not-yet).

`cargo doc --no-deps -p puns --document-private-items` renders the private modules, but `view` is
`#[doc(hidden)]`, so read its documentation in the source.

- [`analysis`](src/analysis.rs) compares two layouts at compile time: whether a pun fits, which
  values are valid, what must be checked, and whether a `&mut` is allowed, a section each.
- [`validate`](src/validate.rs) checks at run time what the marks of the analysis name. It recurses
  over the types, not the values, and each operation of a rule is a constant of a function of its
  own, applied to `layout::Machine`, so no interpreter chooses operations at run time.
- [`narrow`](src/narrow.rs) computes the range of every value of a rule, so that each operation
  runs in a register where it fits, with the same results as on `u128`.
- [`view`](src/view.rs) decides each variant of a view enum once, from its base: the first later
  variant to which `pun_ref` of the variant is proven, and from which `try_pun_ref` to it compiles.
- [`discover`](src/discover.rs) finds the layouts of enums of the `Rust` representation by
  experiments, and names the facts of the compiler that they rely on.
  [`std_enums`](src/std_enums.rs) applies it to `Option` and `Result`. [`assume`](src/assume.rs)
  computes the layout that `rustc` gives such an enum from the layouts of its fields, where that is
  the same in every layout that Rust allows, and compares it with what the experiments found.
- [`ptr`](src/ptr.rs) splits and builds wide pointers in `const`, verified for each type.

## Invariants of the assumed layouts and of aims

The other invariants that cross modules are in the chapters that the first section names.

- The layout of an enum of the `Rust` representation that `assume` gives counts as the same in
  every layout that Rust allows (`layout::Stable`), because it is a function of the layouts of the
  fields, and a `const` assertion compares it with what `rustc` chose. The scope of the assumption
  admits only enums whose layout that function gives the same way in every layout of their
  fields, and nothing outside it is assumed. Where `Spec::validity` is false, a scalar gives no
  niche that `assume` knows from its own values. It is set only for the closed list of types whose
  `Spec` is what Rust allows (`bool`, `char`, `NonZero`, derived enums without fields), since only
  `core` and `std` make niches. A scalar declared by hand gives the niche of the type that its
  bytes are, if its `Spec` declares one (`Spec::stored_as`). `Layout::assumed` returns the layout
  that the experiments found, never the predicted one, so a false declaration only fails the
  build.
- Each rule of a struct is a leaf of its own (`Layout::rule_leaf`), proven by the same rule of a
  struct of the same extent at the same place, after the same aims at the cursor if it is one, and
  checked on its own otherwise.
- An identity (`layout::Id`, `Pun::ID`) names a type by its declaration and by every parameter but
  its lifetimes, so two types with one identity are one type. The derive writes it as a literal
  passed to the pinned `Id::new`, never through a path: the crate by the inputs of its
  `StableCrateId`, read from the arguments of `rustc` (`crate_of` in `puns-derive`, which `rustc`
  keeps unique in a program; `args.rs` reads them where the `std` of the derive does not have
  them), the name, the number of the derive, and the copy of the derive (`this_derive`). Where the
  derive cannot read the arguments as `rustc` does, the type has none: [The identity of a type and
  the compiler](../docs/trust.md#the-identity-of-a-type-and-the-compiler) lists the cases. Its
  option tables are those of every `rustc` from 1.99 (`the_options_are_those_of_rustc`, which CI
  runs on 1.99 and 1.100), so a new toolchain may need them updated. It is pinned by
  `compile-fail/aim_identity_of_another.rs` (crate path), and by `core_shadowed` and `puns_model`
  (`src/identity_test.rs`) in `puns-model` (`::core`, and a library and an executable that include
  one file). The CI job "Linux with musl" runs `puns_model` where `std` does not have the
  arguments. It has three uses only: proving a part that is not `fixed` by the same type at the
  same place, proving an eager aim by the same aim (`Aim::equals`, which reads no layout of the
  pointee), and naming a type without its layout. `ManuallyDrop<T>` is `T` only as the whole of a
  part (`Id::equals`). An identity is made of the identities of the parameters, never of their
  layouts, so that a type that holds itself through a generic type has a layout. The derive gives
  a generic type one only where each type parameter is bounded by `Pun` (`identity` in
  `puns-derive`).
- An aim (`layout::Aim`) is where its pointee is (`Start`: stored, or the cursor of the tail), how
  large it is (`Extent`: what the pointee stores, a length, a size in bytes, or the rest of the tail
  of the struct), and, at the cursor, when it is checked (`Check`, in `Start::Next`): a pointee at a
  stored place is checked with the struct. Every combination that these allow is checked and read.
  The size of a pointee is the size of its value with its metadata, as `size_of_val` gives. An eager
  aim is checked with the struct that holds it, its pointee within the bytes that the check reads
  (`validate::Input`), and code reads the pointee without a check, through a safe method. So no
  function makes a value that holds one (`Plan::eager`), gives a `&mut` to or from one
  (`Plan::eager_mut`), or checks one from a source whose bytes may be padding, only the same aim at
  the same place proves one (`Aim::equals`, with a known identity of the pointee), and a union does
  not hold one (`Layout::union`). The derive gives an eager aim only to a struct whose field of the
  aim (the offset of a pointer, or the bytes of eager regions) is an `InPlace<T>`, which no code
  makes and which is not `Pun`, and checks that the field is the `InPlace<T>` of `puns` for its own
  `T` through `Layout::in_place` (`item` in `homes`), which no crate path replaces, so that no safe
  code makes a value of the struct, nor a reference to one but through `puns`: the documentation of
  `InPlace` states this argument, and the obligation of unsafe code that makes such values, as
  `nearest` does, and the `# Safety` of `Pun` the property that the reads rely on. An `InPlace<T>`
  is a `T` in the layout. A lazy aim, at the cursor, requires of the struct only that its pointee
  fits, so its type counts in a proof only where the pointee stores its
  length.
- Both kinds of start are one rule (`Rule::Aim`), checked in one place (`validate::check_listed`),
  which places the pointee by one step of the cursor (`validate::cursor_step`) or at a stored place
  (`validate::stored_at`), written by the derive in one place (`aim_rule` in `puns-derive`), which
  `pointer(..)` and `regions(..)` enter. What reads a pointee finds it as the check does: the same
  steps of the cursor, which truncate where the check fails (`validate::region_at`), or the same
  expression (`validate::pointer_at`, `validate::value_of`, whose arithmetic is checked). A struct
  may have both, and the pointee of a region may hold eager aims, which its read looks for in the
  bytes of the struct (`tests/aims.rs`).
- The read of the pointee of an eager aim (`name`, from `&self`) is safe: the derive writes a call
  of `aim_of`, a safe function of `puns`, with no `unsafe` block, so a crate path that names another
  function there calls safe code. `aim_of` relies on the `# Safety` of `Pun`, which the `InPlace` of
  the aim meets, and on the provenance of the reference ([The provenance of a reference to a value
  with an eager
  aim](../docs/what_puns_relies_on.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim)).
  There is one read for each pointee, `name(&self)` over `aim_of`, and none from a pointer. Its
  tests are the module `reads` of `tests/aims.rs` ([Miri](../docs/testing.md#miri)). `aim_mut`
  writes a pointee from a pointer to the bytes that unsafe code owns, and names an aim by its name,
  a field of the constant `AIMS` that the derive writes (`AimOf`). The derive writes no method that
  writes a pointee: such a method would be `unsafe`, and would call a function that the crate path
  names. The length of a pointee that stores it is read from its sized fields or before its value
  only, by the check and by the read (`Layout::stores_length`, `validate::own_length`), so the read
  never meets a length that the check accepted and it cannot read.
- A layout cannot hold itself, so an aim holds the size, the alignment and the identity of its
  pointee, and the pointee is reached through `Pun::Rules` (`Rules::Pointee`), so that the type of a
  pointee is written in one place of the derive. A read names the item of its aim by where it is in
  the list of its struct (`Item`: `First`, `After`, hidden, which the derive counts for `AimOf`),
  never by the item, so the pointee that it reads is the one that the check of the struct found,
  whatever its identity. `Aim::new` reads no layout of the pointee for this reason; what it cannot
  assert, `validate::pointee_checked` asserts where the aim is checked or read. The identity of a
  type is `Pun::ID`, made of the identities of its parameters and never of a layout, which its
  layout holds too. The pointee is a `Pointee`, a sealed trait: a `Pun` type, or a `Thin<T, M>`, the
  metadata of a pointer to `T` stored before it as an `M` that ends with the length, at which the
  pointer points, and nothing for a sized `T` (`Metadata::Stored`). `Pun::Metadata` is a sealed
  `Metadata`, `()` exactly when the layout is sized (`Layout::measured` asserts it of every struct).

### The order of the pointees

The pointees of the aims at a stored place are claimed in the order of a copy (`Input::claim`, in
`validate::check_stored`): each starts at or after the cursor, the end of the claims before it and
of the value that the reader reads (`Input::new` takes where its pointees may be), and ends within
the window of the claims (`Input::hi`), which is compared with the cursor where the window ends, not
at each claim (`validate::run`, and `from_tail`, whose pointees end before its value). So the
pointees form a tree, which `aim_mut` relies on, and a cycle is `Validity`.

The check of the loops is not in that order: a pointee that waits is claimed where it is found, and
its pointees later, in a sequence of their own, in a window from the end of its claim to the start
of the next claim of the sequence that claimed it, which that claim writes where it waits
(`Input::open`, `Waiting::hi`), or else to the end of the window of that sequence. The sequence in
which a loop starts is not over where the loop returns, since the value that found its first pointee
is still checked: `validate::run` says how it goes on, in the last claim of the loop
(`Waiting::OPEN`) and in a pointee that waits for a loop below (`Loops::waits_at`), so the entries
of the loops are lists whose entries never move. A loop that takes the entry of the last claim goes
on in the sequence, as it does for its next pointee.

`tests/aims.rs` compares the check with a walk that claims each pointee where it finds it, on values
of two types that point at each other, and `puns-model/tests/order.rs` on every small tree of three
types under a chain, of up to 6 values with the `full` feature.

A claimed pointee takes nothing from the budget of bytes (`Input::spends`), nor does one at the
cursor, which is within its struct and shares no byte with the other pointees at that cursor, nor
one that ends with the tail of a struct that holds no other eager aim (`Layout::most_eager_aims`),
whose nesting is a path: the budget bounds what other aims may reach, shared pointees and those that
end with the tail of a struct that holds another eager aim, whose checks of the same bytes would
multiply at each level, and pointees of no byte that hold an eager aim, 1 each, which may nest each
other at any width. A pointee at the cursor, or one that ends with the tail of its struct
(`Extent::Rest`), is within the struct and claims nothing, and its pointee is never handed to a
loop, so that no pointee waits without a claim. One that takes the rest of the tail starts in its
struct too (`stored_at`), or other aims could reach bytes that nothing claims.

In a struct, the fields are checked before the rules, so the pointees of the aims that its fields
hold are claimed before those of its own aims; and what a pointee stores before its value is checked
before the pointee is claimed. The read of a lazy region is a check of its own, whose claims start
at the end of the region (`region_as`): it does not know the claims of another check.

The pointee of a shared aim (`Aim::shared`), and what it reaches, are checked in place with
`validate::Shared`, which claims nothing, and `aim_mut` refuses the aim at compile time. An aim
within what a shared aim reaches is not claimed either, even one that is not shared, for which
`aim_mut` compiles: its `# Safety` says that nothing tells that such a pointee is reached once. So a
cycle through shared aims ends with `Limit` (the budget of bytes, which `Error::Limit` states), and
their depth is bounded by `AIM_PARTS`; a write through `aim_mut` must leave valid every shared
pointee that overlaps what it writes, since its read trusts it (the `# Safety` of `aim_mut`).

### The check in place and its loops

The functions that check in place (`from_head` and the others) check a pointee in place, nested in
the check of the struct whose aim leads to it, as a check without loops does, and in one pass hand a
pointee whose type holds an eager aim and has an identity over to a loop of its type
(`validate::run`, `validate::check_value`): where its parts are not left (`AIM_PARTS`), where it is
a link of a chain nested in a value of its type past `IN_PLACE` parts, and where a check in a `const`
would not leave room for that loop within the 128 frames of evaluation that Rust allows by default
(`validate::in_place`), so that a `const` check of data of one type stays within them whatever its
depth. A link of a chain is checked in place with `validate::InPlace`, which tells that a link of
its type is nested in it; any other pointee with `All`. So data that the check in place takes,
within what a `const` holds, is checked as a check without loops checks it, at its speed.

The frames that the check of each value takes are counted from the lists of its types
(`validate::frames`, `validate::steps_frames`), which follow the calls of the validation, so a
change of these calls changes them, and `puns-model/tests/frames.rs` compares them with the frames
that `rustc` counts. The count leaves out a pointee that must be aligned, which a `const` never
checks since it cannot read an address. [Bounds of the
checks](../docs/limits.md#bounds-of-the-checks) states what this gives a check in a `const`.

In the value of a loop, every such pointee waits for a loop: the first in a register, the others in
64 entries in the frame of the first loop, one above another, and one whose type has a loop lower on
the path is put below the entries of that loop (`Loops::wait_below`). So the frames are one for each
type on the path, whatever the data. What a loop does not take (its values, the pointees without an
eager aim or an identity, those past the entries) is checked in place, a recursion that the parts of
the layouts bound (`AIM_PARTS` again in each loop, `Layout::parts`), and `Error::Limit` is where
that nests too deep. A pointee without an eager aim, or an empty slice, nests no pointee, so it
takes no parts. Leaves are checked with `All` (`validate::check_value`), so that they have one
instance.

Whether a loop runs is a constant of the checks (`Checks::LOOP`), so that a check in place holds no
code of the loops, and the first loop is cold and never inlined (`validate::start`), and takes the
budget of its pointee itself, so that a check that takes no loop holds no entry and reads nothing
more. `Input` is `repr(C)` with `budget` and `parts` apart, since one load of both waits for the two
stores that wrote them. `benches/checks.rs` times it, with wide and deep data.

A loop takes two pointees for one type where a proof of an aim does (`PointeeType`, `Aim::equals`):
an identity, a size and an alignment. So the stack does not depend on the bytes, and stays within
what an embedded target has: `AIM_PARTS` holds the one statement of the measured figures and how
they were measured. Each part nests a few calls of the validation, and `tests/aims.rs` runs data of
each shape past `AIM_PARTS` on a thread of 64 KiB, and lists of 1,000 in a `const`. A change of the
validation that makes its frames larger is measured again.

The functions on that path hold no copy of a layout, a field or a rule, and what reads one, or
computes before the recursion, is a function of its own in a build without optimizations
(`cfg_attr(not(debug_assertions), inline(always))`: "The stack of a check" in the documentation of
`validate`), so that the frames that wait hold little. Optimized, all of it is inlined, as
`examples/codegen.rs` checks. An assertion of a type that a check makes in `const` is an associated
constant of its own (`validate::AimOf`, `FieldAt`, `RulesOf`), so that a refusal is reported once,
whatever instances check it.

## Commands

The commands that run the tests both ways, the record of verdicts under a seed, and Miri on each
target are in [Commands](../docs/testing.md#commands). These are the others:

```sh
cargo test --test api                # Run only one test file of tests/ (also: bytes, parts, enums, ethernet, str, aims)
cargo test --test api TESTNAME       # Run a single test
cargo test --test compile_fail       # Compile-fail tests (trybuild); TRYBUILD=overwrite to regenerate .stderr
cargo run --example ethernet         # The Ethernet example; it asserts its results and prints `ok`
PUNS_BLESS=1 cargo test -p puns --features verdict --test seeds  # Write the record of verdicts again (`puns/tests/seeds.txt`)
cargo build -p puns --target thumbv7em-none-eabihf  # A target without std (CI also builds msp430-none-elf, see docs/rust_version_and_targets.md)
cargo rustc --release --features unstable --example codegen -- --emit asm -C llvm-args=-x86-asm-syntax=intel  # Machine code, see examples/codegen.rs
cargo bench -p puns --features unstable --bench checks   # Time of the run-time checks, next to the same checks by hand (not in CI)
cargo bench -p puns --features unstable --bench checks -- ipv6  # Only the cases whose name has `ipv6`
```

## Tests

Most of what the tests and CI run is without the `unstable` feature, the default: every test
that builds without it (`tests/seeds.rs` needs `verdict`), the cases of `compile-fail-kept`
included. Only what is about the feature runs with it: the targets of
`required-features = ["unstable"]`, the files with tests under `#[cfg(feature = "unstable")]`
(`.github/tests.sh` lists both), and the cases of `compile-fail-unstable`. A test that does not
compile without the feature is one of these, or relies on an unspecified layout. A change of the
analysis that changes a verdict of `tests/seeds.txt` is written again with `PUNS_BLESS=1` and read,
since the record must be the same under every seed (CI runs three).

The trybuild test has passing cases (`tests/compile-pass/` and `tests/compile-pass-kept/`), so that
trybuild builds instead of checking. Miri ignores it. Generate its `.stderr` files with the pinned
stable.

Each Miri run of the tests is ten jobs in CI. Without the feature, there are eight parts: seven
name their files, of which `tests/aims.rs` is four, by the names of its tests, and the eighth takes
all the remaining files. With the feature, the files that test it are split in two.

What `unsafe` code assumes of the target is run under Miri on a target where the assumption does
not hold ([Miri](../docs/testing.md#miri)). A new `unsafe` block that reads a type at an address
comes with the test that stresses it (an over-aligned type, an integer wider than `isize`, the
other byte order).

`Layout::PIN` fixes the types whose functions make a layout, and `Layout::PIN_AIMS` those of the
rule of an aim, so a new type whose functions the derive calls goes there. The cases `crate_path_*`
of `tests/compile-fail` test that no path of `#[pun(crate = ..)]` replaces one, and `fakecore` in
`puns-model` that `::core` does not.

The self-relative pointer of the tests (`Near`, in `tests/support/aims.rs`) derives `Pun` with an
eager aim through the public API only, as another crate would declare it. The compile-fail cases
include it by `#[path]`.

## Measurements

Do not let the machine code of `examples/codegen.rs` regress: compare it with the table of its
module documentation before and after a change of the library.

Run `benches/checks.rs` on the tree before and the tree after a change of the evaluator or the
validators, one right after the other. The machine should be idle, since its load changes the
times. The benchmark takes minutes to build (release, LTO), and is not a check of CI. With
`PUNS_BENCH_RUNS=1000` and `PUNS_BENCH_SIDE=puns` (or `hand`), it runs a case that many times
instead, for `valgrind --tool=callgrind --toggle-collect='*checks*runs*'`, which gives a count of
instructions per check that a loaded machine does not change.
