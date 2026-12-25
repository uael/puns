# `puns`

The library: `#![no_std]`, no dependency but the derive.

## Where the design is written

- Each chapter of the reference is a file of [`docs/`](../docs), included by
  `src/reference/<chapter>.rs`, which only documents, and imports the crate under `#[cfg(doc)]`
  where its links name items.
- The derive page, on `pub use puns_derive::Pun` in [`src/lib.rs`](src/lib.rs), states each
  attribute, and [The language of rules](../docs/rules.md) what a rule means and reads.
- `Scalar`, in [`src/lib.rs`](src/lib.rs), states the contract of a scalar declared by hand, and
  [Aims](../docs/aims.md) what `puns` guarantees a type that holds an eager aim, such as a
  self-relative pointer, which derives `Pun` with `#[pun(pointer(..))]`.
- [Unspecified layouts](../docs/layouts.md#unspecified-layouts) states the design of the
  `unstable` feature and what `puns` assumes, and [What Rust
  documents](../docs/soundness.md#what-rust-documents) lists what Rust documents and where.
- The invariants that cross modules are in [Soundness](../docs/soundness.md),
  [Layout independence](../docs/layouts.md#layout-independence),
  [Requirements](../docs/how_puns_decides.md#requirements), `Scalar`, the "Safety" of `Pun`, and
  [What the derive trusts](../docs/soundness.md#what-the-derive-trusts).
- What is not done yet is in the chapter [Not done yet](../docs/not_yet.md), and how each item
  would be done, and what it would cost, in the [section of that name](#not-done-yet) below.

`cargo doc --no-deps -p puns --document-private-items` renders the private modules, but `view` is
`#[doc(hidden)]`, so read its documentation in the source.

- [`analysis`](src/analysis.rs) compares two layouts at compile time: whether a pun fits, which
  values are valid, what must be checked, and whether a `&mut` is allowed, a section each.
- [`validate`](src/validate.rs) checks at run time what the marks of the analysis name. It recurses
  over the types, not the values, and each operation of a rule is a constant of a function of its
  own, applied to `layout::Machine`, so no interpreter chooses operations at run time.
- [`narrow`](src/narrow.rs) computes the range of every value of a rule, so that each operation
  runs in a register where it fits, with the same results as on `u128`.
- [`view`](src/view.rs) decides each variant of a view once, from its base: the first later
  variant to which `pun_ref` of the variant is proven, and from which `try_pun_ref` to it compiles.
- [`discover`](src/discover.rs) finds the layouts of enums of the `Rust` representation by
  experiments, and names the facts of the compiler that they rely on.
  [`std_enums`](src/std_enums.rs) applies it to `Option` and `Result`. [`assume`](src/assume.rs)
  computes the layout that `rustc` gives such an enum from the layouts of its fields, where that is
  the same in every layout that Rust allows, and compares it with what the experiments found.
- [`ptr`](src/ptr.rs) splits and builds wide pointers in `const`, verified for each type.

## Invariants of the assumed layouts and of aims

The other invariants that cross modules are in the chapters that the first section names.

- The layout of an enum of the `Rust` representation that `assume` gives counts as the same in every
  layout that Rust allows (`layout::Stable`), because it is a function of the layouts of the fields
  and of whether the last field of a struct among them may be unsized, which its type fixes and no
  layout tells, and a `const` assertion compares it with what `rustc` chose. The scope of the
  assumption admits only enums whose layout that function gives the same way in every layout of
  their fields, and nothing outside it is assumed. Where `Spec::validity` is false, a scalar gives
  no niche that `assume` knows from its own values. It is set only for the closed list of types
  whose `Spec` is what Rust allows (`bool`, `char`, `NonZero`, derived enums without fields), since
  a type has only the niches that the language and the standard library give it ([What `puns`
  assumes](../docs/layouts.md#what-puns-assumes)). A scalar declared by hand gives the niche of the
  type that its bytes are, if its `Spec` declares one (`Spec::stored_as`). `Layout::assumed` returns
  the layout that the experiments found, never the predicted one.
- Each rule of a struct is a leaf of its own (`Layout::rule_leaf`), proven by the same rule of a
  struct of the same extent at the same place, and checked on its own otherwise. The aims at the
  cursor and those that claim a pointee are proven in their order, each by a separate one
  (`Layout::has_rule`), and those that claim are checked all together or not at all
  (`Relation::settle`). `puns-model/tests/proven_aims.rs` compares each such proof with the check of
  the target.
- An identity (`layout::Id`, `Pun::ID`) is defined in [The same
  type](../docs/layouts.md#the-same-type), with its two uses and the types that have one. What the
  derive makes it of, and where it cannot make one, is in the crate docs of `puns-derive`. The
  derive writes it as a literal passed to the pinned `Id::new`, never through a path, from
  `crate_of` in `puns-derive` (`args.rs` reads the arguments of `rustc` where the `std` of the
  derive does not have them) and `this_derive`. Its option tables are those of every `rustc` from
  1.99 (`the_options_are_those_of_rustc`, which CI runs on 1.99 and 1.100), so a new toolchain may
  need them updated. It is pinned by `compile-fail/aim_identity_of_another.rs` (crate path), and by
  `core_shadowed` and `puns_model` (`src/identity_test.rs`) in `puns-model`. The CI job "Linux with
  musl" runs `puns_model` where `std` does not have the arguments. `Aim::equals` compares identities
  and reads no layout of the pointee, `Id::equals` takes off the `ManuallyDrop`s that wrap a whole
  part, and `identity` in `puns-derive` gives a generic type one only where each type parameter is
  bounded by `Pun`.
- An aim (`layout::Aim`: `Start`, `Extent`, and `Check` in `Start::Next`) is the model that
  [Aims](../docs/aims.md) states. The pointee of an eager aim is found within the bytes that the
  check reads (`validate::Input`). `Plan::eager` refuses a value that holds one, `Plan::check_mut`
  a `&mut` to or from one, `Aim::equals` proves one by the same aim, and `Layout::union` refuses one
  in a union. The derive gives an eager aim only to a struct whose field of the aim is an
  `InPlace<T>`, and ties that field to the `InPlace<T>` of `puns` for its own `T` through
  `Layout::in_place` (`item` in `homes`), which no crate path replaces. The documentation of
  `InPlace` says why no safe code makes such a value, and what unsafe code that does takes on, and
  [Eager aims](../docs/soundness.md#eager-aims) why the read is sound.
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
  aim](../docs/soundness.md#the-provenance-of-a-reference-to-a-value-with-an-eager-aim)).
  It is the one safe read of that pointee. `Thin::get` is the `unsafe` read from a pointer, for code
  that owns the bytes. The tests of the safe read are the module `reads` of `tests/aims.rs`
  ([Miri](../docs/testing.md#miri)). A test outside of it runs with stacked borrows too, which
  refuse that read, so it compares the stored offset and not the pointee.
  `aim_mut` writes a pointee from a pointer to the bytes that
  unsafe code owns, and names an aim by its name, a field of the constant `AIMS` that the derive
  writes (`AimOf`). The derive writes no method that writes a pointee: such a method would be
  `unsafe`, and would call a function that the crate path names. The length of a pointee that stores
  it is read from its sized fields or before its value only, by the check and by the read
  (`Layout::stores_length`, `validate::own_length`), so the read never meets a length that the check
  accepted and it cannot read.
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

[The order of the pointees](../docs/aims.md#the-order-of-the-pointees) states the order of a copy.
`Input::claim`, in `validate::check_stored`, claims each pointee in that order. `Input::new` takes
where the pointees of a value may be. `Input::hi` is the end of the window of the claims, which is
compared with the cursor where the window ends, not at each claim (`validate::run`, and `from_tail`,
whose pointees end before its value).

The check of the loops is not in that order. A pointee that waits is claimed where it is found. Its
pointees are claimed later, in a sequence of their own. The window of that sequence goes from the
end of its claim to the start of the next claim of the sequence that claimed it, which that claim
writes where it waits (`Input::open`, `Waiting::hi`). Without a next claim, it goes to the end of
the window of that sequence. The sequence in which a loop starts is not over where the loop returns,
since the value that found its first pointee is still checked. `validate::run` says how it goes on,
in the entry of its last claim (`Waiting::TAIL`) and in a pointee that waits for a loop below. So
the entries of the loops never move. A loop that takes the entry of the last claim goes on in the
sequence, as it does for a pointee that no claim follows (`Waiting::OPEN`).

`tests/aims.rs` compares the check with a walk that claims each pointee where it finds it, on values
of two types that point at each other, and `puns-model/tests/order.rs` on every small tree of three
types under a chain, of up to 6 values with the `full` feature. It also refuses a value at each place
of such trees, under Miri too: a loop that ends at a fault leaves pointees that wait in a frame that
ends with it, and only a run that checks each access finds a write to them.

`Input::spends` takes the bytes of a pointee from the budget that `Error::Limit` states. A claimed
pointee takes nothing. Neither does one at the cursor, which is within its struct and shares no
byte with the other pointees at that cursor. The budget bounds shared pointees, which other aims
may reach. It also bounds the pointees of no byte that hold an eager aim, 1 each, since they may
nest each other at any width.

A pointee at the cursor is within the struct and claims nothing. Its pointee is never handed to a
loop, so that no pointee waits without a claim. A pointee at a stored place has what it stores or a
length as its extent (`Aim::new`); a size in bytes and the rest of the tail, which cut the tail into
regions, are for the cursor only.

The read of a lazy region is a check of its own, whose claims start at the end of the region
(`region_as`).

A shared aim (`Aim::shared`), and what it reaches, are checked with `validate::Shared` in a check
of their own over the same bytes (`validate::check_shared`), which claims nothing, as [The order of
the pointees](../docs/aims.md#the-order-of-the-pointees) says. Its windows are all the bytes, and
its loops hold nothing of the loops of the check that found the aim, so they take its pointees at
any depth. `aim_mut` refuses a shared aim at compile time, and its `# Safety` states what its caller
answers for at a pointee that a shared aim reaches.

### The check in place and its loops

A check visits the value at the top, then each pointee where the aim leads to it. It hands a pointee
over to the loop of its type (`validate::run`, `validate::check_value`) if the pointee is claimed or
within what a shared aim reaches, if its type has an identity, and if a value of that type may lead
to another one through eager aims (`validate::cycles`, a constant that walks the types). It checks
any other in place, nested in the check of the struct whose aim leads to it: one at the cursor, one
of a type without an identity, and one whose type cannot lead back to itself. So the check of types
without a cycle holds no code of the loops and no entry of one.

The first pointee that waits starts the first loop (`validate::start`). In the value of a loop,
every such pointee waits for a loop. The first waits in a register, the others in the 32 entries of
the loop of their type, in its frame, which is lower on the path where another loop runs. Where
these are full, an entry whose window has few bytes is checked at once, in loops of its own
(`validate::make_room`), and leaves its place. So the frames are one for each type on the path,
whatever the data, and as many again for each such check, which nest as deep as the logarithm of the
bytes. The entries of a loop, 0.8 KiB on a target of 64 bits, are in the frame of `validate::start`,
for the first loop, or of `validate::waits_below`, for one of another type: neither is ever inlined.

What no loop takes nests in place. Where its type may lead back to itself, only the data bounds how
deep, so it nests up to `AIM_PARTS` parts of the layouts (`Layout::parts`), and again from a value
of each loop. `Error::Limit` is where it nests too deep. A pointee of any other type takes no parts,
since its type nests once at most on a path, and neither does an empty slice. The pointee of a
shared aim, in place or in a loop, is checked in a check of its own, with loops of its own, of any
type. What a shared aim reaches stays in that check, so a check nests at most one other.

In a `const`, a loop takes the frames of evaluation of one of its values, whatever the depth of the
data, so a check stays within the 128 frames that Rust allows by default under the conditions of
[Bounds of a check](../docs/aims.md#bounds-of-a-check).

### The instances of a check

A check is compiled for each type that it visits, so what tells two checks of one type apart
multiplies the build. `validate::Whole` is all that does, for a check of every part: whether a loop
runs, of which type (`Looped<P, _>`), and whether anything is claimed (`Shared`). The type of the
loop is there only for the parts of its own value, so that a pointee of that type goes to the loop
without a comparison, which made a chain 15 times slower where it compared identities. What such a
value nests in place is checked with `Looped<(), _>`, whatever the loop. A pointee that holds no
eager aim is checked with `All`. So a type has few instances, whatever the types that lead to it:
where the type of each loop on the path was kept, the check of 12 types that point at one another
had 16,848 functions, and has 639. `tests/cycle.rs` builds such types.

- Give a function of the check no type or constant that the checks below it do not need. So a check
  of every part has one place for all fields (`Checks::Place`): with a place for each field, structs
  that each hold two of the next one double the instances at each step.
- Decide by `if const { .. } { .. } else { .. }`, of which `rustc` compiles one side only. A `match`
  on a constant, a `bool` taken out of a `const` block or a `&&` with something else leaves both
  sides in the functions of every type.
- `rustc` refuses instances that nest too deep in one another (`recursion_limit`), and counts them
  for each function apart. So `validate_fields` checks four fields in one instance. `validate` nests
  3 or 4 times for each type of pointee on a path: its value, its field, the `Option` and the
  pointer. So a long path of types of pointees needs a higher limit ([Limits of
  Rust](../docs/rust_version_and_targets.md#limits-of-rust)).

### The stack of a check

A loop takes two pointees for one type where a proof of an aim does (`PointeeType`, `Aim::equals`):
an identity, a size and an alignment. So the stack grows with the bytes only where more pointees
wait than a loop holds, by their logarithm, and stays within what an embedded target has:
`AIM_PARTS` holds the one statement of the measured figures and how they were measured.
`tests/aims.rs` runs deep data of each shape on a thread of 64 KiB, and lists of 1,000 in a `const`.
A change of the validation that makes its frames larger is measured again. `benches/checks.rs` times
the check, with wide and deep data.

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
since the record must be the same under every seed (CI runs three). A type has one layout in a
build, so to look for a verdict that the choice of `rustc` decides, declare the same types in a
dozen modules: one build under a seed then has as many layouts of each.

The trybuild test has passing cases (`tests/compile-pass/` and `tests/compile-pass-kept/`), so that
trybuild builds instead of checking. A filter by case (`-- trybuild=<case>`) leaves them out, so a
refusal that a constant makes is then not seen: write `.stderr` files with a whole run. The one of
`rust_enum_absent_fields` names an allocation of `rustc` by a number, which any change of the
analysis may change. Miri ignores it. Generate its `.stderr` files with the pinned stable, or copy
each from the log of its CI job, where `ACTUAL OUTPUT` is the new file.
`gh api repos/uael/puns/actions/jobs/<job>/logs` gives that log while other jobs of the run go on,
which `gh run view --log` does not. A program that `puns` must accept, and refused once, is a
passing case of its own: in another test file, a refusal keeps the whole file from building, and
names no test. A case whose function takes an unsized type takes a pointer to it,
`let _: fn(&Packet) -> &Flags = flags;`, since `let _ = flags;` instantiates nothing, and the
refusal is not seen.

Each Miri run of the tests is ten jobs in CI. Without the feature, there are eight parts: seven
name their files, of which `tests/aims.rs` is four, by the names of its tests, and the eighth takes
all the remaining files. With the feature, the files that test it are split in two.

To know whether safe code can hold a value, take it from each way that makes one: `from_head`,
`from_bytes`, a `try_` function, the pointee of an aim and a lazy region. A value that `from_head`
refused by a fault of its own, a slice of 5 elements of size 0 with `len = 5`, came from the pointee
of an aim, and `pun_ref` then broke its rule.

`rustc` run by hand on a program that derives `Pun` needs `--crate-name` and
`-C metadata=<16 hex digits>`, as Cargo passes them. Without them no type has an identity, so every
pointee nests in place, and `Error::Limit` comes early with no other sign.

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

## Not done yet

How each item of [Not done yet](../docs/not_yet.md) would be done, and what it would cost, under
the title of the item there.

- **`Vec`, `String` and maps, through their contents.** Their contents are behind a pointer to
  memory that the source does not hold, which no aim reaches, and `puns` is `no_std` without
  `alloc`. It would take a part that leads out of the checked bytes, and `alloc` behind a feature.
- **Precise `head_mut` and `tail_mut`.** The operations of a rule show which fields and bytes it
  reads, so `analysis::cut` could allow a rule over other fields only, and an enum all of whose
  variants accept what is written. A `pun_mut` of a whole value does not require this of rules, so
  the parts and `pun_mut` would be made consistent, by allowing more of the parts or by requiring
  more of `pun_mut`. The bound of 64 elements with rules (`analysis::CUT_ELEMENTS`) would be lifted
  by a period of the array, as the analysis finds it.
- **Ranges from conditions.** Narrowing (`narrow.rs`) uses how a value is computed and the reads
  that succeeded, not a comparison that held. It would follow the branches of a comparison. The
  walks of `Font` in `examples/images.rs` show the case: their states are a power of two and its
  exponent, bounded only by their conditions.
- **Rules implied by other rules.** A prover of arithmetic over the operations of rules, which is
  unbounded in general.
- **A checked pun from an enum to a type that is not an enum.** One relation of the target for each
  variant of the source whose tag it may accept, so the analysis grows with the variants.
- **Checking only what is not proven.** Marks that tell the validation which elements, fields and
  parts are proven, so that it skips them. The marks of the analysis tell parts apart, not
  elements, and not the fields of a union.
- **An eager aim in an array, from another shape.** The elements of an array share their leaves, so
  the proof of an aim in one is that of each. `analysis::covered` would compare each element with
  the part of the source at its place, in the order of the claims, up to a bound as that of
  `CUT_ELEMENTS`.
- **Atomics, `Cell` and `UnsafeCell`.** A layout that says that its bytes may change through a
  `&`, which the functions that return a `&` refuse, where the `# Safety` of `Pun` now excludes an
  `UnsafeCell`, and the alignment of an atomic, which is not that of its integer.
- **More enums of the `Rust` representation assumed.** Each case needs the choice of `rustc`
  measured and stated as part of the assumption (`assume.rs`).
- **`Wrapping` and `Saturating`.** An implementation of `Pun` each, with the layout of their
  integer.
- **`repr(transparent)` enums with fields.** The derive would read the representation and give the
  enum the layout of its field, as it does for a `repr(transparent)` struct.
- **A rule that two variants of a view share.** Where neither accepts every value of the other, the
  later variants with a rule that failed, over the same extent at the same place
  (`Layout::same_extent`, `Layout::has_rule`), could be skipped at once, and the validation would
  then report which rule failed. Every check would carry that report, where it is now a `bool` that
  the optimizer folds.
- **Checked front and back of a typed value.** Four public functions, over the check that
  `from_head` and `from_tail` make.
- **A byte order that a value gives.** A scalar whose byte order is read at run time, which every
  proof of a layout that holds it would take as unknown.
- **A value from what its type fixes.** A function that writes the constant fields, and the fields
  that a `size` or `len` rule reads where the rule reads one field as it is. A rule is not
  invertible in general.
- **Fields of fields, and floating-point fields, in rules.** The derive would check the offset of
  `header.length` or `magic[0]` against the layout of the field, as a scalar of that size there, as
  it does for the fields of the struct.
- **The functions of rules in getters.** A getter would evaluate an expression of rules with the
  evaluator of `layout`, instead of being the Rust code that the derive writes.
- **A size to the end of what holds the value.** A rule value that depends on the bytes that hold
  the value, which `from_head` knows and a reference to the value does not.
- **Choices and recursion in a sequence of types.** A layout that holds itself, which the analysis
  cannot build in `const` without a bound, and a choice among types at one place, which is a view
  within a struct.
