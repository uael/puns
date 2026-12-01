//! The frames of evaluation of a check in a `const`, as `rustc` counts them, against what the
//! validation counts (`puns::hook::frames`).
//!
//! Each constant of the crate `frames` (`frames/src/lib.rs`) checks data of a shape and a depth
//! after a number of frames of its own, its pad. The test builds that crate with pads, in a target
//! directory of its own, and reads which constants fail for the frames: from the pads that do not
//! fail, the most that each constant takes, so the frames of its check.
//!
//! This file is not built under Miri: it runs `cargo`.
#![cfg(not(miri))]

use std::{collections::BTreeMap, fmt::Write as _, path::PathBuf, process::Command};

use frames::{Array, Chain, Fields, Nest, Prefixed, Region, Ruled, Variants, Worst};
use puns::{Thin, hook::Frames};

/// The frames that Rust allows a `const` by default.
const LIMIT: usize = 128;

/// The frames of a constant of `frames` before its check: the constant, its function, and the
/// first call of its pad.
const OWN: usize = 3;

/// A constant of `frames`: its name, its shape, its depth, and its line in the source.
struct Case {
  name: String,
  shape: String,
  depth: usize,
  line: usize,
}

/// The constants of `frames`, in the order of their pads.
fn cases() -> Vec<Case> {
  let source = include_str!("../frames/src/lib.rs");
  let mut cases = vec![];
  for (i, line) in source.lines().enumerate() {
    let Some(rest) = line.strip_prefix("pub const ") else { continue };
    let (name, call) = rest.split_once(": () = ").expect("a constant of a check");
    let (shape, args) = call.split_once('(').expect("a call");
    let (case, depth) = args.trim_end_matches(");").split_once(", ").expect("two arguments");
    assert_eq!(case.parse::<usize>().unwrap(), cases.len(), "{name} is not in order");
    let depth = depth.parse().unwrap();
    cases.push(Case { name: name.into(), shape: shape.into(), depth, line: i + 1 });
  }
  cases
}

/// Builds `frames` with `pads` and returns which constants fail for the frames, by index.
fn failing(cases: &[Case], pads: &[usize]) -> Vec<bool> {
  let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let pads = pads.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
  let output = Command::new(cargo)
    .current_dir(&root)
    .args(["check", "--quiet", "--color", "never", "-p", "frames", "--message-format", "short"])
    .arg("--target-dir")
    .arg(root.join("target/frames"))
    .env("PUNS_FRAMES_PADS", &pads)
    .output()
    .expect("cargo runs");
  let stderr = String::from_utf8_lossy(&output.stderr);
  let lines = cases.iter().enumerate().map(|(i, case)| (case.line, i)).collect::<BTreeMap<_, _>>();
  let mut fails = vec![false; cases.len()];
  for message in stderr.lines() {
    if message.starts_with("error: could not compile") || !message.contains("error") {
      continue;
    }
    let at = message.split_once("frames/src/lib.rs:").and_then(|(_, rest)| {
      rest.split(':').next()?.parse::<usize>().ok().and_then(|line| lines.get(&line))
    });
    match at {
      Some(&i) if message.contains("stack frames") => fails[i] = true,
      _ => panic!("pads {pads}: {stderr}"),
    }
  }
  assert_eq!(output.status.success(), !fails.contains(&true), "pads {pads}: {stderr}");
  fails
}

/// What the validation counts for the pointee of each shape.
fn model(shape: &str) -> Frames {
  use puns::hook::frames;
  match shape {
    "nest" => frames::<[Nest]>(),
    "fields" => frames::<[Fields]>(),
    "variants" => frames::<[Variants]>(),
    "array" => frames::<[Array]>(),
    "prefixed" => frames::<Thin<[Prefixed], u8>>(),
    "ruled" => frames::<[Ruled]>(),
    "chain" => frames::<Chain>(),
    "region" => frames::<[Region]>(),
    "worst" => frames::<[Worst]>(),
    _ => panic!("no shape {shape}"),
  }
}

#[test]
fn the_frames_of_a_check_are_those_that_the_validation_counts() {
  let cases = cases();
  // Below the value at the top, each value in place takes `level` frames more than the one that
  // points at it, the value of the loop `looped`, and those after it none, since the loop checks
  // them one after another.
  let start = |frames: &Frames, depth: usize| match depth {
    _ if depth <= frames.nested => depth * frames.level,
    _ => frames.nested * frames.level + frames.looped,
  };
  // The frames that the validation counts of each check, from `from_head`, with the deepest calls
  // of the last value. It leaves out at most `RESERVED` less the frames of the caller.
  let counted = cases.iter().map(|case| {
    let frames = model(&case.shape);
    start(&frames, case.depth) + frames.deepest
  });
  let Frames { reserved, caller, .. } = model("nest");
  let extra = reserved - caller;
  // The most pads that do not fail, by bisection, from one below those of `extra` frames more
  // than counted, to one above those of none: either end is a check that takes other frames.
  let (mut low, mut high): (Vec<_>, Vec<_>) = counted
    .map(|counted| {
      let most = (LIMIT - OWN).checked_sub(counted + extra + 1).expect("the counts leave room");
      (most, most + extra + 2)
    })
    .unzip();
  let ends = low.iter().copied().zip(high.clone()).collect::<Vec<_>>();
  while low.iter().zip(&high).any(|(low, high)| low < high) {
    let pads =
      low.iter().zip(&high).map(|(low, high)| (low + high).div_ceil(2)).collect::<Vec<_>>();
    for (i, fails) in failing(&cases, &pads).into_iter().enumerate() {
      if low[i] < high[i] {
        if fails { high[i] = pads[i] - 1 } else { low[i] = pads[i] }
      }
    }
  }
  // The frames that each check takes, by shape and depth.
  let mut taken = BTreeMap::<&str, BTreeMap<usize, usize>>::new();
  let (mut table, mut wrong, mut most) = (String::new(), vec![], 0);
  for (i, case) in cases.iter().enumerate() {
    let frames = LIMIT - OWN - low[i];
    writeln!(table, "{} {frames}", case.name).unwrap();
    if low[i] == ends[i].0 || low[i] == ends[i].1 {
      wrong.push(format!("{}: not within the frames counted and {extra} more", case.name));
    }
    taken.entry(&case.shape).or_default().insert(case.depth, frames);
  }
  for (shape, taken) in &taken {
    let counts = model(shape);
    writeln!(table, "{shape}: {counts:?}").unwrap();
    for (&depth, &frames) in taken.range(2..) {
      let expected = taken[&1] + start(&counts, depth) - start(&counts, 1);
      if frames != expected {
        wrong.push(format!("{shape} at {depth}: {frames} frames, {expected} counted"));
      }
    }
    // What the check takes past what it counts, at the deepest depth, where the loop checks the
    // values.
    let (&depth, &frames) = taken.last_key_value().expect("a depth");
    if depth <= counts.nested {
      wrong.push(format!("{shape}: no depth past the {} values in place", counts.nested));
    }
    most = most.max(frames.saturating_sub(start(&counts, depth) + counts.deepest));
  }
  if most != extra {
    wrong.push(format!("at most {most} frames past those counted, {extra} reserved"));
  }
  assert!(wrong.is_empty(), "{}\n{table}", wrong.join("\n"));
}
