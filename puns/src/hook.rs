//! The verdicts of the analysis for the model check of `puns-model`, behind the `verdict` feature,
//! which only tests enable and which changes nothing else. Each function makes the checks of the
//! public function of its name, and returns `None` where that one does not compile. [`frames`]
//! gives the frames of a check in a `const` that the validation counts, which `tests/frames.rs`
//! compares with what `rustc` counts.

use crate::{
  Error, MESSAGE_LEN, Need, Plan, Pointee, Pun, Root, pun_unchecked,
  validate::{self, Input, validate},
};

/// Whether each of these functions compiles for a pun from `S` to `D`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "one for each function of the API")]
pub struct Verdict {
  /// Whether `pun` compiles.
  pub pun: bool,
  /// Whether `head` compiles.
  pub head: bool,
  /// Whether `try_pun` compiles.
  pub try_pun: bool,
  /// Whether `pun_ref` compiles.
  pub pun_ref: bool,
  /// Whether `head_ref` compiles.
  pub head_ref: bool,
  /// Whether `try_pun_ref` compiles.
  pub try_pun_ref: bool,
  /// Whether `pun_mut` compiles.
  pub pun_mut: bool,
  /// Whether `try_pun_mut` compiles.
  pub try_pun_mut: bool,
  why: ([u8; MESSAGE_LEN], usize),
}

impl Verdict {
  /// Returns the compile error of `try_pun_ref` cut to `MESSAGE_LEN` bytes, `""` if it compiles,
  /// or `"(not UTF-8)"` if the cut is not UTF-8.
  #[must_use]
  pub fn why(&self) -> &str {
    core::str::from_utf8(self.why.0.split_at(self.why.1).0).unwrap_or("(not UTF-8)")
  }

  /// Returns whether the compile error of `try_pun_ref` is that of an unspecified layout, which
  /// comes before the other faults of the relation. By design, this happens only without the
  /// `unstable` feature.
  #[must_use]
  pub fn unspecified(&self) -> bool {
    self.why().contains(crate::UNSPECIFIED)
  }
}

const fn ok<S: ?Sized + Pun, D: ?Sized + Pun>(need: Need) -> bool {
  Plan::<S, D>::check(need).is_none()
}

/// Returns the [`Verdict`] of a pun from `S` to `D`.
#[must_use]
pub const fn verdict<S: ?Sized + Pun, D: ?Sized + Pun>() -> Verdict {
  let mutable = Plan::<S, D>::MUTABLE && Plan::<S, D>::eager_mut().is_none();
  let why = match Plan::<S, D>::check(Need::TRY_REF) {
    None => ([0; MESSAGE_LEN], 0),
    Some(message) => (message.bytes, message.len),
  };
  Verdict {
    pun: ok::<S, D>(Need::VALUE),
    head: ok::<S, D>(Need::PART),
    try_pun: ok::<S, D>(Need::TRY),
    pun_ref: ok::<S, D>(Need::REF),
    head_ref: ok::<S, D>(Need::PART_REF),
    try_pun_ref: ok::<S, D>(Need::TRY_REF),
    pun_mut: ok::<S, D>(Need::REF) && mutable,
    try_pun_mut: ok::<S, D>(Need::TRY_REF) && mutable,
    why,
  }
}

/// Whether each function of a part compiles for a pun from `S` to `D`, apart from [`Verdict`] so
/// that tests of whole values do not run these analyses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "one for each function of the API")]
pub struct Parts {
  /// Whether `head` compiles.
  pub head: bool,
  /// Whether `head_ref` compiles.
  pub head_ref: bool,
  /// Whether `head_mut` compiles.
  pub head_mut: bool,
  /// Whether `tail` compiles.
  pub tail: bool,
  /// Whether `tail_ref` compiles.
  pub tail_ref: bool,
  /// Whether `tail_mut` compiles.
  pub tail_mut: bool,
}

/// Returns the [`Parts`] of a pun from `S` to `D`.
#[must_use]
pub const fn parts<S: ?Sized + Pun, D: ?Sized + Pun>() -> Parts {
  Parts {
    head: ok::<S, D>(Need::PART),
    head_ref: ok::<S, D>(Need::PART_REF),
    head_mut: Plan::<S, D>::check_head_mut().is_none(),
    tail: Plan::<S, D>::check_tail(Need::PART).is_none(),
    tail_ref: Plan::<S, D>::check_tail(Need::PART_REF).is_none(),
    tail_mut: Plan::<S, D>::check_tail_mut().is_none(),
  }
}

/// Acts as `try_pun`, if it compiles.
#[must_use]
pub const fn try_pun<S: Pun + Copy, D: Pun + Copy>(value: S) -> Option<Result<D, Error>> {
  if const { !verdict::<S, D>().try_pun } {
    return None;
  }
  // `D` holds no eager aim (`Plan::check`), so nothing is looked for in these bytes.
  let mut input = Input::new((&raw const value).cast(), size_of::<S>(), 0);
  // SAFETY: `verdict::<S, D>().try_pun` is `true`, so `check(Need::TRY)` is `None`, and the
  // analysis meets `Need::TRY`, as when `Plan::<S, D>::TRY` compiles. The rest is the proof of the
  // same call in `crate::try_pun`.
  let fault = unsafe { validate::<Plan<S, D>, Root, D>((&raw const value).cast(), &mut input) };
  if !fault.is_null() {
    return Some(Err(input.error(fault)));
  }
  // SAFETY: `validate` found no fault. The rest is the proof of the same call in `crate::try_pun`.
  Some(Ok(unsafe { pun_unchecked(value) }))
}

/// Acts as `pun`, if it compiles.
#[must_use]
pub const fn pun<S: Pun + Copy, D: Pun + Copy>(value: S) -> Option<D> {
  if const { !verdict::<S, D>().pun } {
    return None;
  }
  // SAFETY: `verdict::<S, D>().pun` is `true`, so `check(Need::VALUE)` is `None`, and the analysis
  // meets `Need::VALUE`, as when `Plan::<S, D>::BY_VALUE` compiles. The rest is the proof of the
  // same call in `crate::pun`.
  Some(unsafe { pun_unchecked(value) })
}

/// Acts as `head`, if it compiles.
#[must_use]
pub const fn head<S: Pun + Copy, D: Pun + Copy>(value: S) -> Option<D> {
  if const { !verdict::<S, D>().head } {
    return None;
  }
  // SAFETY: `verdict::<S, D>().head` is `true`, so `check(Need::PART)` is `None`, and the analysis
  // meets `Need::PART`, as when `Plan::<S, D>::HEAD` compiles. The rest is the proof of the same
  // call in `crate::head`.
  Some(unsafe { pun_unchecked(value) })
}

/// Acts as `tail`, if it compiles.
#[must_use]
pub const fn tail<S: Pun + Copy, D: Pun + Copy>(value: S) -> Option<D> {
  if const { !parts::<S, D>().tail } {
    return None;
  }
  let shift = const { Plan::<S, D>::TAIL_ANALYSIS.shift };
  // SAFETY: `parts::<S, D>().tail` is `true`, so `check_tail(Need::PART)` is `None`, and the
  // analysis of the last bytes meets `Need::PART`, as when `Plan::<S, D>::TAIL` compiles. The rest
  // is the proof of the same call in `crate::tail`.
  Some(unsafe { (&raw const value).cast::<u8>().add(shift).cast::<D>().read_unaligned() })
}

/// Acts as `tail_ref`, if it compiles.
#[must_use]
pub const fn tail_ref<S: ?Sized + Pun, D: ?Sized + Pun>(value: &S) -> Option<&D> {
  if const { !parts::<S, D>().tail_ref } {
    return None;
  }
  // SAFETY: `parts::<S, D>().tail_ref` is `true`, so `check_tail(Need::PART_REF)` is `None`, and
  // the analysis of the last bytes meets `Need::PART_REF`, as when `Plan::<S, D>::TAIL_REF`
  // compiles. The rest is the proof of the same call in `crate::tail_ref`.
  Some(unsafe { &*Plan::<S, D>::tail_cast(value) })
}

/// Acts as `try_pun_ref`, if it compiles.
#[must_use]
pub fn try_pun_ref<S: ?Sized + Pun, D: ?Sized + Pun>(value: &S) -> Option<Result<&D, Error>> {
  if const { !verdict::<S, D>().try_pun_ref } {
    return None;
  }
  // SAFETY: `verdict::<S, D>().try_pun_ref` is `true`, so `check(Need::TRY_REF)` is `None`, and the
  // analysis meets `Need::TRY_REF`, as when `Plan::<S, D>::TRY_REF` compiles. The rest is the proof
  // of the same call in `crate::try_pun_ref`.
  let target = unsafe { Plan::<S, D>::try_cast::<Plan<S, D>>(value, None) };
  // SAFETY: As in `crate::try_pun_ref`, for the `target` that `try_cast` returned.
  Some(target.map(|target| unsafe { &*target }))
}

/// Acts as `try_pun_mut`, if it compiles.
#[must_use]
pub fn try_pun_mut<S: ?Sized + Pun, D: ?Sized + Pun>(
  value: &mut S,
) -> Option<Result<&mut D, Error>> {
  if const { !verdict::<S, D>().try_pun_mut } {
    return None;
  }
  let source: *mut S = value;
  // SAFETY: `verdict::<S, D>().try_pun_mut` is `true`, so `check(Need::TRY_REF)` is `None` and
  // `Plan::MUTABLE` is `true`, which is the condition under which `Plan::<S, D>::TRY_MUT` compiles.
  // The rest is the proof of the same call in `crate::try_pun_mut`.
  let target = unsafe { Plan::<S, D>::try_cast::<Plan<S, D>>(source, None) };
  // SAFETY: As in `crate::try_pun_mut`, for the `target` that `try_cast` returned.
  Some(target.map(|target| unsafe { &mut *target.cast_mut() }))
}

/// Acts as `pun_ref`, if it compiles.
#[must_use]
pub const fn pun_ref<S: ?Sized + Pun, D: ?Sized + Pun>(value: &S) -> Option<&D> {
  if const { !verdict::<S, D>().pun_ref } {
    return None;
  }
  // SAFETY: `verdict::<S, D>().pun_ref` is `true`, so `check(Need::REF)` is `None`, and the
  // analysis meets `Need::REF`, as when `Plan::<S, D>::BY_REF` compiles. The rest is the proof of
  // the same call in `crate::pun_ref`.
  Some(unsafe { &*Plan::<S, D>::cast(value) })
}

/// Acts as `head_ref`, if it compiles.
#[must_use]
pub const fn head_ref<S: ?Sized + Pun, D: ?Sized + Pun>(value: &S) -> Option<&D> {
  if const { !verdict::<S, D>().head_ref } {
    return None;
  }
  // SAFETY: `verdict::<S, D>().head_ref` is `true`, so `check(Need::PART_REF)` is `None`, and the
  // analysis meets `Need::PART_REF`, as when `Plan::<S, D>::HEAD_REF` compiles. The rest is the
  // proof of the same call in `crate::head_ref`.
  Some(unsafe { &*Plan::<S, D>::cast(value) })
}

/// Acts as `head_mut`, if it compiles.
#[must_use]
pub const fn head_mut<S: ?Sized + Pun, D: ?Sized + Pun>(value: &mut S) -> Option<&mut D> {
  if const { !parts::<S, D>().head_mut } {
    return None;
  }
  let source: *mut S = value;
  // SAFETY: `parts::<S, D>().head_mut` is `true`, so `check_head_mut()` is `None`, which is the
  // condition under which `Plan::<S, D>::HEAD_MUT` compiles. The rest is the proof of the same call
  // in `crate::head_mut`.
  Some(unsafe { &mut *Plan::<S, D>::cast(source).cast_mut() })
}

/// Acts as `tail_mut`, if it compiles.
#[must_use]
pub const fn tail_mut<S: ?Sized + Pun, D: ?Sized + Pun>(value: &mut S) -> Option<&mut D> {
  if const { !parts::<S, D>().tail_mut } {
    return None;
  }
  let source: *mut S = value;
  // SAFETY: `parts::<S, D>().tail_mut` is `true`, so `check_tail_mut()` is `None`, which is the
  // condition under which `Plan::<S, D>::TAIL_MUT` compiles. The rest is the proof of the same call
  // in `crate::tail_mut`.
  Some(unsafe { &mut *Plan::<S, D>::tail_cast(source).cast_mut() })
}

/// Acts as `from_head`, if it compiles.
#[must_use]
pub const fn from_head<D: ?Sized + Pun>(bytes: &[u8]) -> Option<Result<(&D, &[u8]), Error>> {
  if const { !verdict::<[u8], D>().try_pun_ref } {
    return None;
  }
  // SAFETY: `bytes` is valid for reads of `bytes.len()` initialized bytes, which is what
  // `Plan::front` requires.
  let found =
    unsafe { Plan::<[u8], D>::front::<Plan<[u8], D>>(bytes.as_ptr(), bytes.len(), usize::MAX) };
  Some(match found {
    // SAFETY: `verdict::<[u8], D>().try_pun_ref` is `true`, so the analysis of bytes as a `D` meets
    // `Need::TRY_REF`, as when `Plan::<[u8], D>::TRY_REF` compiles. The rest is the proof of the
    // same call in `crate::from_head`.
    Ok((target, size)) => Ok((unsafe { &*target }, bytes.split_at(size).1)),
    Err(error) => Err(error),
  })
}

/// Acts as `from_tail`, if it compiles.
#[must_use]
pub const fn from_tail<D: ?Sized + Pun>(bytes: &[u8]) -> Option<Result<(&[u8], &D), Error>> {
  if const { Plan::<[u8], D>::check_from_tail().is_some() } {
    return None;
  }
  // SAFETY: `bytes` is valid for reads of `bytes.len()` initialized bytes. `check_from_tail()` is
  // `None`, and it refuses an unsized `D`. These are the requirements of `Plan::back`.
  Some(match unsafe { Plan::<[u8], D>::back(bytes.as_ptr(), bytes.len()) } {
    // SAFETY: `check_from_tail()` is `None`, which is the condition under which
    // `Plan::<[u8], D>::FROM_TAIL` compiles. The rest is the proof of the same call in
    // `crate::from_tail`.
    Ok((start, target)) => Ok((bytes.split_at(start).0, unsafe { &*target })),
    Err(error) => Err(error),
  })
}

/// The frames that the validation counts for a check in a `const` of a pointee that a loop can
/// take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frames {
  /// The frames from one value of the pointee to the next, in place.
  pub level: usize,
  /// The same, where the loop of its type checks the next.
  pub looped: usize,
  /// The frames of the deepest calls of the check of a value of the pointee.
  pub deepest: usize,
  /// The parts of the layouts of a value of the pointee.
  pub parts: usize,
  /// The values of the pointee that a check nests in place below one at the top, before the next
  /// waits for the loop of its type.
  pub nested: usize,
  /// The frames that the validation leaves out of the 128 of a `const` when it nests values.
  pub reserved: usize,
  /// Of those, the frames left to the caller of a check in a `const`.
  pub caller: usize,
}

/// Returns the [`Frames`] of a check in a `const` for the pointee `P`.
#[must_use]
pub const fn frames<P: ?Sized + Pointee>() -> Frames {
  validate::model::<P>()
}
