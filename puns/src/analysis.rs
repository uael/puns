//! The analysis of a pun: relations between two [`Layout`]s, computed at compile time.
//!
//! [`analyze`] compares the layouts of a source and a target part by part, as [The
//! analysis](crate::reference::how_puns_decides#the-analysis) says, walking both together as the
//! product of two automata. It gives the [`Fit`] of their
//! [extents](crate::reference::layouts#padding-and-extent) and a [`Relation`]: which values of the
//! source the target accepts, and which leaves a check tests. For a `&mut`, the reverse relation
//! tells whether what is written leaves a valid source ([`mutable`], [`mutable_part`]). The
//! trailing padding of an unsized target is outside its extent, so `Plan::try_cast` checks that the
//! source has room for it, and [`Layout::structure`] checks the size of an unsized struct against
//! `size_of_val_raw`.
//!
//! # Cost
//!
//! A [`Cursor`] walks a layout as runs, so a part without constraint is one step whatever its size.
//! Scalars are compared as sets of values, through boxes of bytes where they are misaligned or of
//! other byte orders ([`digit_box`]), so `NonZero<u16>` in little endian is known to be
//! `NonZero<u16>` in big endian, and `u32 >= 0x100` is known not to be. One period of two
//! repetitions is analyzed and the rest skipped ([`find_skip`]), which also makes two slice tails
//! terminate. So the cost grows with the fields, variants, ranges of values and automaton states of
//! the types, and a search that would grow with their size stops at a bound ([`PLACES`], [`KNOWN`],
//! [`CUT_ELEMENTS`], budgets of boxes and runs), as [Bounds of the
//! analysis](crate::reference::how_puns_decides#bounds-of-the-analysis) states.
//!
//! # Enums and unions
//!
//! Two enums are related variant by variant ([`relate_enums`]), where knowing both tags proves a
//! niche of the target that the source variant holds as padding. Another source is related with the
//! variants whose tags it may hold ([`relate_enum_from`]). A source enum is known by its tag and by
//! the bytes that each variant with values initializes. Unions follow
//! [Unions](crate::reference::layouts#unions) ([`relate_union_from`]). The marks cannot tell the
//! validation which fields to skip, so a union is one leaf, whose check tries its fields in order.
//!
//! # What a check reads
//!
//! A proven part is still checked where it [shares a
//! check](crate::reference::how_puns_decides#proven-checked-and-refused), where a source pattern
//! lies under something that is not one, which marks every leaf, and past the capacity of
//! [`Marks`]. So each proof records whether such a check would read a byte that may be
//! uninitialized in the source ([`Relation::unreadable`]), and a leaf both marked and unreadable is
//! refused ([`Relation::settle`]).
//!
//! # Uninitialized bytes
//!
//! A [`Spec::maybe_uninit`] scalar is padding wherever a source is read: in [`atom_relation`], in a
//! run of the target without constraints, in a pattern up to its end, and in [`Layout::segment`].
//! Two such scalars are never equal ([`Layout::equals`]), since one may be padding where the other
//! may not. Two layouts are equal only if they require and guarantee the same values, so
//! `V(#[pun(valid(0..=1))] u8)` is not `V(bool)`.
//!
//! # Shifted relations
//!
//! [`relate_at`] and [`analyze_tail`] relate layouts whose starts differ: the target of `tail`, or
//! the source of the reverse relation of `tail_mut`, starts at `shift = size(S) - size(D)`, and
//! both cursors count from the start of the source. Each step compares only what is at the same
//! offset, so nothing else changes: scalars cut by the shift become boxes, an enum is related only
//! with an enum at the same offset, and a period starts only at a target element, where the phase
//! does not matter. Messages subtract the shift.
//!
//! # Mutable parts
//!
//! [`mutable_part`] checks [Writes leave a valid
//! source](crate::reference::api#writes-leave-a-valid-source): the reverse relation over the
//! covered bytes is infallible, and nothing outside them depends on them ([`cut`]). It refuses a
//! struct with a rule that does not read the bytes, and an enum that the bytes cover in part even
//! if all its variants accept what is written, which the model check counts as imprecise, never
//! unsound.
//!
//! # Rules
//!
//! Each rule of a struct is a leaf, proven as [Why the pair
//! decides](crate::reference::how_puns_decides#why-the-pair-decides) states ([`proves_rule`]).
//! `Frame<Ipv4<Udp>>` proves the rules of `Frame<Ipv4>`, since the payload of `Ipv4` is a region of
//! its own bytes whatever its type. The step of a proven aim at the cursor is still taken where a
//! checked one follows it. A rule that reads the bytes of its struct reads its padding, so the same
//! tests decide both ([`Cursor::padding_is_read`]).
//!
//! # Unspecified layouts
//!
//! Without the `unstable` feature ([`STRICT`]), a node that is not `fixed`
//! ([`Stable`](crate::layout::Stable)) is *opaque* ([`Layout::is_opaque`]): one
//! [`RunKind::Opaque`] run, unless its size is the same in every layout, it has no rule, and its
//! bytes are all of any value or all padding. It is proven as [How a part with an unspecified
//! layout is proven](crate::reference::layouts#how-a-part-with-an-unspecified-layout-is-proven)
//! states ([`equal`], [`relate_fields`]). What is not proven there is refused
//! ([`Relation::unspecified`]). Whatever reads a relation reads that too, including the variants
//! of a view and an enum or a union checked as one leaf, so the marks are at places that every
//! layout shares. An opaque part also limits the rest:
//!
//! - A pun is refused where a check would read a byte that may hold another field
//!   ([`reads_moved`]).
//! - No rule is looked for in it ([`proves_rules`], [`covered`], [`same_elements`]).
//! - A `&mut` covers it whole, by the same type, or not at all ([`cut`]).
//! - A pun where either size is not the same in every layout compiles only between the same type
//!   ([`sizes_kept`]).
//! - The check of the pointee of an eager aim compiles only if no opaque part of it has something
//!   to check ([`Layout::checks_kept`]).
//! - [`zeroed`](crate::zeroed) refuses zeros that make a part, other than a struct or a tuple,
//!   whose representation Rust does not specify and `puns` does not assume (`Stable::specified`).

use crate::layout::{
  Dfa, Endian, Kind, Layout, Op, Rule, Spec, Tags, UNSTABLE, Uniform, Valid, max_value,
};

/// Whether a part with an unspecified layout is opaque, as it is without the `unstable` feature
/// ([Layout independence](crate::reference::layouts#layout-independence)).
const STRICT: bool = !UNSTABLE;

// -------------------------------------------------------------------------------------------------
// `Cursor`

/// The most frames of a [`Cursor`]: the part, and each array, slice and struct around it ([Bounds
/// of the analysis](crate::reference::how_puns_decides#bounds-of-the-analysis)).
const MAX_DEPTH: usize = 32;

#[derive(Copy, Clone)]
pub enum RunKind {
  /// Bytes that may be uninitialized.
  Pad,
  /// Initialized bytes of any value.
  Any,
  /// A constrained scalar.
  Atom(Spec),
  /// Bytes, up to the end, that an automaton accepts.
  Pattern(&'static Dfa),
  /// An opaque part, which exists only without the `unstable` feature.
  Opaque(&'static Layout),
}

impl RunKind {
  const fn may_be_uninit(&self) -> bool {
    match self {
      RunKind::Pad => true,
      RunKind::Atom(spec) => spec.may_be_uninit(),
      RunKind::Opaque(layout) => !layout.always_init(),
      RunKind::Any | RunKind::Pattern(_) => false,
    }
  }

  /// What a source is known to hold in this run: for an opaque run, what every layout of it has.
  const fn seen(self) -> Self {
    match self {
      RunKind::Opaque(layout) if layout.always_init() => RunKind::Any,
      RunKind::Opaque(_) => RunKind::Pad,
      kind => kind,
    }
  }
}

/// Consecutive bytes of the same kind, at `start..end` from the root of the layout.
#[derive(Copy, Clone)]
pub struct Run {
  kind: RunKind,
  /// The first byte, or, for padding or initialized bytes within a struct or an enum, the position
  /// that the cursor was asked for.
  start: usize,
  end: usize,
  /// The index of the leaf of an atom, a pattern or an opaque part, and 0 otherwise.
  leaf: usize,
}

/// A layout on the stack of a [`Cursor`], and where it is.
#[derive(Copy, Clone)]
struct Frame {
  layout: &'static Layout,
  /// The offset of the layout from the root.
  base: usize,
  leaf: usize,
  /// For a struct, the index of the first field that is not behind the cursor.
  field: usize,
}

impl Frame {
  /// One past the last byte, or `usize::MAX` if it has no end.
  const fn end(&self) -> usize {
    if self.layout.is_dynamic() { usize::MAX } else { self.base + self.layout.size }
  }
}

/// A repetition that a cursor is in, where `stride` bytes repeat until `end`.
#[derive(Copy, Clone)]
struct Repeat {
  stride: usize,
  /// One past the last byte of the repetition, or `usize::MAX` if it has no end.
  end: usize,
  /// Whether the repetition is a run of identical bytes rather than an array or a slice.
  run: bool,
  /// What tells an array or a slice from another, its depth in the stack of the cursor and its
  /// offset.
  id: (usize, usize),
}

/// A forward-only iterator over the runs of a layout.
#[derive(Copy, Clone)]
pub struct Cursor {
  stack: [Frame; MAX_DEPTH],
  depth: usize,
  /// Whether the layout is that of the target, where a byte that only some variants initialize must
  /// be initialized rather than maybe uninitialized.
  target: bool,
  checked: Checked,
  /// The tag that the source is known to hold, whatever its layout says, where a variant of the
  /// target is related to it.
  known: Known,
}

/// The most ranges that a [`Known`] holds. Past them, nothing is known.
const KNOWN: usize = 8;

/// The values that the source is known to hold at `start..end`, an integer of `endian` byte order,
/// as sorted ranges. Nothing is known if there are none.
#[derive(Copy, Clone)]
struct Known {
  start: usize,
  end: usize,
  endian: Endian,
  ranges: [(u128, u128); KNOWN],
  len: usize,
}

impl Known {
  const NONE: Self =
    Self { start: 0, end: 0, endian: Endian::Little, ranges: [(0, 0); KNOWN], len: 0 };

  /// Returns the values of both `a` and `b`, at `start..start + size`.
  ///
  /// Nothing is known if they take more than [`KNOWN`] ranges.
  const fn both(start: usize, size: usize, endian: Endian, a: &Tags, b: &Tags) -> Self {
    let mut known = Self { start, end: start + size, endian, ..Self::NONE };
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
      let ((lo_a, hi_a), (lo_b, hi_b)) = (a.get(i), b.get(j));
      let (lo, hi) = (if lo_a > lo_b { lo_a } else { lo_b }, if hi_a < hi_b { hi_a } else { hi_b });
      if lo <= hi {
        if known.len == KNOWN {
          return Self::NONE;
        }
        known.ranges[known.len] = (lo, hi);
        known.len += 1;
      }
      if hi_a < hi_b {
        i += 1;
      } else {
        j += 1;
      }
    }
    known
  }

  const fn covers(&self, pos: usize) -> bool {
    self.len > 0 && self.start <= pos && pos < self.end
  }

  const fn meets(&self, start: usize, end: usize) -> bool {
    self.len > 0 && self.start < end && start < self.end
  }

  /// Returns the values known of exactly `start..end`, read in `endian` byte order, if any.
  const fn of(&self, start: usize, end: usize, endian: Endian) -> Option<&[(u128, u128)]> {
    let same =
      self.start == start && self.end == end && (end - start == 1 || self.endian.equals(endian));
    if self.len > 0 && same { Some(self.ranges.split_at(self.len).0) } else { None }
  }

  /// Returns where the bytes from `pos` stop being all known or all unknown, at most `next`, since
  /// what is known holds of its own bytes only.
  const fn step(&self, pos: usize, next: usize) -> usize {
    if self.len == 0 || pos >= self.end {
      next
    } else if pos < self.start {
      min(next, self.start)
    } else {
      min(next, self.end)
    }
  }
}

/// Which rules of a target may be checked at run time.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Checked {
  /// None: the layout is the source of the reverse relation of a `&mut`.
  No,
  /// The rules that [`mark_rules`] marks, which the source does not prove.
  Marked,
  /// All of them. The target is a variant of an enum, which is checked as a whole.
  All,
}

impl Cursor {
  /// Returns a cursor over `root` at `base`. Positions count from the start of the source, wherever
  /// the target is in it.
  pub(crate) const fn new(
    root: &'static Layout,
    base: usize,
    target: bool,
    checked: Checked,
  ) -> Self {
    let frame = Frame { layout: root, base, leaf: 0, field: 0 };
    Self { stack: [frame; MAX_DEPTH], depth: 1, target, checked, known: Known::NONE }
  }

  /// Returns whether a checked rule that reads bytes, of a struct that holds the padding at the top
  /// of the stack, is not proven by `source`. The tests are those of [`mark_rules`], in order.
  const fn padding_is_read(&self, source: &'static Layout) -> bool {
    let (mut i, mut marked) = (0, matches!(self.checked, Checked::All));
    if matches!(self.checked, Checked::No) {
      return false;
    }
    while i < self.depth {
      let frame = &self.stack[i];
      if !marked && covered(source, frame.base, frame.layout) {
        // Nothing in it is checked.
        return false;
      }
      if let Kind::Array(..) | Kind::Slice(_) = frame.layout.kind
        && (marked || !same_elements(source, frame.base, frame.layout))
      {
        // The elements share their rules: proven all at once, or checked everywhere. (Where the
        // source has the same elements, what holds for one element holds for the one at the top.)
        marked = true;
      }
      let rules = frame.layout.rules();
      let mut r = 0;
      while r < rules.len() {
        if rules[r].reads_bytes() && (marked || !proves_rule(source, frame.base, frame.layout, r)) {
          return true;
        }
        r += 1;
      }
      i += 1;
    }
    false
  }

  /// Returns the enum that the last run is in, with its offset and its first leaf, unless it is
  /// opaque.
  const fn enumeration(&self) -> Option<(&'static Layout, usize, usize)> {
    let frame = &self.stack[self.depth - 1];
    match frame.layout.kind {
      Kind::Enum(_) if STRICT && !frame.layout.stable.fixed => None,
      Kind::Enum(_) => Some((frame.layout, frame.base, frame.leaf)),
      _ => None,
    }
  }

  /// Pushes `layout`, at `base`, whose first leaf is `leaf`.
  ///
  /// # Panics
  ///
  /// Panics if the stack already holds [`MAX_DEPTH`] layouts.
  const fn push(&mut self, layout: &'static Layout, base: usize, leaf: usize) {
    assert!(self.depth < MAX_DEPTH, "type is nested too deeply");
    self.stack[self.depth] = Frame { layout, base, leaf, field: 0 };
    self.depth += 1;
  }

  /// Returns the run at `pos`, which must not be less than the previous one.
  ///
  /// # Panics
  ///
  /// Panics if `pos` is past the end of the root layout, or past [`MAX_DEPTH`] levels.
  const fn run_at(&mut self, pos: usize) -> Run {
    loop {
      let frame = self.stack[self.depth - 1];
      let (layout, end) = (frame.layout, frame.end());
      if pos >= end {
        assert!(self.depth > 1, "internal error: analysis out of the bounds of a type");
        self.depth -= 1;
        continue;
      }
      // Not looked into.
      if layout.is_opaque() {
        return Run { kind: RunKind::Opaque(layout), start: frame.base, end, leaf: frame.leaf };
      }
      match layout.uniform {
        // A part with rules may hold an opaque one, which its own parts give.
        _ if STRICT && layout.has_rules && !layout.stable.deep => {}
        Uniform::Pad => return Run { kind: RunKind::Pad, start: frame.base, end, leaf: 0 },
        Uniform::Any => return Run { kind: RunKind::Any, start: frame.base, end, leaf: 0 },
        Uniform::No => {}
      }
      match layout.kind {
        Kind::Scalar(spec) => {
          return Run { kind: RunKind::Atom(spec), start: frame.base, end, leaf: frame.leaf };
        }
        Kind::Array(elem, _) | Kind::Slice(elem) => {
          let index = (pos - frame.base) / elem.size;
          self.push(elem, frame.base + index * elem.size, frame.leaf);
        }
        Kind::Pattern(dfa) => {
          return Run { kind: RunKind::Pattern(dfa), start: frame.base, end, leaf: frame.leaf };
        }
        Kind::Enum(variants) => {
          let Kind::Scalar(spec) = variants.tag.layout.kind else { panic!() };
          let (offset, tag) = (pos - frame.base, variants.tag.offset);
          if offset >= tag && offset < tag + spec.size {
            let kind = if spec.is_constrained() { RunKind::Atom(spec) } else { RunKind::Any };
            let (start, end) = (frame.base + tag, frame.base + tag + spec.size);
            return Run { kind, start, end, leaf: frame.leaf };
          }
          // What follows, for as long as it is known to be initialized or not.
          let checked = !matches!(self.checked, Checked::No);
          let (init, stop) = layout.segment(offset, !self.target, checked);
          let kind = if init { RunKind::Any } else { RunKind::Pad };
          return Run { kind, start: pos, end: frame.base + stop, leaf: 0 };
        }
        Kind::Struct(fields, _) => {
          // Skip the fields that end before `pos`.
          let mut i = frame.field;
          while i < fields.len() {
            let field = &fields[i];
            let dynamic = field.layout.is_dynamic();
            if dynamic || frame.base + field.offset + field.layout.size > pos {
              break;
            }
            i += 1;
          }
          self.stack[self.depth - 1].field = i;
          if i == fields.len() {
            // Trailing padding.
            return Run { kind: RunKind::Pad, start: pos, end, leaf: 0 };
          }
          let start = frame.base + fields[i].offset;
          if pos < start {
            // Padding between two fields.
            return Run { kind: RunKind::Pad, start: pos, end: start, leaf: 0 };
          }
          self.push(fields[i].layout, start, frame.leaf + fields[i].leaf);
        }
      }
    }
  }

  /// Writes to `out` the repetitions that the cursor is in at `pos`, outermost first, and returns
  /// their number. `run` is the run at `pos`, the last repetition, of stride 1, if it is padding or
  /// initialized bytes. With `aligned`, only those that `pos` starts an element of.
  const fn repeats(
    &self,
    pos: usize,
    run: &Run,
    aligned: bool,
    out: &mut [Repeat; MAX_DEPTH + 1],
  ) -> usize {
    let (mut len, mut i) = (0, 0);
    while i + 1 < self.depth {
      let frame = &self.stack[i];
      let (elem, end) = match frame.layout.kind {
        Kind::Array(elem, _) => (elem, frame.end()),
        Kind::Slice(elem) => (elem, usize::MAX),
        _ => {
          i += 1;
          continue;
        }
      };
      // The next frame is the element the cursor is in.
      if !aligned || self.stack[i + 1].base == pos {
        out[len] = Repeat { stride: elem.size, end, run: false, id: (i, frame.base) };
        len += 1;
      }
      i += 1;
    }
    if matches!(run.kind, RunKind::Pad | RunKind::Any) {
      out[len] = Repeat { stride: 1, end: run.end, run: true, id: (usize::MAX, 0) };
      len += 1;
    }
    len
  }
}

// -------------------------------------------------------------------------------------------------
// `Marks`

/// A set of leaves of a type, by index: the parts that a check may test, such as a constrained
/// scalar, an enum, or the rules of a struct.
#[derive(Copy, Clone)]
pub struct Marks {
  /// The leaves whose index is less than [`CAPACITY`](Self::CAPACITY), one bit each.
  bits: [u64; Self::CAPACITY / 64],
  /// Whether the leaves whose index is `CAPACITY` or more are in the set. They are all in it, or
  /// none is.
  overflow: bool,
}

impl Marks {
  const CAPACITY: usize = 1024;

  pub(crate) const NONE: Self = Self { bits: [0; Self::CAPACITY / 64], overflow: false };
  pub(crate) const ALL: Self = Self { bits: [!0; Self::CAPACITY / 64], overflow: true };

  const fn set(&mut self, leaf: usize) {
    if leaf < Self::CAPACITY {
      self.bits[leaf / 64] |= 1 << (leaf % 64);
    } else {
      self.overflow = true;
    }
  }

  pub(crate) const fn union(&self, other: &Self) -> Self {
    let (mut bits, mut i) = (self.bits, 0);
    while i < bits.len() {
      bits[i] |= other.bits[i];
      i += 1;
    }
    Self { bits, overflow: self.overflow || other.overflow }
  }

  const fn meets(&self, other: &Self) -> bool {
    let mut i = 0;
    while i < self.bits.len() {
      if self.bits[i] & other.bits[i] != 0 {
        return true;
      }
      i += 1;
    }
    self.overflow && other.overflow
  }

  pub(crate) const fn any(&self, first: usize, count: usize) -> bool {
    let (mut i, end) = (first, first + count);
    while i < end {
      if i >= Self::CAPACITY {
        return self.overflow;
      }
      if i % 64 == 0 && end - i >= 64 {
        if self.bits[i / 64] != 0 {
          return true;
        }
        i += 64;
      } else {
        if self.bits[i / 64] & (1 << (i % 64)) != 0 {
          return true;
        }
        i += 1;
      }
    }
    false
  }
}

// -------------------------------------------------------------------------------------------------
// `Relation`

/// How the values that a source may hold relate to the values that a target accepts.
///
/// Each offset is the first one found of its kind.
#[derive(Copy, Clone)]
pub struct Relation {
  /// The offset of a byte that the target requires to be initialized and that may be padding in
  /// the source.
  pub(crate) uninit: Option<usize>,
  /// The offset of a part of the target that no value of the source is valid for.
  pub(crate) disjoint: Option<usize>,
  /// The offset of a part of the target that some values of the source are not valid for.
  pub(crate) partial: Option<usize>,
  /// The leaves of the target that may receive an invalid value, which a check tests at run time.
  pub(crate) marks: Marks,
  /// The offset of a part of the target that is not proven in every layout, without the `unstable`
  /// feature ([`RunKind::Opaque`]). No check replaces it, so whatever reads a relation field by
  /// field must read it.
  pub(crate) unspecified: Option<usize>,
  /// The leaves whose check would read a byte that may be uninitialized in the source. An unproven
  /// one is refused at once (`uninit`), a proven one only if it is marked ([`Relation::settle`]).
  unreadable: Marks,
  /// The offset of the first such byte that was found, if any.
  unreadable_at: Option<usize>,
}

impl Relation {
  const NEW: Self = Self {
    uninit: None,
    disjoint: None,
    partial: None,
    marks: Marks::NONE,
    unspecified: None,
    unreadable: Marks::NONE,
    unreadable_at: None,
  };

  const fn unspecified(&mut self, pos: usize) {
    if self.unspecified.is_none() {
      self.unspecified = Some(pos);
    }
  }

  /// Marks `leaf`, at `pos`, to be checked at run time, and records `pos` as `partial` if it is the
  /// first.
  const fn mark(&mut self, leaf: usize, pos: usize) {
    self.marks.set(leaf);
    if self.partial.is_none() {
      self.partial = Some(pos);
    }
  }

  const fn uninit(&mut self, pos: usize) {
    if self.uninit.is_none() {
      self.uninit = Some(pos);
    }
  }

  /// Records that a check of any of the `count` leaves from `leaf` would read the byte at `pos`,
  /// which may be uninitialized in the source.
  const fn unreadable(&mut self, leaf: usize, count: usize, pos: usize) {
    let mut i = 0;
    while i < count {
      self.unreadable.set(leaf + i);
      // The leaves past the capacity of a set are all in it, or none is.
      if leaf + i >= Marks::CAPACITY {
        break;
      }
      i += 1;
    }
    if self.unreadable_at.is_none() {
      self.unreadable_at = Some(pos);
    }
  }

  /// Marks every aim of `target` that claims a pointee if one of them is marked, then records the
  /// first unreadable byte as `uninit` if a marked leaf must not be read. It is the last step of an
  /// analysis, since a leaf may be marked until then.
  ///
  /// The claims of one check keep its pointees apart, so a check makes all of them or none: the
  /// pointee of an aim that is proven could share its bytes with one that is checked. A proof looks
  /// for aims where they are, so it says nothing of their order where a layout has them in another
  /// one than its check ([`Layout::claims_in_place`]), unless both are the same type.
  const fn settle(&mut self, source: &Layout, target: &Layout) {
    if target.holds_eager_aims() {
      let mut claims = Marks::NONE;
      mark_claims(target, 0, &mut claims);
      let kept = source.claims_in_place() && target.claims_in_place() || same_type(source, target);
      if !kept || self.marks.meets(&claims) {
        self.marks = self.marks.union(&claims);
        if self.partial.is_none() {
          self.partial = Some(0);
        }
      }
    }
    if let Some(pos) = self.unreadable_at
      && self.marks.meets(&self.unreadable)
    {
      self.uninit(pos);
    }
  }

  /// Returns whether every value of the source is a valid value of the target, with nothing to
  /// check.
  pub(crate) const fn infallible(&self) -> bool {
    self.uninit.is_none()
      && self.disjoint.is_none()
      && self.partial.is_none()
      && self.unspecified.is_none()
  }
}

/// Relates the first `end` bytes of `a` and `b`, all of them if `end` is `usize::MAX`, with the
/// rules of `b` that `checked` allows checked, whose bytes must be initialized.
pub const fn relate(
  a: &'static Layout,
  b: &'static Layout,
  end: usize,
  checked: Checked,
) -> Relation {
  relate_at(a, 0, b, 0, 0, end, checked)
}

/// Relates the bytes `start..end` of `a`, at `base_a`, and of `b`, at `base_b`, with offsets from
/// the start of the outermost layout ([Shifted relations](crate::analysis#shifted-relations)).
/// `end` may be `usize::MAX`.
///
/// # Panics
///
/// Panics if `checked` is not [`Checked::No`] and `base_a` is not 0
/// ([`Cursor::padding_is_read`]).
pub const fn relate_at(
  a: &'static Layout,
  base_a: usize,
  b: &'static Layout,
  base_b: usize,
  start: usize,
  end: usize,
  checked: Checked,
) -> Relation {
  relate_with(a, base_a, b, base_b, start, end, checked, &Known::NONE)
}

/// Relates `a` and `b` as [`relate_at`] does, knowing what the source holds at some bytes. A
/// string that the target ends with at `end` is empty, so no source is valid if its automaton
/// rejects the empty string.
#[expect(clippy::too_many_arguments, reason = "the arguments of `relate_at`, and what is known")]
const fn relate_with(
  a: &'static Layout,
  base_a: usize,
  b: &'static Layout,
  base_b: usize,
  start: usize,
  end: usize,
  checked: Checked,
  known: &Known,
) -> Relation {
  assert!(base_a == 0 || matches!(checked, Checked::No), "internal error: shifted source");
  let mut relation = Relation::NEW;
  if !sizes_kept(a, b) {
    relation.unspecified(start);
    return relation;
  }
  // No value of a source that has values is a value of a target without values, whatever their
  // sizes. A source that holds a union none of whose fields has values may exist without being
  // made, as may such a target: it is refused only if the target cannot exist.
  if !b.is_inhabited() && (a.is_inhabited() || a.may_exist() && !b.may_exist()) {
    relation.disjoint = Some(start);
    return relation;
  }
  // Nor of a target with an element without values. `is_inhabited` goes through every sized part,
  // not the elements of a slice. Nothing is assumed of the source, which may hold a value even
  // where none can be made (a union none of whose fields has values).
  if let Some((elem, at)) = tail_slice(b, base_b)
    && elem.size > 0
    && !elem.is_inhabited()
    && (end == usize::MAX || end >= at + elem.size)
    && !matches!(tail_slice(a, base_a), Some((source, from)) if from == at && equal(source, elem))
  {
    relation.disjoint = Some(at);
    return relation;
  }
  let mut a = Cursor::new(a, base_a, false, Checked::No);
  let mut b = Cursor::new(b, base_b, true, checked);
  b.known = *known;
  relate_range(&mut a, &mut b, start, end, &mut relation);
  // The empty string at `end`. The root of a dynamic layout has no end, so the cursor reaches it.
  if end != usize::MAX
    && b.stack[0].layout.is_dynamic()
    && end == base_b + b.stack[0].layout.size
    && let Run { kind: RunKind::Pattern(dfa), leaf, .. } = b.run_at(end)
    && !dfa.accepts(1)
  {
    relation.mark(leaf, end);
    if relation.disjoint.is_none() {
      relation.disjoint = Some(end);
    }
  }
  relation
}

/// Returns the first byte in `start..end` that a marked check of `target`, at `base_b` with its
/// first leaf `leaf`, reads and that may move in `source`, at `base_a` ([`moves`]), counted as
/// [What a check may read](crate::reference::layouts#what-a-check-may-read) says. Under an array
/// whose elements the source does not match, every byte counts.
#[expect(clippy::too_many_arguments, reason = "two layouts where they are, the bytes, the tag")]
const fn reads_moved(
  source: &'static Layout,
  base_a: usize,
  target: &'static Layout,
  base_b: usize,
  leaf: usize,
  marks: &Marks,
  start: usize,
  end: usize,
  tag: Option<Tag>,
) -> Option<usize> {
  let (lo, hi) = (max(start, base_b), min(end, extent_end(target, base_b)));
  if lo >= hi || !marks.any(leaf, target.leaves) {
    return None;
  }
  match target.kind {
    Kind::Struct(fields, rules) => {
      // Its rules, its last leaves, read any of its bytes.
      let rules_read = marks.any(leaf + target.rule_leaf(0), rules.len());
      if rules_read && moves(source, base_a, lo, hi, tag) {
        return Some(lo);
      }
      let mut i = 0;
      while i < fields.len() {
        let (field, at) = (fields[i].layout, base_b + fields[i].offset);
        let leaf = leaf + fields[i].leaf;
        let found = reads_moved(source, base_a, field, at, leaf, marks, start, end, tag);
        if found.is_some() {
          return found;
        }
        i += 1;
      }
      None
    }
    // Its tag, then the fields of the variant that the tag selects. Where the source has an enum
    // whose tag is at the same place, these count only for the values of the source whose tag is
    // that variant's.
    Kind::Enum(layout) if !layout.union => {
      let Kind::Scalar(spec) = layout.tag.layout.kind else { panic!() };
      let at = base_b + layout.tag.offset;
      if moves(source, base_a, max(lo, at), min(hi, at + spec.size), tag) {
        return Some(max(lo, at));
      }
      // Every leaf of the variant: the check of an enum checks the whole of it.
      let mut i = 0;
      while i < layout.variants.len() {
        let variant = &layout.variants[i];
        i += 1;
        let tag = Some(Tag { at, size: spec.size, endian: spec.endian, tags: variant.tags() });
        let found =
          reads_moved(source, base_a, variant.layout, base_b, 0, &Marks::ALL, lo, hi, tag);
        if found.is_some() {
          return found;
        }
      }
      None
    }
    Kind::Array(elem, _) | Kind::Slice(elem)
      if elem.size > 0 && same_elements(source, base_b - base_a, target) =>
    {
      reads_moved(source, base_a, elem, base_b, leaf, marks, start, end, tag)
    }
    // A scalar, a union (each of its fields), a pattern, or every element of an array.
    _ => {
      if moves(source, base_a, lo, hi, tag) {
        Some(lo)
      } else {
        None
      }
    }
  }
}

/// A tag of an enum of a target, and the values of it for which a check reads further.
#[derive(Copy, Clone)]
struct Tag {
  /// The offset of the tag from the start of the outermost of the source and the target.
  at: usize,
  size: usize,
  endian: Endian,
  /// The values of the tag of the variant that the check reads.
  tags: Tags,
}

/// Returns whether a byte in `start..end` of `source`, at `base`, is in a part that is not
/// [`ordered`](crate::layout::Stable::ordered). Under an enum tag at the place of `tag`, only the
/// variants whose tags meet those of `tag` count. With the `unstable` feature, nothing moves.
const fn moves(source: &Layout, base: usize, start: usize, end: usize, tag: Option<Tag>) -> bool {
  let (lo, hi) = (max(start, base), min(end, extent_end(source, base)));
  if !STRICT || lo >= hi {
    return false;
  }
  if !source.stable.ordered {
    return true;
  }
  match source.kind {
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        if moves(fields[i].layout, base + fields[i].offset, lo, hi, tag) {
          return true;
        }
        i += 1;
      }
      false
    }
    Kind::Enum(layout) => {
      let Kind::Scalar(spec) = layout.tag.layout.kind else { panic!() };
      let only = match tag {
        Some(tag)
          if !layout.union
            && tag.at == base + layout.tag.offset
            && tag.size == spec.size
            && tag.endian.equals(spec.endian) =>
        {
          Some(tag.tags)
        }
        _ => None,
      };
      let mut i = 0;
      while i < layout.variants.len() {
        let variant = &layout.variants[i];
        i += 1;
        if let Some(tags) = only
          && !variant.tags().meets(&tags)
        {
          continue;
        }
        if moves(variant.layout, base, lo, hi, tag) {
          return true;
        }
      }
      false
    }
    // Every element is the same, so the first and the last element that the bytes overlap decide,
    // with one whole element between them.
    Kind::Array(elem, _) | Kind::Slice(elem) if elem.size > 0 => {
      let (first, last) = ((lo - base) / elem.size, (hi - 1 - base) / elem.size);
      if last - first >= 2 {
        let whole = base + (first + 1) * elem.size;
        return moves(elem, whole, whole, whole + elem.size, tag);
      }
      moves(elem, base + first * elem.size, lo, hi, tag)
        || moves(elem, base + last * elem.size, lo, hi, tag)
    }
    _ => false,
  }
}

/// Returns the element and the start of the slice that `layout`, at `base`, ends with, at any
/// depth of last fields. A string is not a slice.
const fn tail_slice(layout: &'static Layout, base: usize) -> Option<(&'static Layout, usize)> {
  match layout.kind {
    Kind::Slice(elem) => Some((elem, base)),
    Kind::Struct(fields, _) if layout.unsized_ && !fields.is_empty() => {
      let last = &fields[fields.len() - 1];
      tail_slice(last.layout, base + last.offset)
    }
    _ => None,
  }
}

/// Returns one past the last byte of `layout` at `base`, or `usize::MAX` if it is unsized.
const fn extent_end(layout: &Layout, base: usize) -> usize {
  if layout.unsized_ { usize::MAX } else { base + layout.size }
}

/// Returns whether the comparison of the sizes of `a` and `b` is the same in every layout that Rust
/// allows: both sizes are, `a` and `b` are the same type, or the `unstable` feature is on.
const fn sizes_kept(a: &'static Layout, b: &'static Layout) -> bool {
  !STRICT || (a.stable.size && b.stable.size) || same_type(a, b)
}

/// Returns whether `a` and `b` are the layouts of the same type: both their identities and their
/// layouts are equal.
const fn same_type(a: &Layout, b: &Layout) -> bool {
  a.id.equals(&b.id) && a.equals(b)
}

/// Returns whether `a` and `b` are equal as `rustc` chose them and, without the `unstable`
/// feature, their unspecified parts are of [one type](crate::reference::layouts#the-same-type).
const fn equal(a: &Layout, b: &Layout) -> bool {
  a.equals(b) && (!STRICT || alike(a, b))
}

/// Returns whether what Rust leaves to the compiler in `a` and `b`, two layouts equal as `rustc`
/// chose them, is of the same type.
const fn alike(a: &Layout, b: &Layout) -> bool {
  if a.stable.deep && b.stable.deep || a.is_any_bytes() && b.is_any_bytes() {
    return true;
  }
  if !a.stable.fixed || !b.stable.fixed {
    return a.id.equals(&b.id);
  }
  match (a.kind, b.kind) {
    (Kind::Array(a, _), Kind::Array(b, _)) | (Kind::Slice(a), Kind::Slice(b)) => alike(a, b),
    (Kind::Struct(a, _), Kind::Struct(b, _)) => {
      let mut i = 0;
      while i < a.len() && i < b.len() {
        if !alike(a[i].layout, b[i].layout) {
          return false;
        }
        i += 1;
      }
      true
    }
    (Kind::Enum(a), Kind::Enum(b)) => {
      let mut i = 0;
      while i < a.variants.len() && i < b.variants.len() {
        if !alike(a.variants[i].layout, b.variants[i].layout) {
          return false;
        }
        i += 1;
      }
      true
    }
    _ => true,
  }
}

/// Relates `a` and `b` over `pos..end` into `out`, and returns `true` if this settles all that
/// follows, which repeats forever or is a pattern to the end.
const fn relate_range(
  a: &mut Cursor,
  b: &mut Cursor,
  mut pos: usize,
  end: usize,
  out: &mut Relation,
) -> bool {
  while pos < end {
    let (run_a, run_b) = (a.run_at(pos), b.run_at(pos));
    // Patterns go on until the end.
    if let RunKind::Pattern(dfa) = run_b.kind {
      pattern_target(a, dfa, run_b.leaf, pos, end, out);
      return true;
    }
    if let RunKind::Pattern(_) = run_a.kind {
      // The bytes of a pattern are initialized: enough for a target without constraint.
      let free = matches!(run_b.kind, RunKind::Pad | RunKind::Any) && run_b.end >= end;
      if !free || b.enumeration().is_some() {
        // Otherwise nothing is proven, and everything is checked at run time.
        out.marks = Marks::ALL;
        if out.partial.is_none() {
          out.partial = Some(pos);
        }
        // A part whose layout Rust leaves to the compiler is recorded too, since a check would read
        // it where `rustc` put it.
        if !b.stack[0].layout.checks_kept() {
          out.unspecified(pos);
        }
      }
      return true;
    }
    match find_skip(a, b, pos, end, &run_a, &run_b) {
      Skip::No => {}
      Skip::To { period, next } => {
        relate_range(a, b, pos, pos + period, out);
        pos = next;
        continue;
      }
      Skip::Forever { period } => {
        relate_range(a, b, pos, pos + period, out);
        return true;
      }
    }
    // A part whose layout Rust leaves to the compiler (after the repetitions: an array of it is one
    // period).
    if let RunKind::Opaque(target) = run_b.kind {
      let stop = min(run_b.end, end);
      let whole = run_b.start == pos && run_b.end <= end;
      let same = matches!(run_a.kind, RunKind::Opaque(source) if same_type(source, target))
        && run_a.start == pos
        && whole;
      let fields = if same || !whole { (false, None) } else { relate_fields(a, b, target, pos) };
      let proven = same || fields.0;
      // Proven, but what a check of it would read may be uninitialized in the source.
      if same && !checkable(target) {
        out.unreadable(run_b.leaf, target.leaves, pos);
      } else if let (true, Some(at)) = fields {
        out.unreadable(run_b.leaf, target.leaves, at);
      } else if !proven
        && target.leaves > 0
        && let Some(at) = uninit_from(a, pos, stop, &b.known)
      {
        // Not proven, yet checked where a union that a later field proves tries it. The check reads
        // its fields where `rustc` put them, so any byte under it counts.
        out.unreadable(run_b.leaf, target.leaves, at);
      }
      if !proven {
        out.unspecified(pos);
      }
      pos = stop;
      continue;
    }
    // What an enum requires of its fields depends on its tag: it is proven as a whole, by an
    // enum, or not at all.
    if let Some((enum_b, base_b, leaf)) = b.enumeration() {
      if let Some((enum_a, base_a, _)) = a.enumeration()
        && base_a == pos
        && base_b == pos
        && relate_enums(enum_a, enum_b, pos, leaf, out)
      {
        pos += enum_b.size;
        continue;
      }
      // A union: one of its fields.
      if base_b == pos && pos + enum_b.size <= end && relate_union_from(a, enum_b, pos, leaf, out) {
        pos += enum_b.size;
        continue;
      }
      // From something else, variant by variant: the ones whose tags the source can hold there.
      if base_b == pos
        && pos + enum_b.size <= end
        && relate_enum_from(a, enum_b, pos, leaf, &b.known, out)
      {
        pos += enum_b.size;
        continue;
      }
      // Otherwise the enum is marked to be checked as a whole at run time, which cannot be done if
      // the check would read a part whose layout Rust leaves to the compiler, where `rustc` put it.
      out.mark(leaf, pos);
      if !enum_b.checks_kept() {
        out.unspecified(pos);
      }
    }
    let stop = min(run_b.end, end);
    match run_b.kind {
      // Padding that a rule reads accepts everything but padding.
      RunKind::Pad if b.padding_is_read(a.stack[0].layout) => {
        if run_a.kind.may_be_uninit() && !b.known.covers(pos) {
          out.uninit(pos);
        }
        pos = min(run_a.end, stop);
      }
      // Padding accepts everything.
      RunKind::Pad => pos = stop,
      // Unconstrained bytes accept everything but padding.
      RunKind::Any => {
        if run_a.kind.may_be_uninit() && !b.known.covers(pos) {
          out.uninit(pos);
          // An enum here is marked above, and its check may read the byte: a tag that accepts
          // every value, or a field of its variant. A constrained tag is recorded as an atom.
          if let Some((_, _, leaf)) = b.enumeration() {
            out.unreadable(leaf, 1, pos);
          }
        }
        pos = min(run_a.end, stop);
      }
      // Only some bytes of the scalar are related, and what the others hold is not known: `b` is
      // the source of a `&mut` that covers a part of it.
      RunKind::Atom(_) if run_b.start != pos || run_b.end > end => {
        out.mark(run_b.leaf, pos);
        pos = stop;
      }
      RunKind::Atom(spec) => {
        // The tag, whose values may be known.
        let relation = if let Some(known) = b.known.of(run_b.start, run_b.end, spec.endian) {
          let Valid::In(ranges) = spec.valid else { panic!("not an atom") };
          Some(relate_ranges(known, ranges))
        } else {
          let (pieces, len) = gather(a, run_b.start, run_b.end);
          atom_relation(&pieces, len, &spec)
        };
        match relation {
          // Nothing proves it, and its check would read what may be uninitialized.
          None => {
            out.uninit(pos);
            out.unreadable(run_b.leaf, 1, pos);
          }
          Some(Rel::Subset) => {}
          Some(rel) => {
            out.mark(run_b.leaf, pos);
            if matches!(rel, Rel::Disjoint) && out.disjoint.is_none() {
              out.disjoint = Some(pos);
            }
          }
        }
        pos = run_b.end;
      }
      RunKind::Pattern(_) | RunKind::Opaque(_) => unreachable!(),
    }
  }
  false
}

/// The most places at which [`relate_fields`] relates the fields of a struct, past which the
/// struct only proves itself.
const PLACES: usize = 1024;

/// Returns whether `a` proves the opaque struct or tuple `target`, of a size that Rust specifies,
/// at `pos` in every order of its fields, and the first byte that a check of a field would read
/// from padding.
///
/// A struct is valid if each field is ([A value whose fields are
/// valid](crate::reference::soundness#a-value-whose-fields-are-valid)), so proving each field at
/// each offset that it may have is exact: the multiples of its alignment, or, where no order needs
/// padding, of the greatest common divisor of the sizes. Some are in no order, such as the second
/// byte of a `(bool, [u8; 3])`, so more is required, never less. It fails for a rule, and past
/// [`PLACES`].
const fn relate_fields(
  a: &Cursor,
  b: &Cursor,
  target: &'static Layout,
  pos: usize,
) -> (bool, Option<usize>) {
  let Kind::Struct(fields, _) = target.kind else { return (false, None) };
  if !target.stable.size || target.has_rules {
    return (false, None);
  }
  // The greatest common divisor of the sizes.
  let (mut step, mut i) = (0, 0);
  while i < fields.len() {
    let field = fields[i].layout;
    if field.size > 0 {
      step = if step == 0 { field.size } else { gcd(step, field.size) };
    }
    i += 1;
  }
  let tiled = target.tiled();
  let (mut places, mut proven, mut unreadable, mut i) = (0, true, None, 0);
  while i < fields.len() {
    let field = fields[i].layout;
    i += 1;
    if field.size == 0 {
      continue;
    }
    let by = if tiled { step } else { min(field.align, target.align) };
    let mut offset = 0;
    while offset + field.size <= target.size {
      places += 1;
      if places > PLACES {
        return (false, None);
      }
      let start = pos + offset;
      let (mut from, mut to) = (*a, Cursor::new(field, start, true, b.checked));
      to.known = b.known;
      let mut relation = Relation::NEW;
      relate_range(&mut from, &mut to, start, start + field.size, &mut relation);
      proven &= relation.infallible();
      if unreadable.is_none() {
        unreadable = relation.unreadable_at;
      }
      offset += by;
    }
  }
  (proven, unreadable)
}

/// Relates the enums `a` and `b` at `pos` variant by variant: a variant of `a` is proven if all
/// its tags are of one variant of `b`, which it proves, and `b` is marked otherwise. Returns `true`
/// at once if they are [`equal`], and `false`, having done nothing, if either is a union, `a` is
/// smaller, or their tags differ in place, size or byte order.
const fn relate_enums(
  a: &'static Layout,
  b: &'static Layout,
  pos: usize,
  leaf: usize,
  out: &mut Relation,
) -> bool {
  if equal(a, b) {
    // Proven without reading anything. A check of it would read what the same type does not
    // promise to be initialized, such as the bytes of a union.
    if !checkable(b) {
      out.unreadable(leaf, 1, pos);
    }
    return true;
  }
  let (Kind::Enum(enum_a), Kind::Enum(enum_b)) = (a.kind, b.kind) else { panic!() };
  // A union is not told by a tag: one only proves the same union.
  if enum_a.union || enum_b.union {
    return false;
  }
  let (Kind::Scalar(tag_a), Kind::Scalar(tag_b)) = (enum_a.tag.layout.kind, enum_b.tag.layout.kind)
  else {
    panic!()
  };
  if a.size < b.size
    || enum_a.tag.offset != enum_b.tag.offset
    || tag_a.size != tag_b.size
    || !tag_a.endian.equals(tag_b.endian)
  {
    return false;
  }
  // Whether some variants of `a` are valid for `b`, and whether all are.
  let (mut some, mut all, mut i) = (false, true, 0);
  // A byte that the check of a variant would read, and that may be uninitialized in the source.
  let mut unreadable = None;
  let (tag, size) = (enum_b.tag.offset, tag_b.size);
  while i < enum_a.variants.len() {
    let from = &enum_a.variants[i];
    i += 1;
    // A variant that no value is, under any rule for unions.
    if !from.may_exist() {
      continue;
    }
    // Proven if all of its tags are of one variant of `b`, which it proves.
    let (tags, mut proven, mut j) = (from.tags(), false, 0);
    while j < enum_b.variants.len() {
      let to = &enum_b.variants[j];
      j += 1;
      if !tags.meets(&to.tags()) {
        continue;
      }
      // What the tag holds in `to`: the tags of both.
      let known = Known::both(tag, size, tag_b.endian, &tags, &to.tags());
      let mut relation = relate_with(from.layout, 0, to.layout, 0, 0, b.size, Checked::All, &known);
      mark_rules(from.layout, to.layout, 0, 0, &mut relation);
      unreadable_rules(from.layout, 0, to.layout, 0, 0, b.size, &known, &mut relation);
      if let Some(offset) = relation.uninit {
        out.uninit(pos + offset);
      }
      // The check of the enum would read it where `rustc` put it.
      if let Some(offset) = relation.unspecified {
        out.unspecified(pos + offset);
      }
      if let (None, Some(offset)) = (unreadable, relation.unreadable_at) {
        unreadable = Some(pos + offset);
      }
      some |= relation.disjoint.is_none();
      proven |= relation.infallible() && tags.within(&to.tags());
    }
    // Else some of its tags are not of `b`, or of several variants, or the fields of one are
    // not proven.
    all &= proven;
  }
  if !all {
    out.mark(leaf, pos);
  }
  // The check of the enum checks every part of the variant that the tag selects.
  if let Some(at) = unreadable {
    out.unreadable(leaf, 1, at);
  }
  if !some && out.disjoint.is_none() {
    out.disjoint = Some(pos);
  }
  true
}

/// Relates what the source `a` holds at `pos` with the enum `b`, which no source enum proved. Each
/// variant whose tags the source may hold ([`tag_values`]) is related knowing that its tag is one
/// of these, which proves its niche. `b` is marked unless each such tag is that of a proven variant
/// with values. A byte that such a variant requires initialized and that the source may leave
/// uninitialized is recorded, as is a tag that may be padding. Returns `false`, having done
/// nothing, if `b` is a union.
const fn relate_enum_from(
  a: &Cursor,
  b: &'static Layout,
  pos: usize,
  leaf: usize,
  known: &Known,
  out: &mut Relation,
) -> bool {
  let Kind::Enum(layout) = b.kind else { panic!() };
  let Kind::Scalar(tag) = layout.tag.layout.kind else { panic!() };
  if layout.union {
    return false;
  }
  let start = pos + layout.tag.offset;
  // What the source holds at the tag.
  let Some(values) = tag_values(a, start, &tag, known) else {
    // Padding where the tag is: nothing is ever this enum, and its check would read the tag.
    out.uninit(start);
    out.unreadable(leaf, 1, start);
    return true;
  };
  let (mut some, mut all, mut i) = (false, true, 0);
  // A byte that the check of a variant would read, and that may be uninitialized in the source.
  let mut unreadable = None;
  let (source, base) = (a.stack[0].layout, a.stack[0].base);
  while i < layout.variants.len() {
    let variant = &layout.variants[i];
    i += 1;
    if !variant.is_present() || !values.meets(&variant.tags()) {
      continue;
    }
    let known = Known::both(start, tag.size, tag.endian, &values, &variant.tags());
    let mut relation = Relation::NEW;
    let (mut from, mut to) = (*a, Cursor::new(variant.layout, pos, true, Checked::All));
    to.known = known;
    relate_range(&mut from, &mut to, pos, pos + b.size, &mut relation);
    mark_rules(source, variant.layout, pos, 0, &mut relation);
    unreadable_rules(source, base, variant.layout, pos, 0, pos + b.size, &known, &mut relation);
    if let Some(offset) = relation.uninit {
      out.uninit(offset);
    }
    if let Some(offset) = relation.unspecified {
      out.unspecified(offset);
    }
    if unreadable.is_none() {
      unreadable = relation.unreadable_at;
    }
    some |= relation.disjoint.is_none();
    all &= relation.infallible();
  }
  if !all || !all_tags(&values, layout.variants) {
    out.mark(leaf, pos);
  }
  // The check of the enum checks every part of the variant that the tag selects.
  if let Some(at) = unreadable {
    out.unreadable(leaf, 1, at);
  }
  if !some && out.disjoint.is_none() {
    out.disjoint = Some(pos);
  }
  true
}

/// Relates what the source `a` holds at `pos` with the union `b`, which the same union did not
/// prove: by one field, or else checked up to the first field that holds no requirement
/// ([`Layout::holds_requirement`]). Returns `false`, having done nothing, if `b` is not a union.
const fn relate_union_from(
  a: &Cursor,
  b: &'static Layout,
  pos: usize,
  leaf: usize,
  out: &mut Relation,
) -> bool {
  let Kind::Enum(layout) = b.kind else { panic!() };
  if !layout.union {
    return false;
  }
  let (mut proven, mut some, mut uninit, mut i) = (false, false, None, 0);
  let mut unspecified = None;
  // A byte that a check of the union would read, and that may be uninitialized in the source. The
  // check tries the fields in order, and stops at the first that the bytes are, so it reads no
  // field after the first that the source proves whatever safe code writes, one that holds no
  // requirement ([`Layout::holds_requirement`]). A field proven through a requirement fails its
  // check where a value breaks it, and the next field is tried. This is less than what a field
  // requires to be initialized: a byte of any value must be initialized, and only a rule that
  // loads it reads it.
  let mut unreadable = None;
  // Whether such a field is found, after which no field is tried.
  let mut settled = false;
  let (source, base) = (a.stack[0].layout, a.stack[0].base);
  while i < layout.variants.len() {
    let field = &layout.variants[i];
    i += 1;
    if !field.is_present() {
      continue;
    }
    let mut relation = Relation::NEW;
    let (mut from, mut to) = (*a, Cursor::new(field.layout, pos, true, Checked::All));
    relate_range(&mut from, &mut to, pos, pos + b.size, &mut relation);
    mark_rules(source, field.layout, pos, 0, &mut relation);
    unreadable_rules(source, base, field.layout, pos, 0, pos + b.size, &Known::NONE, &mut relation);
    if unspecified.is_none() {
      unspecified = relation.unspecified;
    }
    if !settled && unreadable.is_none() {
      unreadable = relation.unreadable_at;
    }
    if relation.uninit.is_none() {
      proven |= relation.infallible();
      settled |= relation.infallible() && !field.layout.holds_requirement();
      some |= relation.disjoint.is_none();
    } else if uninit.is_none() {
      // Its check would read padding: it cannot be checked.
      uninit = relation.uninit;
    }
  }
  // A check would try the fields before the one that settles the union, and that one, or every
  // field if none does.
  if let Some(at) = unreadable {
    out.unreadable(leaf, 1, at);
  }
  if proven {
    return true;
  }
  // Checked field by field, each where `rustc` put what it holds.
  if let Some(offset) = unspecified {
    out.unspecified(offset);
  }
  if let Some(offset) = uninit {
    out.uninit(offset);
  } else {
    out.mark(leaf, pos);
    if !some && out.disjoint.is_none() {
      out.disjoint = Some(pos);
    }
  }
  true
}

/// Returns the values that the source `a` may hold at `start`, where a target has the scalar
/// `tag`, in its byte order: the values `known` there, of an enum that holds this one in a niche,
/// as one range; else what a source scalar of the same size and byte order holds; else any value.
///
/// # Errors
///
/// Returns `None` if some of these bytes may be uninitialized.
const fn tag_values(a: &Cursor, start: usize, tag: &Spec, known: &Known) -> Option<Tags> {
  if let Some(ranges) = known.of(start, start + tag.size, tag.endian) {
    // Their hull, which holds them.
    return Some(Tags::range(ranges[0].0, ranges[ranges.len() - 1].1));
  }
  let mut from = *a;
  let (pieces, len) = gather(&mut from, start, start + tag.size);
  let mut i = 0;
  while i < len {
    if pieces[i].kind.may_be_uninit() {
      return None;
    }
    i += 1;
  }
  if len == 1
    && let RunKind::Atom(Spec { size, endian, known: Valid::In(ranges), .. }) = pieces[0].kind
    && pieces[0].skip == 0
    && size == tag.size
    && (size == 1 || endian.equals(tag.endian))
  {
    return Some(Tags::of(ranges));
  }
  Some(Tags::range(0, max_value(tag.size)))
}

/// Returns whether every value of `values` is a tag of one of `variants` that has values.
const fn all_tags(values: &Tags, variants: &[crate::layout::Variant]) -> bool {
  let mut r = 0;
  while r < values.len() {
    let (mut next, hi) = values.get(r);
    r += 1;
    loop {
      // The range of the tags of a variant that holds `next`, if any.
      let (mut found, mut i) = (None, 0);
      while i < variants.len() && found.is_none() {
        let tags = variants[i].tags();
        let mut j = 0;
        while variants[i].is_present() && j < tags.len() {
          let (lo, up) = tags.get(j);
          if lo <= next && next <= up {
            found = Some(up);
          }
          j += 1;
        }
        i += 1;
      }
      match found {
        None => return false,
        Some(up) if up >= hi => break,
        Some(up) => next = up + 1,
      }
    }
  }
  true
}

const NO: Repeat = Repeat { stride: 0, end: 0, run: false, id: (0, 0) };

/// What the analysis may skip of repeated bytes.
enum Skip {
  No,
  /// What happens for the next `period` bytes repeats until `next`.
  To {
    period: usize,
    next: usize,
  },
  /// What happens for the next `period` bytes repeats forever.
  Forever {
    period: usize,
  },
}

/// Returns a period of both layouts at `pos`, if there is one.
///
/// `b` must be at the start of an element, and a period must not cut a run, an enum or a union of
/// `b`. `a` need only be inside a repetition, since what lies under a run of `b` a period later is
/// the same. A period is taken if it repeats forever or at least twice before `end`, the outermost
/// first, and never over a known tag ([`Cursor::known`]), which the next bytes may not hold.
const fn find_skip(
  a: &Cursor,
  b: &Cursor,
  pos: usize,
  end: usize,
  run_a: &Run,
  run_b: &Run,
) -> Skip {
  let (mut repeats_a, mut repeats_b) = ([NO; MAX_DEPTH + 1], [NO; MAX_DEPTH + 1]);
  let mut len_b = b.repeats(pos, run_b, true, &mut repeats_b);
  // A run of an enum, the last repetition.
  if len_b > 0 && repeats_b[len_b - 1].run && b.enumeration().is_some() {
    len_b -= 1;
  }
  if len_b == 0 {
    return Skip::No;
  }
  let len_a = a.repeats(pos, run_a, false, &mut repeats_a);
  // Outermost repetitions first: they skip the most.
  let mut i = 0;
  while i < len_b {
    let mut j = 0;
    while j < len_a {
      let (ra, rb) = (repeats_a[j], repeats_b[i]);
      j += 1;
      // Two runs are stepped over at once by `relate_range`.
      if ra.run && rb.run {
        continue;
      }
      let Some(period) = lcm(ra.stride, rb.stride) else { continue };
      if b.known.meets(pos, pos.saturating_add(period)) {
        continue;
      }
      let until = min(min(ra.end, rb.end), end);
      if until == usize::MAX {
        return Skip::Forever { period };
      }
      let count = (until - pos) / period;
      if count >= 2 {
        return Skip::To { period, next: pos + count * period };
      }
    }
    i += 1;
  }
  Skip::No
}

const fn max(a: usize, b: usize) -> usize {
  if a > b { a } else { b }
}

const fn min(a: usize, b: usize) -> usize {
  if a < b { a } else { b }
}

/// Returns the greatest common divisor of `a` and `b`, or the other if one is 0.
const fn gcd(a: usize, b: usize) -> usize {
  if b == 0 { a } else { gcd(b, a % b) }
}

/// Returns the least common multiple of `a` and `b`, or `None` if it overflows.
///
/// # Panics
///
/// Panics if both `a` and `b` are 0.
const fn lcm(a: usize, b: usize) -> Option<usize> {
  (a / gcd(a, b)).checked_mul(b)
}

// -------------------------------------------------------------------------------------------------
// Relation of what lies under a constrained scalar with that scalar

/// The relation of a set of values `A` with a set of values `B`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Rel {
  /// `A ⊆ B`.
  Subset,
  /// `A` meets `B`, and is not a subset of it.
  Overlap,
  /// `A ∩ B = ∅`.
  Disjoint,
}

/// What the source `a` has under some bytes of a scalar of the target `b`.
#[derive(Copy, Clone)]
struct Piece {
  kind: RunKind,
  /// The first byte, as an offset in the scalar of `b`.
  from: usize,
  /// One past the last byte, as an offset in the scalar of `b`.
  to: usize,
  /// For an atom of `a`, the offset in that atom of its first byte under the scalar of `b`.
  skip: usize,
}

/// Returns the pieces of what `a` has over `start..end`, an opaque part as what every layout of it
/// has ([`RunKind::seen`]).
///
/// # Panics
///
/// Panics past 16 pieces, which a scalar of at most 16 bytes never has.
const fn gather(a: &mut Cursor, start: usize, end: usize) -> ([Piece; 16], usize) {
  let mut pieces = [Piece { kind: RunKind::Any, from: 0, to: 0, skip: 0 }; 16];
  let (mut len, mut pos) = (0, start);
  while pos < end {
    let mut run = a.run_at(pos);
    run.kind = run.kind.seen();
    let to = min(run.end, end);
    let skip = if matches!(run.kind, RunKind::Atom(_)) { pos - run.start } else { 0 };
    pieces[len] = Piece { kind: run.kind, from: pos - start, to: to - start, skip };
    (len, pos) = (len + 1, to);
  }
  (pieces, len)
}

/// Returns the relation of the values that the first `len` `pieces` may hold with those that
/// `spec` accepts. It is exact whatever the alignments and byte orders, but [`Rel::Overlap`] past
/// a budget that is not reached in practice. A `valid(..)` restriction only proves a restriction of
/// the same kind.
///
/// # Errors
///
/// Returns `None` if a piece may be uninitialized.
const fn atom_relation(pieces: &[Piece; 16], len: usize, spec: &Spec) -> Option<Rel> {
  let ranges = match spec.valid {
    Valid::In(ranges) => ranges,
    Valid::Any | Valid::Uninit => panic!("not an atom"),
  };
  // What is known of the pieces: a restriction that the type system does not enforce only
  // proves a restriction of the same kind.
  let (mut known, soft) = (*pieces, spec.is_soft());
  let (mut i, mut all_any) = (0, true);
  while i < len {
    match known[i].kind {
      RunKind::Pad | RunKind::Opaque(_) => return None,
      // Whatever a pattern accepts is initialized, and that is all that is made of it here.
      RunKind::Any | RunKind::Pattern(_) => {}
      // Required to be some values, but a source may hold anything there, padding included.
      RunKind::Atom(from) if from.may_be_uninit() => return None,
      RunKind::Atom(from) => match if soft { from.valid } else { from.known } {
        valid @ Valid::In(_) => {
          known[i].kind = RunKind::Atom(Spec { valid, ..from });
          all_any = false;
        }
        _ => known[i].kind = RunKind::Any,
      },
    }
    i += 1;
  }
  let pieces = &known;
  // The scalar is not full, and everything may come.
  if all_any {
    return Some(Rel::Overlap);
  }
  // The usual case: a scalar over a scalar of the same size and byte order.
  if len == 1
    && let RunKind::Atom(Spec { size, endian, valid: Valid::In(from), .. }) = pieces[0].kind
    && pieces[0].skip == 0
    && size == spec.size
    && (size == 1 || endian.equals(spec.endian))
  {
    return Some(relate_ranges(from, ranges));
  }
  // The general case.
  let mut boxes =
    Boxes { pieces, len, spec, ranges, escapes: false, meets: false, budget: 1 << 14 };
  boxes.explore(0, &mut [0; 16], &mut [0xff; 16]);
  Some(match (boxes.escapes, boxes.meets) {
    (false, _) => Rel::Subset,
    (true, false) => Rel::Disjoint,
    (true, true) => Rel::Overlap,
  })
}

/// Returns the relation of two sorted lists of disjoint and non-adjacent ranges.
pub const fn relate_ranges(a: &[(u128, u128)], b: &[(u128, u128)]) -> Rel {
  let (mut subset, mut meets, mut i) = (true, false, 0);
  while i < a.len() {
    let ((lo, hi), mut inside, mut j) = (a[i], false, 0);
    while j < b.len() {
      meets |= lo <= b[j].1 && b[j].0 <= hi;
      // The ranges of `b` are not adjacent: a range of `a` is in `b` if it is in one range of it.
      inside |= b[j].0 <= lo && hi <= b[j].1;
      j += 1;
    }
    subset &= inside;
    i += 1;
  }
  match (subset, meets) {
    (true, _) => Rel::Subset,
    (false, true) => Rel::Overlap,
    (false, false) => Rel::Disjoint,
  }
}

/// The values that the pieces may hold, as boxes, related to the values of a scalar. A box is a
/// range for each byte, whatever the byte order, and a range of integers splits into at most
/// `2 * size - 1` of them ([`digit_box`], [`box_meets`]).
struct Boxes<'a> {
  pieces: &'a [Piece; 16],
  len: usize,
  spec: &'a Spec,
  ranges: &'a [(u128, u128)],
  /// Whether some values of the pieces are not valid for the scalar.
  escapes: bool,
  /// Whether some values of the pieces are valid for the scalar.
  meets: bool,
  /// The number of boxes left to check. Past it, both `escapes` and `meets` are set.
  budget: usize,
}

impl Boxes<'_> {
  /// Checks each box of the pieces from the `index`th on, after the box `lo..=hi` of the pieces
  /// before, a range for each byte in memory order, until both `escapes` and `meets` are set.
  const fn explore(&mut self, index: usize, lo: &mut [u8; 16], hi: &mut [u8; 16]) {
    if self.escapes && self.meets {
      return;
    }
    if index == self.len {
      return self.check(lo, hi);
    }
    let piece = self.pieces[index];
    let RunKind::Atom(Spec { size, endian, valid: Valid::In(ranges), .. }) = piece.kind else {
      // Unconstrained bytes.
      let mut i = piece.from;
      while i < piece.to {
        (lo[i], hi[i]) = (0, 0xff);
        i += 1;
      }
      return self.explore(index + 1, lo, hi);
    };
    let mut r = 0;
    while r < ranges.len() {
      let (mut t, count) = (0, box_count(ranges[r].0, ranges[r].1, size));
      while t < count {
        if let Some((digits_lo, digits_hi)) = digit_box(ranges[r].0, ranges[r].1, size, t) {
          // Project the box on the bytes of the piece.
          let mut i = piece.from;
          while i < piece.to {
            let byte = piece.skip + (i - piece.from);
            let digit = if endian.is_little() { size - 1 - byte } else { byte };
            (lo[i], hi[i]) = (digits_lo[digit], digits_hi[digit]);
            i += 1;
          }
          self.explore(index + 1, lo, hi);
        }
        t += 1;
      }
      r += 1;
    }
  }

  const fn check(&mut self, lo: &[u8; 16], hi: &[u8; 16]) {
    if self.budget == 0 {
      (self.escapes, self.meets) = (true, true);
      return;
    }
    self.budget -= 1;
    // Most significant digit of the scalar first.
    let (size, little) = (self.spec.size, self.spec.endian.is_little());
    let (mut digits_lo, mut digits_hi, mut i) = ([0; 16], [0; 16], 0);
    while i < size {
      let byte = if little { size - 1 - i } else { i };
      (digits_lo[i], digits_hi[i]) = (lo[byte], hi[byte]);
      i += 1;
    }
    // `gap` is the first value after the previous range.
    let (mut i, mut gap) = (0, Some(0));
    while i < self.ranges.len() {
      let (start, end) = self.ranges[i];
      self.meets = self.meets || box_meets(&digits_lo, &digits_hi, size, start, end);
      if let Some(gap) = gap
        && gap < start
      {
        self.escapes = self.escapes || box_meets(&digits_lo, &digits_hi, size, gap, start - 1);
      }
      gap = if end < max_value(size) { Some(end + 1) } else { None };
      i += 1;
    }
    if let Some(gap) = gap {
      self.escapes = self.escapes || box_meets(&digits_lo, &digits_hi, size, gap, max_value(size));
    }
  }
}

/// Returns the `index`th digit, in base 256 and most significant first, of a number of `size`
/// digits.
const fn digit(value: u128, size: usize, index: usize) -> u8 {
  (value >> (8 * (size - 1 - index))) as u8
}

/// Returns the index of the first digit that differs between `lo` and `hi`, or `size` if none
/// does.
const fn first_difference(lo: u128, hi: u128, size: usize) -> usize {
  let mut i = 0;
  while i < size && digit(lo, size, i) == digit(hi, size, i) {
    i += 1;
  }
  i
}

const fn box_count(lo: u128, hi: u128, size: usize) -> usize {
  let p = first_difference(lo, hi, size);
  if p + 1 >= size { 1 } else { 1 + 2 * (size - 1 - p) }
}

/// Returns the `index`th box of the split of `lo..=hi`, or `None` if it is empty.
///
/// A box is a range for each digit, most significant first. With `p` the first digit where `lo`
/// and `hi` differ, the boxes are: the numbers whose digit `p` is strictly between theirs; for each
/// digit `q > p`, those that start as `lo` up to `q` and are greater there; the same below `hi`;
/// and `lo` and `hi`, in the boxes of the last digit.
const fn digit_box(lo: u128, hi: u128, size: usize, index: usize) -> Option<([u8; 16], [u8; 16])> {
  let p = first_difference(lo, hi, size);
  let (mut box_lo, mut box_hi) = ([0; 16], [0xff; 16]);
  // The digits before `q` are those of `prefix`, the digits after are free.
  let (prefix, q, range);
  if p + 1 >= size {
    // `lo..=hi` is a box: only the last digit differs, if any.
    (prefix, q) = (lo, size - 1);
    range = (digit(lo, size, q), digit(hi, size, q));
  } else if index == 0 {
    (prefix, q) = (lo, p);
    if digit(hi, size, p) - digit(lo, size, p) < 2 {
      return None;
    }
    range = (digit(lo, size, p) + 1, digit(hi, size, p) - 1);
  } else if index <= size - 1 - p {
    (prefix, q) = (lo, p + index);
    let digit = digit(lo, size, q);
    if q == size - 1 {
      range = (digit, 0xff);
    } else if digit == 0xff {
      return None;
    } else {
      range = (digit + 1, 0xff);
    }
  } else {
    (prefix, q) = (hi, p + index - (size - 1 - p));
    let digit = digit(hi, size, q);
    if q == size - 1 {
      range = (0, digit);
    } else if digit == 0 {
      return None;
    } else {
      range = (0, digit - 1);
    }
  }
  let mut i = 0;
  while i < q {
    (box_lo[i], box_hi[i]) = (digit(prefix, size, i), digit(prefix, size, i));
    i += 1;
  }
  (box_lo[q], box_hi[q]) = range;
  Some((box_lo, box_hi))
}

/// Returns whether a number of `start..=end` is in the box `lo..=hi`, a range for each digit,
/// most significant first.
const fn box_meets(lo: &[u8; 16], hi: &[u8; 16], size: usize, start: u128, end: u128) -> bool {
  // Look for the least number of the box that is not less than `start`: it starts like `start`
  // for as long as the box allows it.
  let mut i = 0;
  while i < size && lo[i] <= digit(start, size, i) && digit(start, size, i) <= hi[i] {
    i += 1;
  }
  // Whether the digit at `i` is raised. If it is not, it is the least digit of the box, as are the
  // digits after it.

  let bump = if i == size {
    // `start` is in the box.
    return true;
  } else if digit(start, size, i) < lo[i] {
    // Any digit of the box is greater there.
    false
  } else {
    // Any digit of the box is lesser there: a previous digit has to be greater than in `start`.
    loop {
      if i == 0 {
        return false;
      }
      i -= 1;
      if digit(start, size, i) < hi[i] {
        break;
      }
    }
    true
  };
  let (mut least, mut k) = (0u128, 0);
  while k < size {
    let digit = match () {
      () if k < i => digit(start, size, k),
      () if k == i && bump => digit(start, size, k) + 1,
      () => lo[k],
    };
    least = (least << 8) | digit as u128;
    k += 1;
  }
  least <= end
}

// -------------------------------------------------------------------------------------------------
// Patterns

/// Relates what `a` has from `pos` with the pattern `dfa` of the target, whose leaf is `leaf`.
///
/// The automaton runs a set of states over the runs of `a`, and skips the rest of a repetition
/// once an element leaves the set unchanged. It must accept wherever the source may end, before
/// its first byte included. The pattern is marked where it may not, or past a budget of runs, and
/// a byte under it that may be padding is read from padding ([`mark_pattern`]).
const fn pattern_target(
  a: &mut Cursor,
  dfa: &'static Dfa,
  leaf: usize,
  mut pos: usize,
  end: usize,
  out: &mut Relation,
) {
  // The automaton is in one of the states of `set`.
  let mut set = 1u64;
  // Where the repetition at each depth of the stack of `a` starts, and the `set` at the start of its
  // previous element.
  let mut memo = [(usize::MAX, 0u64); MAX_DEPTH];
  let mut budget = 1usize << 12;
  'runs: while pos < end {
    if budget == 0 {
      return mark_pattern(a, leaf, pos, end, out);
    }
    budget -= 1;
    let run = a.run_at(pos);
    let mut repeats = [NO; MAX_DEPTH + 1];
    let (len, mut i) = (a.repeats(pos, &run, true, &mut repeats), 0);
    while i < len {
      let repeat = repeats[i];
      i += 1;
      if repeat.run {
        continue;
      }
      // A slice can end before any of its elements.
      if repeat.end == usize::MAX && !dfa.accepts(set) {
        return mark_pattern(a, leaf, pos, end, out);
      }
      let (depth, start) = repeat.id;
      if memo[depth].0 == start && memo[depth].1 == set {
        // An element changes nothing: neither will the next ones.
        pos = min(repeat.end, end);
        continue 'runs;
      }
      memo[depth] = (start, set);
    }
    let stop = min(run.end, end);
    match run.kind.seen() {
      // The check of the pattern would read what may be uninitialized.
      RunKind::Pad | RunKind::Opaque(_) => {
        out.unreadable(leaf, 1, pos);
        return out.uninit(pos);
      }
      RunKind::Any => {
        // A source that ends with these bytes may end before the first of them, from the end of
        // its sized part.
        let root = &a.stack[0];
        if stop == usize::MAX && pos >= root.base + root.layout.size && !dfa.accepts(set) {
          return mark_pattern(a, leaf, pos, end, out);
        }
        // Any byte, `stop - pos` times, or until it changes nothing.
        let mut steps = 0;
        while steps < stop - pos {
          let (next, total) = dfa.step(set, 0, 0xff);
          // The source can end anywhere if nothing bounds the analysis.
          if !total || steps > 256 || (end == usize::MAX && !dfa.accepts(next)) {
            return mark_pattern(a, leaf, pos, end, out);
          }
          if next == set {
            break;
          }
          (set, steps) = (next, steps + 1);
        }
      }
      RunKind::Atom(spec) if spec.may_be_uninit() => {
        out.unreadable(leaf, 1, pos);
        return out.uninit(pos);
      }
      RunKind::Atom(spec) => {
        // Each box of the scalar goes through the automaton on its own. Only what the type
        // system enforces is known of it.
        let ranges: &[(u128, u128)] = match spec.known {
          Valid::In(ranges) => ranges,
          _ => &[(0, max_value(spec.size))],
        };
        let (mut result, mut r) = (0, 0);
        while r < ranges.len() {
          let (mut t, count) = (0, box_count(ranges[r].0, ranges[r].1, spec.size));
          while t < count {
            if let Some((lo, hi)) = digit_box(ranges[r].0, ranges[r].1, spec.size, t) {
              let (mut states, mut byte) = (set, pos - run.start);
              while byte < stop - run.start {
                let digit = if spec.endian.is_little() { spec.size - 1 - byte } else { byte };
                let (next, total) = dfa.step(states, lo[digit], hi[digit]);
                if !total {
                  return mark_pattern(a, leaf, pos, end, out);
                }
                (states, byte) = (next, byte + 1);
              }
              result |= states;
            }
            t += 1;
          }
          r += 1;
        }
        set = result;
      }
      RunKind::Pattern(source) => {
        // The source may be anywhere in its own pattern if it started before. A pattern goes on
        // until the end, and its bytes are initialized, so the check reads nothing else.
        let from = if run.start == pos { 1 } else { source.reachable() };
        if !pattern_product(source, from, dfa, set) {
          out.mark(leaf, pos);
        }
        return;
      }
    }
    pos = stop;
  }
  // The source ends here, and the check reads no byte that was not looked at.
  if end != usize::MAX && !dfa.accepts(set) {
    out.mark(leaf, pos);
  }
}

/// Marks the pattern of the target, whose leaf is `leaf`, where [`pattern_target`] stops at
/// `pos`, and records the first byte of `a` in `pos..end` that may be uninitialized, which its
/// check reads.
const fn mark_pattern(a: &mut Cursor, leaf: usize, pos: usize, end: usize, out: &mut Relation) {
  out.mark(leaf, pos);
  if let Some(at) = uninit_from(a, pos, end, &Known::NONE) {
    out.unreadable(leaf, 1, at);
    out.uninit(at);
  }
}

/// Returns whether every string that the automaton `a` accepts from one of the states `from_a`
/// is accepted by the automaton `b` started in the set of states `from_b`.
const fn pattern_product(a: &Dfa, from_a: u64, b: &Dfa, from_b: u64) -> bool {
  // For each state of `a`, the states of `b` it can be paired with.
  let (mut seen, mut done) = ([0u64; 64], [0u64; 64]);
  let mut state = 0;
  while state < a.states.len() {
    if from_a & (1 << state) != 0 {
      seen[state] = from_b;
    }
    state += 1;
  }
  loop {
    let (mut changed, mut state) = (false, 0);
    while state < a.states.len() {
      let todo = seen[state] & !done[state];
      if todo != 0 {
        (done[state], changed) = (done[state] | todo, true);
        if a.states[state].accept && !b.accepts(todo) {
          return false;
        }
        let (edges, mut i) = (a.states[state].edges, 0);
        while i < edges.len() {
          let (next, total) = b.step(todo, edges[i].0, edges[i].1);
          if !total {
            return false;
          }
          seen[edges[i].2 as usize] |= next;
          i += 1;
        }
      }
      state += 1;
    }
    if !changed {
      return true;
    }
  }
}

// -------------------------------------------------------------------------------------------------
// Rules

/// Marks the rules of `target`, at `base` with its first leaf `leaf`, that `source` does not prove
/// ([`proves_rule`]), those of array elements at once ([`same_elements`]).
const fn mark_rules(
  source: &'static Layout,
  target: &'static Layout,
  base: usize,
  leaf: usize,
  out: &mut Relation,
) {
  if !target.has_rules || covered(source, base, target) {
    return;
  }
  match target.kind {
    Kind::Struct(fields, rules) => {
      let mut r = 0;
      while r < rules.len() {
        if !proves_rule(source, base, target, r) {
          out.mark(leaf + target.rule_leaf(r), base);
        }
        r += 1;
      }
      let mut i = 0;
      while i < fields.len() {
        let (field, at, first) = (fields[i].layout, base + fields[i].offset, leaf + fields[i].leaf);
        // Several values of no byte may be at one place, where one aim of the source would prove
        // an aim of each.
        if field.size == 0 && field.holds_eager_aims() {
          mark_all_rules(field, at, first, out);
        } else {
          mark_rules(source, field, at, first, out);
        }
        i += 1;
      }
    }
    // Elements share their leaves, so either all of them are proven at once, or none is. They are
    // proven when the source has as many elements of the same size at the same place, since each
    // element is then to the source what the first one is.
    Kind::Array(elem, _) | Kind::Slice(elem) => {
      if same_elements(source, base, target) {
        mark_rules(source, elem, base, leaf, out);
      } else {
        mark_all_rules(elem, base, leaf, out);
      }
    }
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => {}
  }
}

const fn mark_all_rules(target: &'static Layout, base: usize, leaf: usize, out: &mut Relation) {
  if !target.has_rules {
    return;
  }
  match target.kind {
    Kind::Struct(fields, rules) => {
      let mut r = 0;
      while r < rules.len() {
        out.mark(leaf + target.rule_leaf(r), base);
        r += 1;
      }
      let mut i = 0;
      while i < fields.len() {
        mark_all_rules(fields[i].layout, base + fields[i].offset, leaf + fields[i].leaf, out);
        i += 1;
      }
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => mark_all_rules(elem, base, leaf, out),
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => {}
  }
}

/// Adds to `claims` the leaves of `target`, whose first one is `leaf`, whose check may claim
/// pointees: the aims that do ([`Rule::claims`]), and the enums that hold one.
const fn mark_claims(target: &Layout, leaf: usize, claims: &mut Marks) {
  match target.kind {
    Kind::Struct(fields, rules) => {
      let mut r = 0;
      while r < rules.len() {
        if rules[r].claims() {
          claims.set(leaf + target.rule_leaf(r));
        }
        r += 1;
      }
      let mut i = 0;
      while i < fields.len() {
        mark_claims(fields[i].layout, leaf + fields[i].leaf, claims);
        i += 1;
      }
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => mark_claims(elem, leaf, claims),
    Kind::Enum(_) => {
      if target.holds_eager_aims() {
        claims.set(leaf);
      }
    }
    Kind::Scalar(_) | Kind::Pattern(_) => {}
  }
}

/// Returns whether `source` has, at `offset`, a struct with the rule `r` of the struct `target`
/// ([Why the pair decides](crate::reference::how_puns_decides#why-the-pair-decides),
/// [`Layout::same_extent`], [`Layout::has_rule`]). Nothing is looked for inside an opaque part.
const fn proves_rule(
  source: &'static Layout,
  offset: usize,
  target: &'static Layout,
  r: usize,
) -> bool {
  // The same rule of the same bytes: of the same fields at the same offsets, which Rust specifies
  // for both, or which are those of the same type.
  let kept = !STRICT || (source.stable.fixed && target.stable.fixed) || same_type(source, target);
  if offset == 0 && kept && source.same_extent(target) && source.has_rule(target, r) {
    return true;
  }
  // Rust leaves to the compiler where the fields of the source are, so nothing is looked for in it.
  if STRICT && !source.stable.fixed {
    return false;
  }
  match source.kind {
    // A struct at the same offset may be its first field.
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        let field = &fields[i];
        let inside = field.layout.is_dynamic() || offset < field.offset + field.layout.size;
        if offset >= field.offset
          && inside
          && proves_rule(field.layout, offset - field.offset, target, r)
        {
          return true;
        }
        i += 1;
      }
      false
    }
    Kind::Array(elem, len) => {
      elem.size > 0 && offset / elem.size < len && proves_rule(elem, offset % elem.size, target, r)
    }
    Kind::Slice(elem) => elem.size > 0 && proves_rule(elem, offset % elem.size, target, r),
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
  }
}

const fn proves_rules(source: &'static Layout, offset: usize, target: &'static Layout) -> bool {
  let mut r = 0;
  while r < target.rules().len() {
    if !proves_rule(source, offset, target, r) {
      return false;
    }
    r += 1;
  }
  true
}

/// Returns whether `source` has, at `offset`, at least as many elements of the same size as the
/// array or slice `target`, from the start of an element. Nothing is looked for inside an opaque
/// part.
const fn same_elements(source: &'static Layout, offset: usize, target: &'static Layout) -> bool {
  // Rust leaves to the compiler where the parts of the source are, so nothing is looked for in it.
  if STRICT && !source.stable.fixed {
    return false;
  }
  let same = match (source.kind, target.kind) {
    (Kind::Array(a, n), Kind::Array(b, m)) => {
      a.size == b.size && a.size > 0 && offset.is_multiple_of(a.size) && offset / a.size + m <= n
    }
    (Kind::Slice(a), Kind::Slice(b) | Kind::Array(b, _)) => {
      a.size == b.size && (offset == 0 || a.size > 0 && offset.is_multiple_of(a.size))
    }
    _ => false,
  };
  if same {
    return true;
  }
  match source.kind {
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        let field = &fields[i];
        let inside = field.layout.is_dynamic() || offset < field.offset + field.layout.size;
        if offset >= field.offset && inside {
          return same_elements(field.layout, offset - field.offset, target);
        }
        i += 1;
      }
      false
    }
    Kind::Array(elem, len) => {
      elem.size > 0 && offset / elem.size < len && same_elements(elem, offset % elem.size, target)
    }
    Kind::Slice(elem) => elem.size > 0 && same_elements(elem, offset % elem.size, target),
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
  }
}

/// Returns whether `source` has, at `offset`, the same layout as `target` ([`equal`]), or at
/// least as many elements of the same layout.
const fn covered(source: &'static Layout, offset: usize, target: &'static Layout) -> bool {
  if offset == 0 {
    if equal(source, target) {
      return true;
    }
    // As many of the same elements, or more.
    let same = match (source.kind, target.kind) {
      (Kind::Array(a, n), Kind::Array(b, m)) => n >= m && equal(a, b),
      (Kind::Slice(a), Kind::Slice(b) | Kind::Array(b, _)) => equal(a, b),
      _ => false,
    };
    if same {
      return true;
    }
  }
  // Rust leaves to the compiler where the fields of the source are, so nothing is looked for in it.
  if STRICT && !source.stable.fixed {
    return false;
  }
  match source.kind {
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        let field = &fields[i];
        let inside = field.layout.is_dynamic() || offset < field.offset + field.layout.size;
        if offset >= field.offset && inside {
          return covered(field.layout, offset - field.offset, target);
        }
        i += 1;
      }
      false
    }
    Kind::Array(elem, len) => {
      elem.size > 0 && offset / elem.size < len && covered(elem, offset % elem.size, target)
    }
    Kind::Slice(elem) => elem.size > 0 && covered(elem, offset % elem.size, target),
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
  }
}

// -------------------------------------------------------------------------------------------------
// What a check reads

/// Returns whether a check of every part of `layout` reads only bytes that each value of it
/// initializes: no union other than one whose first field checks nothing, no padding that a rule
/// reads, and no [`Spec::maybe_uninit`] scalar.
const fn checkable(layout: &'static Layout) -> bool {
  if layout.leaves == 0 {
    return true;
  }
  match layout.kind {
    Kind::Scalar(spec) => !(spec.may_be_uninit() && matches!(spec.valid, Valid::In(_))),
    Kind::Pattern(_) => true,
    Kind::Array(elem, _) | Kind::Slice(elem) => checkable(elem),
    Kind::Struct(fields, _) => {
      let end = extent_end(layout, 0);
      if layout.rules_read_bytes() && uninit_in(layout, 0, 0, end, &Known::NONE).is_some() {
        return false;
      }
      let mut i = 0;
      while i < fields.len() {
        if !checkable(fields[i].layout) {
          return false;
        }
        i += 1;
      }
      true
    }
    // The first field is tried first. If it has nothing to check, the bytes are it, and no other
    // field is tried.
    Kind::Enum(enumeration) if enumeration.union => {
      enumeration.variants.is_empty() || enumeration.variants[0].layout.leaves == 0
    }
    Kind::Enum(enumeration) => {
      let mut i = 0;
      while i < enumeration.variants.len() {
        let variant = &enumeration.variants[i];
        i += 1;
        // No value of the type is a variant that has no value, so its fields are not checked.
        if variant.is_present() && !checkable(variant.layout) {
          return false;
        }
      }
      true
    }
  }
}

/// Returns the first byte of `start..end` that may be uninitialized in a value of `source`, at
/// `base`, outside `known`, as the analysis reads it ([`RunKind::seen`]).
const fn uninit_in(
  source: &'static Layout,
  base: usize,
  start: usize,
  end: usize,
  known: &Known,
) -> Option<usize> {
  let mut cursor = Cursor::new(source, base, false, Checked::No);
  uninit_from(&mut cursor, max(start, base), end, known)
}

/// Returns [`uninit_in`] of the layout of `a` from `pos`. An initialized element of an array tells
/// of the next ones, but not of what `known` covers in it.
const fn uninit_from(a: &mut Cursor, mut pos: usize, end: usize, known: &Known) -> Option<usize> {
  let end = min(end, a.stack[0].end());
  while pos < end {
    let run = a.run_at(pos);
    let mut repeats = [NO; MAX_DEPTH + 1];
    let (len, mut i, mut skipped) = (a.repeats(pos, &run, true, &mut repeats), 0, false);
    while i < len && !skipped {
      let repeat = repeats[i];
      i += 1;
      let until = min(repeat.end, end);
      // Not a run of the same bytes, which is one step below, and at least two elements.
      if repeat.run || (until - pos) / repeat.stride < 2 {
        continue;
      }
      let mut element = *a;
      if uninit_from(&mut element, pos, pos + repeat.stride, &Known::NONE).is_some() {
        continue;
      }
      if until == usize::MAX {
        return None;
      }
      pos += (until - pos) / repeat.stride * repeat.stride;
      skipped = true;
    }
    if skipped {
      continue;
    }
    if run.kind.seen().may_be_uninit() && !known.covers(pos) {
      return Some(pos);
    }
    pos = known.step(pos, min(run.end, end));
  }
  None
}

/// Records the rules of `target`, at `base` with its first leaf `leaf`, that read a byte before
/// `end` that may be uninitialized in `source`, at `base_a` ([`Relation::unreadable`],
/// [`rule_uninit`]). Array elements are told of by the first where [`same_elements`] holds, or else
/// one by one up to [`CUT_ELEMENTS`], past which every byte under the array counts.
#[expect(clippy::too_many_arguments, reason = "two layouts where they are, the bytes, the tag")]
const fn unreadable_rules(
  source: &'static Layout,
  base_a: usize,
  target: &'static Layout,
  base: usize,
  leaf: usize,
  end: usize,
  known: &Known,
  out: &mut Relation,
) {
  if !target.has_rules || base >= end {
    return;
  }
  let stop = min(extent_end(target, base), end);
  match target.kind {
    Kind::Struct(fields, rules) => {
      // Most sources have no such byte under the struct, which one search tells.
      let any = !rules.is_empty() && uninit_in(source, base_a, base, stop, known).is_some();
      let mut r = 0;
      while any && r < rules.len() {
        if let Some(pos) = rule_uninit(source, base_a, &rules[r], base, stop, known) {
          out.unreadable(leaf + target.rule_leaf(r), 1, pos);
        }
        r += 1;
      }
      let mut i = 0;
      while i < fields.len() {
        let (field, at) = (fields[i].layout, base + fields[i].offset);
        unreadable_rules(source, base_a, field, at, leaf + fields[i].leaf, end, known, out);
        i += 1;
      }
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => {
      if elem.size == 0 {
        return;
      }
      // Each element is to the source what the first one is. What is known is of the bytes of one
      // element only, so it is left out. Nothing is lost: where the source has the same elements,
      // it has an element at these bytes, not the padding of a tag.
      if same_elements(source, base - base_a, target) {
        return unreadable_rules(source, base_a, elem, base, leaf, end, &Known::NONE, out);
      }
      let count = if stop == usize::MAX { usize::MAX } else { (stop - base) / elem.size };
      if count > CUT_ELEMENTS {
        if let Some(pos) = uninit_in(source, base_a, base, stop, known) {
          unreadable_all_rules(elem, leaf, pos, out);
        }
        return;
      }
      let mut k = 0;
      while k < count {
        unreadable_rules(source, base_a, elem, base + k * elem.size, leaf, end, known, out);
        k += 1;
      }
    }
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => {}
  }
}

/// Records the rules of `target`, whose first leaf is `leaf`, that read bytes of their struct
/// ([`rule_reads`]) as unreadable at `pos`.
const fn unreadable_all_rules(
  target: &'static Layout,
  leaf: usize,
  pos: usize,
  out: &mut Relation,
) {
  if !target.has_rules {
    return;
  }
  match target.kind {
    Kind::Struct(fields, rules) => {
      let mut r = 0;
      while r < rules.len() {
        if rule_reads(&rules[r]) {
          out.unreadable(leaf + target.rule_leaf(r), 1, pos);
        }
        r += 1;
      }
      let mut i = 0;
      while i < fields.len() {
        unreadable_all_rules(fields[i].layout, leaf + fields[i].leaf, pos, out);
        i += 1;
      }
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => unreadable_all_rules(elem, leaf, pos, out),
    Kind::Scalar(_) | Kind::Pattern(_) | Kind::Enum(_) => {}
  }
}

/// Returns the first byte of the struct at `base`, before `stop`, that its rule `rule` reads and
/// that may be uninitialized in `source`, at `base_a`; `known` bytes are initialized. A rule that
/// reads bytes by offset ([`Rule::reads_bytes`]) reads all of them, and any other the fields that
/// it loads ([`Op::Load`]), in a walk or a branch too.
const fn rule_uninit(
  source: &'static Layout,
  base_a: usize,
  rule: &Rule,
  base: usize,
  stop: usize,
  known: &Known,
) -> Option<usize> {
  if rule.reads_bytes() {
    return uninit_in(source, base_a, base, stop, known);
  }
  let mut i = 0;
  while i < 2 {
    if let Some(ops) = rule.expression(i)
      && let Some(pos) = loads_uninit(ops, source, base_a, base, stop, known)
    {
      return Some(pos);
    }
    i += 1;
  }
  None
}

/// Returns the offset of the first byte that the expression `ops` loads, of a struct at `base`,
/// and that may be uninitialized in `source`, as [`rule_uninit`] does.
const fn loads_uninit(
  ops: &[Op],
  source: &'static Layout,
  base_a: usize,
  base: usize,
  stop: usize,
  known: &Known,
) -> Option<usize> {
  let mut i = 0;
  while i < ops.len() {
    let found = match ops[i] {
      Op::Load { offset, size, .. } => {
        let end = min(base + offset + size as usize, stop);
        uninit_in(source, base_a, base + offset, end, known)
      }
      Op::Walk { cond, next, .. } => match loads_uninit(cond, source, base_a, base, stop, known) {
        None => loads_uninit(next, source, base_a, base, stop, known),
        found => found,
      },
      _ => None,
    };
    if found.is_some() {
      return found;
    }
    i += 1;
  }
  None
}

/// Returns whether a check of the rule `rule` reads any byte of its struct: by offset
/// ([`Rule::reads_bytes`]), or the fields that it loads ([`Op::Load`]).
const fn rule_reads(rule: &Rule) -> bool {
  if rule.reads_bytes() {
    return true;
  }
  let mut i = 0;
  while i < 2 {
    if let Some(ops) = rule.expression(i)
      && ops_load(ops)
    {
      return true;
    }
    i += 1;
  }
  false
}

const fn ops_load(ops: &[Op]) -> bool {
  let mut i = 0;
  while i < ops.len() {
    match ops[i] {
      Op::Load { .. } => return true,
      Op::Walk { cond, next, .. } if ops_load(cond) || ops_load(next) => return true,
      _ => {}
    }
    i += 1;
  }
  false
}

// -------------------------------------------------------------------------------------------------
// `Fit`

/// Whether a source and a target have the same extent.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Exact {
  /// For every source.
  Always,
  /// For some lengths of the slice tail of the source.
  Sometimes,
  /// For no source, for the reason given.
  Never(&'static str),
}

/// How the [extent](crate::reference::layouts#padding-and-extent) of a source maps to that of a
/// target.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Fit {
  pub(crate) exact: Exact,
  /// Whether every source is at least as large as the smallest target.
  pub(crate) shrink: bool,
  /// The number of leading bytes to relate, or `usize::MAX` if there is no bound.
  pub(crate) end: usize,
}

pub const TOO_SMALL: &str = "the source is smaller than the target";
pub const TOO_LARGE: &str = "the source is larger than the target";
pub const UNEVEN: &str =
  "the size of the source cannot be reached with elements of the trailing slice of the target";

pub const fn fit(a: &Layout, b: &Layout) -> Fit {
  let ((sa, ya), (sb, yb)) = ((a.size, a.stride()), (b.size, b.stride()));
  match (ya != 0, yb != 0) {
    // Both have a fixed size.
    (false, false) => Fit {
      exact: match () {
        () if sa < sb => Exact::Never(TOO_SMALL),
        () if sa > sb => Exact::Never(TOO_LARGE),
        () => Exact::Always,
      },
      shrink: sa >= sb,
      end: sb,
    },
    // The target takes as many elements as the source has room for.
    (false, true) => {
      let elems = if sa >= sb { (sa - sb) / yb } else { 0 };
      Fit {
        exact: match () {
          () if sa < sb => Exact::Never(TOO_SMALL),
          () if (sa - sb) % yb != 0 => Exact::Never(UNEVEN),
          () => Exact::Always,
        },
        shrink: sa >= sb,
        end: sb + elems * yb,
      }
    }
    // The source must have the very number of elements that makes it the size of the target.
    (true, false) => Fit {
      exact: match () {
        () if sa > sb => Exact::Never(TOO_LARGE),
        () if (sb - sa) % ya != 0 => Exact::Never(UNEVEN),
        () => Exact::Sometimes,
      },
      shrink: sa >= sb,
      end: sb,
    },
    (true, true) => Fit {
      exact: match () {
        // No `sa + n * ya == sb + m * yb`.
        () if sa.abs_diff(sb) % gcd(ya, yb) != 0 => Exact::Never(UNEVEN),
        // One for every `n`.
        () if sa >= sb && (sa - sb) % yb == 0 && ya % yb == 0 => Exact::Always,
        () => Exact::Sometimes,
      },
      shrink: sa >= sb,
      end: usize::MAX,
    },
  }
}

// -------------------------------------------------------------------------------------------------
// `Analysis`

/// The result of the analysis of a pun.
#[derive(Copy, Clone)]
pub struct Analysis {
  pub(crate) fit: Fit,
  /// How the values of the source relate to the target.
  ///
  /// Its offsets are from the start of the source. The target is at `shift`.
  pub(crate) relation: Relation,
  /// Whether the target is aligned wherever the source is.
  pub(crate) aligned: bool,
  /// The offset of the target in the source: 0, or the size of the source minus that of the target
  /// for its last bytes (`tail`).
  pub(crate) shift: usize,
}

/// Analyzes a pun from the first bytes of a source of layout `a` to a target of layout `b`. If no
/// source fits, even truncated, nothing is related.
pub const fn analyze(a: &'static Layout, b: &'static Layout) -> Analysis {
  let fit = fit(a, b);
  // No source fits, even truncated: there is nothing to relate.
  let hopeless = matches!(fit.exact, Exact::Never(_)) && !fit.shrink;
  let mut relation = if hopeless { Relation::NEW } else { relate(a, b, fit.end, Checked::Marked) };
  if !hopeless {
    mark_rules(a, b, 0, 0, &mut relation);
    unreadable_rules(a, 0, b, 0, 0, fit.end, &Known::NONE, &mut relation);
    relation.settle(a, b);
    if let Some(pos) = reads_moved(a, 0, b, 0, 0, &relation.marks, 0, fit.end, None) {
      relation.unspecified(pos);
    }
  }
  Analysis { fit, relation, aligned: b.align <= a.align, shift: 0 }
}

pub const TAIL_UNSIZED_SOURCE: &str = "the source is unsized: where its last bytes start depends \
                                       on its length, which is only known at run time.\nUse \
                                       `from_tail` to take a value from the end of bytes";
pub const TAIL_UNSIZED_TARGET: &str =
  "the target is unsized: its extent cannot be found from the end of the source";

/// Analyzes a pun from the last bytes of a sized source of layout `a` to a sized target of layout
/// `b`, at `shift = size(a) - size(b)` ([Shifted relations](crate::analysis#shifted-relations)),
/// or says in the fit why it cannot. The target is aligned if it needs no more alignment than the
/// source and `shift` is a multiple of it.
pub const fn analyze_tail(a: &'static Layout, b: &'static Layout) -> Analysis {
  if a.is_unsized() || b.is_unsized() || a.size < b.size {
    let exact = Exact::Never(match () {
      () if a.is_unsized() => TAIL_UNSIZED_SOURCE,
      () if b.is_unsized() => TAIL_UNSIZED_TARGET,
      () => TOO_SMALL,
    });
    let fit = Fit { exact, shrink: false, end: 0 };
    return Analysis { fit, relation: Relation::NEW, aligned: false, shift: 0 };
  }
  let shift = a.size - b.size;
  let exact = if shift == 0 { Exact::Always } else { Exact::Never(TOO_LARGE) };
  let fit = Fit { exact, shrink: true, end: b.size };
  let mut relation = relate_at(a, 0, b, shift, shift, a.size, Checked::Marked);
  mark_rules(a, b, shift, 0, &mut relation);
  unreadable_rules(a, 0, b, shift, 0, a.size, &Known::NONE, &mut relation);
  relation.settle(a, b);
  if let Some(pos) = reads_moved(a, 0, b, shift, 0, &relation.marks, shift, a.size, None) {
    relation.unspecified(pos);
  }
  // The source is at a multiple of its alignment: the target is at a multiple of its own if both
  // the alignment of the source and the shift are.
  let aligned = b.align <= a.align && shift.is_multiple_of(b.align);
  Analysis { fit, relation, aligned, shift }
}

/// Returns whether the reverse relation of [`mutable`] meets a part with an unspecified layout,
/// which is possible only without the `unstable` feature.
pub const fn mutable_unspecified(a: &'static Layout, b: &'static Layout, fit: &Fit) -> bool {
  STRICT
    && !matches!(fit.exact, Exact::Never(_))
    && relate(b, a, fit.end, Checked::No).unspecified.is_some()
}

/// Returns whether every value of `b`, padding included, is a valid `a`, as a `&mut` to `b`
/// requires: the reverse relation is infallible and the extents match.
pub const fn mutable(a: &'static Layout, b: &'static Layout, fit: &Fit) -> bool {
  !matches!(fit.exact, Exact::Never(_)) && relate(b, a, fit.end, Checked::No).infallible()
}

pub const MUTABLE: &str = "some values of the target are not valid for the source (or are padding \
                           where the source is not), and could be written through the `&mut`";
pub const PART_UNSPECIFIED: &str = "the `&mut` covers a part of the source with an unspecified \
                                    layout (a struct, a tuple or an enum of the `Rust` \
                                    representation), which only a `&mut` to the same type may \
                                    write.\nAdd `#[repr(C)]` (or `#[repr(u8)]` to an enum), or \
                                    enable the `unstable` feature of `puns`. A tuple takes no \
                                    `repr`: put a `repr(C)` struct in its place, or take a `&` if \
                                    nothing is written";
pub const PART_RULE: &str = "a struct of the source that has a rule (a size, a length, an \
                             assertion, a region) overlaps the bytes that the `&mut` covers, and \
                             a write could break the rule";
pub const PART_ENUM: &str = "an enum of the source is only partly covered by the `&mut`: what its \
                             tag says of the bytes on one side depends on the other";
pub const PART_UNION: &str = "a union of the source is only partly covered by the `&mut`: the \
                              field that its bytes hold depends on the bytes on both sides";
pub const PART_PATTERN: &str = "a string of the source is only partly covered by the `&mut`: what \
                                is written must be valid with what follows it";

/// Returns why a value written through a `&mut` to `b`, over the bytes of `a` from `shift` that
/// `fit` gives, may leave an invalid `a` ([Mutable parts](crate::analysis#mutable-parts)).
///
/// # Errors
///
/// Returns [`MUTABLE`], the reason of [`cut`], or that of [`tagged`] where a target of as many
/// elements as fit may end within an enum, a union or a string of `a`.
pub const fn mutable_part(
  a: &'static Layout,
  b: &'static Layout,
  fit: &Fit,
  shift: usize,
) -> Option<&'static str> {
  if !fit.shrink {
    // Refused by the analysis of the reference already.
    return Some(MUTABLE);
  }
  let end = shift.saturating_add(fit.end);
  if let Some(why) = cut(a, 0, b, shift, end) {
    return Some(why);
  }
  // A target that takes as many elements as fit may end anywhere in the source: within an enum
  // or a string, which `cut` cannot see without an end.
  if end == usize::MAX
    && !matches!(fit.exact, Exact::Always)
    && let Some(why) = tagged(a)
  {
    return Some(why);
  }
  if relate_at(b, shift, a, 0, shift, end, Checked::No).infallible() { None } else { Some(MUTABLE) }
}

/// The most array elements with rules that [`cut`] and [`unreadable_rules`] look at one by one,
/// past which `cut` refuses and `unreadable_rules` counts every byte under the array. A period, as
/// in the analysis, would lift this limit.
const CUT_ELEMENTS: usize = 64;

/// Returns why something of `layout`, at `base`, depends on the bytes `lo..hi` without lying
/// within them. `hi` may be `usize::MAX`, and the target starts at `lo` ([Mutable
/// parts](crate::analysis#mutable-parts)).
const fn cut(
  layout: &'static Layout,
  base: usize,
  b: &'static Layout,
  lo: usize,
  hi: usize,
) -> Option<&'static str> {
  let end = if layout.is_dynamic() { usize::MAX } else { base + layout.size };
  if end <= lo || base >= hi || base == end {
    return None;
  }
  // Within the bytes, and sized: the target is there too.
  let within = !layout.is_dynamic() && base >= lo && end <= hi;
  // A part whose layout Rust leaves to the compiler is written whole, by the same type: nothing
  // else tells what of it the bytes cover.
  if layout.is_opaque() {
    return if within && covered(b, base - lo, layout) { None } else { Some(PART_UNSPECIFIED) };
  }
  match layout.kind {
    Kind::Scalar(_) => None,
    Kind::Struct(fields, rules) => {
      let proven = within && proves_rules(b, base - lo, layout);
      if !rules.is_empty() && !proven {
        return Some(PART_RULE);
      }
      let mut i = 0;
      while i < fields.len() {
        if let Some(why) = cut(fields[i].layout, base + fields[i].offset, b, lo, hi) {
          return Some(why);
        }
        i += 1;
      }
      None
    }
    Kind::Enum(enumeration) => {
      if base < lo || end > hi {
        return tagged(layout);
      }
      // Within the bytes: a variant is written whole, but some may have rules.
      let mut i = 0;
      while i < enumeration.variants.len() {
        if has_rules(enumeration.variants[i].layout) {
          return Some(PART_RULE);
        }
        i += 1;
      }
      None
    }
    Kind::Pattern(_) => {
      if base < lo || hi != usize::MAX {
        Some(PART_PATTERN)
      } else {
        None
      }
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => {
      if elem.size == 0 {
        return None;
      }
      if has_rules(elem) {
        // Every element is within the bytes, and the target has elements of the same size there, so
        // each element is to the target what the first one is.
        if within && same_elements(b, base - lo, layout) {
          return cut(elem, base, b, lo, hi);
        }
        // Else each element that the bytes cover, if there are not many: one that they cover in
        // part is cut, as one whose rules the target does not have over it.
        let count = match layout.kind {
          Kind::Array(_, count) => count,
          _ => usize::MAX,
        };
        let first = if lo > base { (lo - base) / elem.size } else { 0 };
        if hi == usize::MAX || count == usize::MAX {
          return Some(PART_RULE);
        }
        let last = (hi - 1 - base) / elem.size;
        let last = if last < count { last } else { count - 1 };
        if last - first >= CUT_ELEMENTS {
          return Some(PART_RULE);
        }
        let mut k = first;
        while k <= last {
          if let Some(why) = cut(elem, base + k * elem.size, b, lo, hi) {
            return Some(why);
          }
          k += 1;
        }
        return None;
      }
      if tagged(elem).is_none() {
        return None;
      }
      // Only the elements at either end of the bytes may be cut.
      let count = match layout.kind {
        Kind::Array(_, count) => count,
        _ => usize::MAX,
      };
      let first = if lo > base { (lo - base) / elem.size } else { 0 };
      if first < count
        && let Some(why) = cut(elem, base + first * elem.size, b, lo, hi)
      {
        return Some(why);
      }
      if hi != usize::MAX {
        let last = (hi - 1 - base) / elem.size;
        if last < count
          && last != first
          && let Some(why) = cut(elem, base + last * elem.size, b, lo, hi)
        {
          return Some(why);
        }
      }
      None
    }
  }
}

/// Returns whether a struct in `layout` has rules, in the variants of its enums too.
const fn has_rules(layout: &'static Layout) -> bool {
  match layout.kind {
    _ if layout.has_rules => true,
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        if has_rules(fields[i].layout) {
          return true;
        }
        i += 1;
      }
      false
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => has_rules(elem),
    Kind::Enum(enumeration) => {
      let mut i = 0;
      while i < enumeration.variants.len() {
        if has_rules(enumeration.variants[i].layout) {
          return true;
        }
        i += 1;
      }
      false
    }
    Kind::Scalar(_) | Kind::Pattern(_) => false,
  }
}

/// Returns why a `&mut` may not cover only a part of the first enum, union or pattern (bytes whose
/// validity depends on other bytes) that `layout` holds, or `None` if it holds none.
const fn tagged(layout: &'static Layout) -> Option<&'static str> {
  match layout.kind {
    Kind::Enum(enumeration) => Some(if enumeration.union { PART_UNION } else { PART_ENUM }),
    Kind::Pattern(_) => Some(PART_PATTERN),
    Kind::Struct(fields, _) => {
      let mut i = 0;
      while i < fields.len() {
        if let Some(why) = tagged(fields[i].layout) {
          return Some(why);
        }
        i += 1;
      }
      None
    }
    Kind::Array(elem, _) | Kind::Slice(elem) => tagged(elem),
    Kind::Scalar(_) => None,
  }
}
