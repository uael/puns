# Measured performance

A proven pun compiles to no check, and a checked pun to what the analysis leaves to run time
([Proven, checked and refused][how_puns_decides#proven-checked-and-refused]).

## Machine code

The module documentation of [`puns/examples/codegen.rs`][codegen] gives the machine code of its
functions, and how it was measured.

### Compared with `zerocopy` and `bytemuck`

`zerocopy` and `bytemuck` decide from each type on its own, and a `bool` does not accept every byte,
so with them `&[Switch]` as `&[bool]` is checked, though every `Switch` is 0 or 1. `puns` proves it
from the two types. These functions were compiled on 2026-12-24 with `puns` at the commit `1613608`,
`zerocopy` 0.8.64, `bytemuck` 1.25.2 and `rustc` 1.100.0, for `aarch64-apple-darwin`, in a crate of
their own with `lto = true` and `codegen-units = 1`, by
`cargo rustc --release --lib --target aarch64-apple-darwin -- --emit asm`:

```rust,ignore
#[derive(puns::Pun, zerocopy::IntoBytes, zerocopy::Immutable, bytemuck::NoUninit, Clone, Copy)]
#[repr(u8)]
pub enum Switch {
  Off = 0,
  On = 1,
}

#[unsafe(no_mangle)]
pub fn zc_slice(s: &[Switch]) -> Option<&[bool]> {
  use zerocopy::{IntoBytes, TryFromBytes};
  <[bool]>::try_ref_from_bytes(s.as_bytes()).ok()
}

#[unsafe(no_mangle)]
pub fn bm_slice(s: &[Switch]) -> Option<&[bool]> {
  bytemuck::checked::try_cast_slice(s).ok()
}

#[unsafe(no_mangle)]
pub fn puns_slice(s: &[Switch]) -> &[bool] {
  puns::pun_ref(s)
}
```

`zc_slice` compares every byte with 2, while `puns_slice` returns its argument:

```asm
_zc_slice:
        mov     x8, #0
LBB4_1:
        cmp     x1, x8
        b.eq    LBB4_4
        ldrb    w9, [x0, x8]
        add     x8, x8, #1
        cmp     w9, #2
        b.lo    LBB4_1
        mov     x0, #0
LBB4_4:
        ret

_puns_slice:
        ret
```

`bm_slice` compiles to the same loop as `zc_slice`, and to one more instruction after it. By value,
a `Switch` as a `bool` compiles to `ret` with all three, since the optimizer knows that a `Switch`
is 0 or 1.

## Time

[`puns/benches/checks.rs`][checks] times each check of `puns` next to the same check written by
hand, the best of 7 samples of each case in each run, by
`cargo bench -p puns --features unstable --bench checks` (`opt-level = 3`, LTO, one codegen unit).
[`docs/checks.txt`][record] holds the output of each run, with the commit, the version of
`rustc`, the machine, the date and the load, and `cargo xtask checks-chart` writes the chart and the
table from it.

<!-- checks:start -->
![The time of each check by puns relative to the same check by hand: from 0.030 to 1.60 times,
below 1 for 22 of the 39 cases][chart]

<details>
<summary>The times in nanoseconds per check, the median of 5 runs</summary>

| Case | `puns` | by hand |
|---|---:|---:|
| `ipv4, udp, 64 bytes` | 9.07 | 8.41 |
| `ipv4, udp, 1472 bytes` | 43.5 | 42.6 |
| `ipv4, tcp, 1460 bytes` | 44.4 | 43.9 |
| `ipv4, protocol 253, 1480 bytes` | 4.47 | 4.04 |
| `ipv4, udp, 64 bytes, bad checksum` | 9.07 | 8.39 |
| `ipv6, tcp, 0 headers` | 1.21 | 1.43 |
| `ipv6, tcp, 3 headers` | 2.98 | 3.88 |
| `ipv6, tcp, 12 headers` | 10.4 | 14.3 |
| `ipv6, udp, 3 headers, 64 bytes` | 8.76 | 9.27 |
| `ipv6, udp, 0 headers, 1400 bytes` | 40.4 | 40.4 |
| `udp, from_head` | 1.04 | 1.04 |
| `view enum, udp over ipv4 (first)` | 10.4 | 9.39 |
| `view enum, tcp over ipv4` | 12.6 | 11.4 |
| `view enum, udp, bad checksum` | 10.3 | 9.61 |
| `view enum, arp` | 1.04 | 1.95 |
| `view enum, vlan` | 0.95 | 1.83 |
| `view enum, other ethertype (last)` | 0.86 | 1.68 |
| `[u8] -> [bool], 64 KiB` | 1,228 | 18,379 |
| `[u8] -> [Kind] (1, 2, 3, 7), 4 KiB` | 134 | 4,402 |
| `[u8] -> [Small] (repr(Rust): a tag, a bool), 4 KiB` | 615 | 1,050 |
| `[u8] -> [MaybeFlag] (repr(Rust): a niche), 64 KiB` | 17,036 | 18,369 |
| `[u32] -> [char], 4 KiB` | 156 | 277 |
| `aims, 1 M items (a name, 4 tags)` | 11,637,956 | 9,526,508 |
| `aims, a tree of 1,000 x 1,000` | 2,149,793 | 2,549,216 |
| `aims, a tree of 3 levels of 4` | 231 | 292 |
| `aims, a tree of 19 levels of 2` | 3,820,744 | 3,660,574 |
| `aims, a chain of 100,000` | 261,296 | 377,312 |
| `aims, a chain of 1,000 x 64` | 806,455 | 502,477 |
| `crc32, 64 bytes` | 13.3 | 12.8 |
| `crc32, 64 bytes (by hand: a byte at a time)` | 13.3 | 86.0 |
| `crc-32c (a Crc), 64 bytes` | 15.6 | 12.8 |
| `crc-16/modbus (a Crc), 64 bytes` | 15.5 | 85.5 |
| `crc-16/xmodem (a Crc), 64 bytes` | 15.0 | 98.3 |
| `crc32, 1518 bytes` | 584 | 502 |
| `crc32, 1518 bytes (by hand: a byte at a time)` | 584 | 3,112 |
| `crc-32c (a Crc), 1518 bytes` | 585 | 506 |
| `crc-16/modbus (a Crc), 1518 bytes` | 586 | 3,110 |
| `crc-16/xmodem (a Crc), 1518 bytes` | 613 | 3,340 |
| `sum16, 1500 bytes` | 40.7 | 39.5 |

</details>
<!-- checks:end -->

The size of an IPv4 case is that of its UDP datagram or TCP segment, after the 20-byte header. The
IPv6 cases of TCP time only the walk over the extension headers, and the case of 1400 bytes computes
a checksum that fails.

The code by hand checks a slice with an iterator, such as `bytes.iter().all(|&b| b <= 1)`. It
computes CRC-32 and CRC-32C 16 bytes at a time, as `puns` does, unless the case says a byte at a
time, and the two CRC-16s a byte at a time with a table, so their rows compare two algorithms.

The cases named `aims` check the pointees of [eager aims][aims] with the value that holds them. In
the first, 1,048,576 items each have a name and 4 tags, which hold no pointer. The others are trees
of a type that points at itself, such as a chain of 100,000 nodes. In the last one, 63 other nodes
wait at each of 1,000 nodes, where `puns` [holds 32 at once][aims#bounds-of-a-check]. The code by
hand allocates a list of what is still to check, and does not check that the pointees share no byte.
`puns` checks it, and allocates nothing.

`puns` checks a slice in blocks of up to 64 bytes without a branch where its elements are 1 to 16
bytes of scalars, structs and arrays of at most 16 elements, hold no eager aim, and have no rule
that [reads bytes by offset][rules#reading-the-bytes-of-the-value], holds a walk, divides or takes a
remainder. Other elements, such as an enum with fields, are checked one at a time, as by hand. So a
slice of `MaybeFlag`, whose tag is a niche in a `bool`, takes about as long as by hand.

## Build time

The time of the analysis grows with the number of fields, variants, ranges of values and states of
an automaton ([Bounds of the analysis][how_puns_decides#bounds-of-the-analysis]).
`cargo xtask build-time` ([`xtask/src/build_time.rs`][build-time]) builds a crate that uses `puns`,
and prints the best of 3 builds of that crate alone, in seconds. These times were measured on
2026-12-24, at commit [`98bb00f`][commit], with `rustc` 1.100.0, on a runner of GitHub Actions
(Intel Xeon 6975P-C, 4 CPUs), at a load average of 1. The output of these builds is not in the
repository.

Each struct has five fields, among them an enum and a `bool`. Reading each of 100 structs from bytes
adds about 1.6 s to either build, 16 ms per pair of types.

| Structs | debug, declared | debug, read | release, declared | release, read |
|---:|---:|---:|---:|---:|
| 100 | 0.64 | 2.29 | 0.66 | 2.21 |
| 200 | 1.25 | 4.60 | 1.27 | 4.64 |

A view compares each variant with the later ones, except those that a scalar at the same place
tells apart. Where each variant starts with a different constant, that scalar tells them all apart,
and the build grows about in proportion to the number of variants. Where the values of each variant
are also values of the next one, it grows as the square of that number, or faster in a release
build.

| Variants | distinct, debug | distinct, release | overlapping, debug | overlapping, release |
|---:|---:|---:|---:|---:|
| 4 | 0.18 | 0.20 | 0.21 | 0.21 |
| 8 | 0.28 | 0.29 | 0.38 | 0.35 |
| 16 | 0.49 | 0.49 | 0.93 | 0.74 |
| 32 | 0.97 | 0.94 | 3.12 | 4.74 |
| 64 | 2.10 | 2.05 | 12.3 | 71.2 |

## Costs

Without a checksum or a walk inside a walk, the time of a check grows in proportion to the size of
the value, or of the bytes given to a `size` or `len` rule. A walk takes up to a number of steps
that grows with that size ([Walks][walks]), so a checksum or a walk inside a walk multiplies the
time by the size at each level.

A checked pun is code specialized for its two types, and relies on inlining, which a debug build
mostly does not do, so measure the checks in a release build.

> **Warning:** Walks nest up to 4 deep, so a checksum inside the deepest one takes time in
> proportion to the fifth power of the size. Limit the size of the untrusted bytes that you read
> as such a type.

[how_puns_decides#proven-checked-and-refused]: how_puns_decides.md#proven-checked-and-refused
[how_puns_decides#bounds-of-the-analysis]: how_puns_decides.md#bounds-of-the-analysis
[walks]: rules.md#walks
[aims]: aims.md
[aims#bounds-of-a-check]: aims.md#bounds-of-a-check
[rules#reading-the-bytes-of-the-value]: rules.md#reading-the-bytes-of-the-value
[build-time]: https://github.com/uael/puns/blob/v0.3.0-beta.4/xtask/src/build_time.rs
[checks]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/benches/checks.rs
[codegen]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/codegen.rs
[commit]: https://github.com/uael/puns/commit/98bb00fa9c47c24cc8123dffb752d31768ce0459
[record]: https://github.com/uael/puns/blob/v0.3.0-beta.4/docs/checks.txt
[chart]: https://raw.githubusercontent.com/uael/puns/v0.3.0-beta.4/docs/charts/checks.svg
