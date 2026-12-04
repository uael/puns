# Measured performance

A proven pun compiles to no check, and a checked pun to what the analysis leaves to run time
([Proven, checked and refused][how_puns_decides#proven-checked-and-refused]).

## Machine code

The module documentation of [`puns/examples/codegen.rs`][codegen] gives the machine code of its
functions, and how it was measured.

### Compared with `zerocopy` and `bytemuck`

`zerocopy` and `bytemuck` decide from each type on its own, and a `bool` does not accept every byte,
so with them `&[Switch]` as `&[bool]` is checked, though every `Switch` is 0 or 1. `puns` proves it
from the two types. On 2026-11-21, these functions were compiled with `zerocopy` 0.8.63, `bytemuck`
1.25.2 and `rustc` 1.100.0, for `aarch64-apple-darwin`, in a crate of their own with `lto = true`
and `codegen-units = 1`, by `cargo rustc --release --lib -- --emit asm`. The revision of `puns` is
not recorded, and the assembly is not in the repository:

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

`zc_slice` compiles to a loop of 9 instructions, and `bm_slice` to one of 10, each comparing every
byte with 2. `puns_slice` compiles to `ret`. By value, a `Switch` as a `bool` compiles to `ret` with
all three, since the optimizer knows that a `Switch` is 0 or 1.

## Time

[`puns/benches/checks.rs`][checks] times each check of `puns` next to the same check written by
hand, the best of 7 samples of each case in each run, by
`cargo bench -p puns --features unstable --bench checks` (`opt-level = 3`, LTO, one codegen unit).
[`docs/checks-2026-11-21.txt`][record] holds the output of each run, with the commit, the version of
`rustc`, the machine, the date and the load, and `cargo xtask checks-chart` writes the chart and the
table from it.

<!-- checks:start -->
![The time of each check by puns relative to the same check by hand: from 0.038 to 1.52 times,
below 1 for 22 of the 33 cases][chart]

<details>
<summary>The times in nanoseconds per check, the median of 5 runs</summary>

| Case | `puns` | by hand |
|---|---:|---:|
| `ipv4, udp, 64 bytes` | 5.07 | 4.59 |
| `ipv4, udp, 1472 bytes` | 22.1 | 22.4 |
| `ipv4, tcp, 1460 bytes` | 22.2 | 22.0 |
| `ipv4, protocol 253, 1480 bytes` | 2.80 | 2.48 |
| `ipv4, udp, 64 bytes, bad checksum` | 5.07 | 4.59 |
| `ipv6, tcp, 0 headers` | 1.52 | 1.38 |
| `ipv6, tcp, 3 headers` | 2.29 | 3.46 |
| `ipv6, tcp, 12 headers` | 5.87 | 10.7 |
| `ipv6, udp, 3 headers, 64 bytes` | 4.57 | 5.59 |
| `ipv6, udp, 0 headers, 1400 bytes` | 20.4 | 21.1 |
| `udp, from_head` | 0.77 | 0.77 |
| `view enum, udp over ipv4 (first)` | 5.58 | 5.10 |
| `view enum, tcp over ipv4` | 6.97 | 6.25 |
| `view enum, udp, bad checksum` | 5.09 | 5.24 |
| `view enum, arp` | 0.86 | 1.15 |
| `view enum, vlan` | 0.73 | 1.27 |
| `view enum, other ethertype (last)` | 0.76 | 1.02 |
| `[u8] -> [bool], 64 KiB` | 632 | 16,640 |
| `[u8] -> [Kind] (1, 2, 3, 7), 4 KiB` | 97.2 | 1,057 |
| `[u8] -> [Small] (repr(Rust): a tag, a bool), 4 KiB` | 490 | 813 |
| `[u8] -> [MaybeFlag] (repr(Rust): a niche), 64 KiB` | 25,352 | 16,646 |
| `[u32] -> [char], 4 KiB` | 85.4 | 276 |
| `crc32, 64 bytes` | 10.8 | 11.4 |
| `crc32, 64 bytes (by hand: a byte at a time)` | 10.8 | 66.3 |
| `crc-32c (a Crc), 64 bytes` | 12.4 | 11.4 |
| `crc-16/modbus (a Crc), 64 bytes` | 12.4 | 66.0 |
| `crc-16/xmodem (a Crc), 64 bytes` | 12.1 | 74.2 |
| `crc32, 1518 bytes` | 492 | 1,174 |
| `crc32, 1518 bytes (by hand: a byte at a time)` | 490 | 2,813 |
| `crc-32c (a Crc), 1518 bytes` | 399 | 1,187 |
| `crc-16/modbus (a Crc), 1518 bytes` | 389 | 2,813 |
| `crc-16/xmodem (a Crc), 1518 bytes` | 451 | 3,188 |
| `sum16, 1500 bytes` | 22.1 | 21.9 |

</details>
<!-- checks:end -->

The size of an IPv4 case is that of its UDP datagram or TCP segment, after the 20-byte header. The
IPv6 cases of TCP time only the walk over the extension headers, and the case of 1400 bytes computes
a checksum that fails.

The code by hand checks a slice with an iterator, such as `bytes.iter().all(|&b| b <= 1)`. It
computes CRC-32 and CRC-32C 16 bytes at a time, as `puns` does, unless the case says a byte at a
time, and the two CRC-16s a byte at a time with a table, so their rows compare two algorithms.

`puns` checks a slice in blocks of up to 64 bytes without a branch where its elements are 1 to 16
bytes of scalars, structs and arrays of at most 16 elements, hold no eager aim, and have no rule
that [reads bytes by offset][rules#reading-the-bytes-of-the-value], holds a walk, divides or takes a
remainder. Other elements, such as an enum with fields, are checked one at a time, so a slice of
`MaybeFlag`, whose tag is a niche in a `bool`, is slower than by hand.

## Build time

The time of the analysis grows with the number of fields, variants, ranges of values and states of
an automaton ([Bounds of the analysis][how_puns_decides#bounds-of-the-analysis]).
`cargo xtask build-time` ([`xtask/src/build_time.rs`][build-time]) builds a crate that uses `puns`,
and prints the best of 3 builds of that crate alone, in seconds. These times were measured on
2026-11-21, with the library of [#25][pull-25] (commit [`4176671`][commit]), which `main` does not
hold, `rustc` 1.100.0, on an Apple M4 Max (14 cores, 36 GiB) with macOS 26.7.2, at a load average
between 3.9 and 4.3. The output of these builds is not in the repository.

Each struct has five fields, among them an enum and a `bool`. Reading each of 100 structs from bytes
adds 1.7 s to a debug build and 0.74 s to a release build, about 17 ms and 7 ms per pair of types.

| Structs | debug, declared | debug, read | release, declared | release, read |
|---:|---:|---:|---:|---:|
| 100 | 0.42 | 2.13 | 0.43 | 1.17 |
| 200 | 0.75 | 4.19 | 0.77 | 2.24 |

A view compares each variant with the later ones, except those that a scalar at the same place
tells apart. Where each variant starts with a different constant, that scalar tells them all apart,
and the build grows about in proportion to the number of variants. Where the values of each variant
are also values of the next one, it grows as the square of that number, or faster in a release
build.

| Variants | distinct, debug | distinct, release | overlapping, debug | overlapping, release |
|---:|---:|---:|---:|---:|
| 4 | 0.19 | 0.18 | 0.20 | 0.19 |
| 8 | 0.25 | 0.22 | 0.28 | 0.26 |
| 16 | 0.42 | 0.32 | 0.72 | 0.47 |
| 32 | 0.81 | 0.59 | 2.53 | 1.89 |
| 64 | 1.74 | 1.26 | 9.89 | 24.9 |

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
[rules#reading-the-bytes-of-the-value]: rules.md#reading-the-bytes-of-the-value
[build-time]: https://github.com/uael/puns/blob/v0.3.0-beta.4/xtask/src/build_time.rs
[checks]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/benches/checks.rs
[codegen]: https://github.com/uael/puns/blob/v0.3.0-beta.4/puns/examples/codegen.rs
[pull-25]: https://github.com/uael/puns/pull/25
[commit]: https://github.com/uael/puns/commit/4176671c690b6a75de775d3d4c6f6c607736ff00
[record]: https://github.com/uael/puns/blob/v0.3.0-beta.4/docs/checks-2026-11-21.txt
[chart]: https://raw.githubusercontent.com/uael/puns/v0.3.0-beta.4/docs/charts/checks.svg
