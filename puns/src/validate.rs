//! Run-time checks of what the analysis could not prove.
//!
//! The functions recurse over types, not values, in `const fn` instances that hold the layout and
//! the marks of the analysis as constants, and each check is behind an `if const { .. }` on the
//! marks ([What a check reads](crate::analysis#what-a-check-reads)). What reads a pointee finds it
//! as the check does ([`region_at`], [`pointer_at`], [`value_of`], [`own_length`]). Nothing that a
//! list of fields or rules says is trusted: where it is used, it is checked against the layout.
//!
//! # Where a check fails
//!
//! A check returns the address of the innermost part that is not valid, or null ([`Fault`]).
//! Writing it into [`Input`] instead made the check of an IPv6 packet 19 instructions longer.
//!
//! # The stack of a check
//!
//! Without optimizations, a frame holds the locals of its function while its callees run, so the
//! functions that recurse hold no layout, and what reads one is out of line. [`AIM_PARTS`] gives
//! the figures. In a `const`, [`in_place`] keeps a check within the [`FRAMES`] that Rust allows.
//!
//! # No interpreter
//!
//! Each operation of a rule is applied by an instance of a function of its own, in which it is a
//! constant ([`steps`], [`walk`]). The operations are a balanced tree of types, so the recursion is
//! as deep as the logarithm of their number.

use core::{marker::PhantomData, mem::MaybeUninit};

use crate::{
  Fields, Path, Pointee, Pun, Root, Rules, Steps, Variants,
  analysis::Marks,
  layout::{
    self, Aim, Check, Dfa, Extent, Id, Kind, Machine, Op, Rule, Shape, Start, load, op_at,
    walk_limit,
  },
  narrow::{Planned, fit},
  ptr,
  steps::{InRule, ONE, Ops, TWO, WALK},
};

/// The parts of a target that a validation checks.
pub trait Checks {
  /// The leaves to check, by index in the target.
  const MARKS: Marks;
  /// The pointee type of the loop whose value this checks, or [`PointeeType::NONE`].
  const LOOP: PointeeType = PointeeType::NONE;
  /// The pointee type of the chain link that this checks in place, or [`PointeeType::NONE`].
  const MARK: PointeeType = PointeeType::NONE;
  /// Whether nothing is claimed ([`Shared`]).
  const SHARED: bool = false;
  /// What checks every part.
  type Whole: Checks;
  /// What checks the values of the loop of `Q` that this check starts ([`Looped`]).
  type Loop<Q: ?Sized + Pointee>: Checks;
}

/// The [`Checks`] that check every part.
pub struct All;

impl Checks for All {
  const MARKS: Marks = Marks::ALL;
  type Whole = Self;
  type Loop<Q: ?Sized + Pointee> = Looped<Q>;
}

/// The [`Checks`] of a value in the loop of `P` ([`run`]), where a pointee of type `P` waits, so
/// that loop must be the innermost one ([`waits`]). With `SHARED`, nothing is claimed.
pub struct Looped<P: ?Sized, const SHARED: bool = false>(PhantomData<P>);

impl<P: ?Sized + Pointee, const SHARED: bool> Checks for Looped<P, SHARED> {
  const MARKS: Marks = Marks::ALL;
  const LOOP: PointeeType = PointeeType {
    key: P::POINTEE_ID.key(),
    id: &P::POINTEE_ID,
    size: P::POINTEE_SIZE,
    align: P::POINTEE_ALIGN,
  };
  const SHARED: bool = SHARED;
  type Whole = Self;
  type Loop<Q: ?Sized + Pointee> = Looped<Q, SHARED>;
}

/// The [`Checks`] of a chain link of type `P`, checked in place ([`chained`]).
pub struct InPlace<P: ?Sized>(PhantomData<P>);

impl<P: ?Sized + Pointee> Checks for InPlace<P> {
  const MARKS: Marks = Marks::ALL;
  const MARK: PointeeType = Looped::<P>::LOOP;
  type Whole = Self;
  type Loop<Q: ?Sized + Pointee> = Looped<Q>;
}

/// The [`Checks`] of what a shared aim reaches ([`check_shared`]), where nothing is claimed.
pub struct Shared;

impl Checks for Shared {
  const MARKS: Marks = Marks::ALL;
  const SHARED: bool = true;
  type Whole = Self;
  type Loop<Q: ?Sized + Pointee> = Looped<Q, true>;
}

/// The address of the part that a check found not valid, or null. A part that a check reads is
/// within the bytes that it checks, at or after their start.
pub type Fault = *const u8;

/// No failure.
pub const VALID: Fault = core::ptr::null();

/// Returns where a part of the `T` at `ptr` that `C` marks is not valid ([`Fault`]). `P` is the
/// place of `T` in the target.
///
/// Inlined where the compiler can: a call of its own made the check of a tree of pointers about 13%
/// slower.
///
/// # Safety
///
/// The caller must ensure that `ptr` is valid for reads of a `T`, not necessarily aligned, and that
/// every byte that a check marked by `C` reads is initialized:
///
/// - A marked scalar reads its bytes, and a marked pattern its tail.
/// - An enum with a marked leaf reads its tag and what the checks of the fields of that tag's
///   variant read, which check every part.
/// - A union with a marked leaf reads what the checks of its fields read, which check every part,
///   field by field up to the first that accepts the value.
/// - Nothing is read of a variant, or a union field, that has no value.
/// - A struct whose rules are marked reads the fields that its rules load and, if a rule reads
///   bytes by offset ([`Layout::rules_read_bytes`]), all its bytes, padding included.
///
/// [`Layout::rules_read_bytes`]: layout::Layout::rules_read_bytes
#[cfg_attr(not(debug_assertions), inline)]
pub const unsafe fn validate<C: Checks, P: Path, T: ?Sized + Pun>(
  ptr: *const T,
  input: &mut Input,
) -> Fault {
  if const { !C::MARKS.any(P::LEAF, T::LAYOUT.leaves) } {
    return VALID;
  }
  // Where a part of `T` itself is not valid: a scalar, a pattern, an enum, a union or a struct.
  let here = ptr.cast::<u8>();
  // SAFETY: `ptr` is valid for reads of a `T`, and every byte that a marked check reads is
  // initialized, by contract on the caller. A leaf of `T` is marked, since the function did not
  // return above. `T::LAYOUT` is the layout of `T`, and `T::Elem`, `T::Fields` and `T::Variants`
  // are its lists (`Pun`, section Safety). For each shape:
  // - A scalar is `T` itself, of `spec.size` bytes, and is marked. So its bytes are initialized,
  //   as `Spec::matches` requires.
  // - An array or a slice is `len` or `ptr::metadata(ptr)` elements of type `T::Elem`, one after
  //   the other, each valid for reads. Its elements share their leaves, so what is marked in one
  //   is marked in each, as `validate_elems` requires.
  // - A struct meets the requirements of `validate_fields`, since `T::Fields` are its fields. Its
  //   rules are checked only if they are marked, and then the bytes that they read are
  //   initialized, as `check_rules` requires.
  // - A pattern is its tail of `ptr::metadata(ptr)` bytes, which are marked, so initialized, as
  //   `Dfa::matches_utf8` and `Dfa::matches` require.
  // - An enum or a union has a marked leaf, so what its check reads is initialized, by contract on
  //   the caller: for an enum, its tag and what the checks of the fields of its variant read, and
  //   for a union, what the checks of its fields read up to the first that accepts the value.
  //   These are the requirements of `validate_enum`, and of `validate_union`, with `T::Variants`
  //   the list of its variants.
  //
  // The shapes whose checks hold the layout, a scalar, a pattern and an enum, are checked in
  // functions of their own, which take it from `T`: a value of it would be a local of this
  // function, which is on the stack while a field or a pointee is checked, in a build without
  // optimizations ("The stack of a check" in the module documentation).
  unsafe {
    match const { T::LAYOUT.shape() } {
      Shape::Scalar(_) => fails(validate_scalar::<T>(ptr), here),
      Shape::Array(len) => validate_elems::<C, P, T::Elem>(ptr.cast(), len, input),
      Shape::Slice => validate_elems::<C, P, T::Elem>(ptr.cast(), ptr::metadata(ptr), input),
      Shape::Struct => {
        let fault = validate_fields::<C, P, T, T::Fields>(ptr, input);
        if !fault.is_null() || const { !rules_marked::<C, P, T>() } {
          fault
        } else {
          check_rules::<C, P, T>(ptr, input)
        }
      }
      Shape::Pattern(_) => fails(validate_pattern::<T>(ptr), here),
      Shape::Enum(layout) if layout.union => {
        fails(validate_union::<C, T, T::Variants>(ptr, input), here)
      }
      Shape::Enum(_) => validate_enum::<C, T>(ptr, input),
    }
  }
}

/// Returns [`VALID`] if `valid`, or else `at`.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn fails(valid: bool, at: *const u8) -> Fault {
  if valid { VALID } else { at }
}

/// Returns whether the scalar `T` at `ptr` has one of its values.
///
/// # Safety
///
/// The caller must ensure that `T` is a scalar, and that `ptr` is valid for reads of a `T`, whose
/// bytes are initialized. It need not be aligned.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn validate_scalar<T: ?Sized + Pun>(ptr: *const T) -> bool {
  // `None` for another shape, of which this function is never called, though `validate`, which
  // calls it, compiles it for every shape.
  let Some(spec) = (const {
    match T::LAYOUT.shape() {
      Shape::Scalar(spec) => Some(spec),
      _ => None,
    }
  }) else {
    return false;
  };
  // SAFETY: `spec` is the scalar of `T`, of `spec.size` bytes, which are initialized and valid for
  // reads, by contract on the caller, as `Spec::matches` requires.
  unsafe { spec.matches(ptr.cast()) }
}

/// Returns whether the pattern `T` at `ptr` matches its automaton.
///
/// # Safety
///
/// The caller must ensure that `T` is a pattern, and that `ptr` is valid for reads of a `T`, whose
/// tail of `ptr::metadata(ptr)` bytes is initialized.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn validate_pattern<T: ?Sized + Pun>(ptr: *const T) -> bool {
  // `None` for another shape, as in `validate_scalar`.
  let Some((dfa, utf8)) = (const {
    match T::LAYOUT.shape() {
      Shape::Pattern(dfa) => Some((dfa, dfa.is_utf8())),
      _ => None,
    }
  }) else {
    return false;
  };
  // SAFETY: The tail of `ptr::metadata(ptr)` bytes is initialized and valid for reads, by contract
  // on the caller, as `Dfa::matches_utf8` and `Dfa::matches` require. `str::from_utf8` checks the
  // bytes where the automaton is that of UTF-8, by its states, since an `id` proves nothing. This
  // is decided at compile time.
  unsafe {
    if utf8 {
      Dfa::matches_utf8(ptr.cast(), ptr::metadata(ptr))
    } else {
      dfa.matches(ptr.cast(), ptr::metadata(ptr))
    }
  }
}

/// Returns where the enum at `ptr` is not valid ([`Fault`]): the enum, or where the fields of its
/// variant are not.
///
/// # Panics
///
/// Panics as [`tag_of`] does.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `T` is an enum.
/// - `ptr` is valid for reads of a `T`, not necessarily aligned.
/// - Its tag is initialized, and so is every byte that the checks of the fields of that tag's
///   variant read, which check every part.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn validate_enum<C: Checks, T: ?Sized + Pun>(
  ptr: *const T,
  input: &mut Input,
) -> Fault {
  // SAFETY: `T` is an enum, by contract on the caller, and its tag is initialized, as `tag_of`
  // requires. What the checks of the fields of the variant of that tag read is initialized, by
  // contract on the caller, as `validate_variants` requires, with `T::Variants` the list of the
  // variants of `T`.
  unsafe { validate_variants::<C, T, T::Variants>(ptr, tag_of::<T>(ptr), input) }
}

/// Returns the tag of the enum `T` at `ptr`.
///
/// # Panics
///
/// Panics if the tag of `T` is not a scalar, which no layout of this crate has.
///
/// # Safety
///
/// The caller must ensure that `T` is an enum, and that `ptr` is valid for reads of a `T` whose tag
/// is initialized. It need not be aligned.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn tag_of<T: ?Sized + Pun>(ptr: *const T) -> u128 {
  // `None` for another shape, as in `validate_scalar`.
  let Some((offset, size, endian)) = (const {
    match T::LAYOUT.shape() {
      Shape::Enum(layout) => {
        let Kind::Scalar(spec) = layout.tag.layout.kind else { panic!("the tag is not a scalar") };
        Some((layout.tag.offset, spec.size, spec.endian))
      }
      _ => None,
    }
  }) else {
    return 0;
  };
  // SAFETY: `T` is an enum, not a union, so `Layout::enumeration` or `Layout::uninhabited` made
  // its layout. `Layout::enumeration` asserts that the tag is a scalar that `Spec::is_integer`
  // accepts, so of at most 16 bytes, at `offset` within the size of `T`. `Layout::uninhabited`
  // gives `Enum::NEVER`, whose tag is a scalar of size 0 at offset 0, which `Spec::is_integer`
  // accepts. So `add` stays within the `T` at `ptr`, and the tag is valid for reads, and
  // initialized, by contract on the caller. These are the requirements of `load`.
  unsafe { load(ptr.cast::<u8>().add(offset), size, endian) }
}

/// Returns where the fields of the variant of tag `tag`, among `V` and those after it, are not
/// valid ([`Fault`]): the enum if no such variant has the tag, or, without reading anything, if
/// that variant has no value.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `ptr` is valid for reads of a `T`.
/// - `V` is `T::Variants` or a list that `Variants::Next` reaches from it.
/// - If a variant that has values has the tag `tag`, every byte that the checks of its fields read,
///   which check every part, is initialized.
const unsafe fn validate_variants<C: Checks, T: ?Sized + Pun, V: Variants>(
  ptr: *const T,
  tag: u128,
  input: &mut Input,
) -> Fault {
  if const { V::TAG.is_none() } {
    return ptr.cast();
  }
  let this = has_tag::<V>(tag);
  // SAFETY: `ptr` is valid for reads of a `T`, and `V` is in the list of the variants of `T`, by
  // contract on the caller. If `this`, `V` has the tag `tag`, and `V::Fields` are its fields
  // (`Variants`, section Safety). What their checks read is initialized, by contract on the caller,
  // as `validate_fields` requires. Otherwise the requirements of the call for the next variants are
  // those of this call.
  unsafe {
    if this {
      // No value is a variant of which a field has no value, so nothing of it is read. The
      // analysis does not look at such a variant either (`Variant::is_present`).
      if const { inhabited::<V::Fields>() } {
        validate_variant::<C, T, V::Fields>(ptr, input)
      } else {
        ptr.cast()
      }
    } else {
      validate_variants::<C, T, V::Next>(ptr, tag, input)
    }
  }
}

/// Returns whether the variant `V` has the tag `tag`. Out of line without optimizations, so that
/// the ranges are no local of [`validate_variants`].
#[cfg_attr(not(debug_assertions), inline(always))]
const fn has_tag<V: Variants>(tag: u128) -> bool {
  match (const { V::TAG }, const { V::RANGES }) {
    (Some(expected), None) => tag == expected,
    (Some(_), Some(ranges)) => layout::contains(ranges, tag),
    (None, _) => false,
  }
}

/// Returns [`validate_fields`] of the fields `F` of a variant, with `C::Whole`.
///
/// # Safety
///
/// The caller must ensure the requirements of [`validate_fields`], with every part marked.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn validate_variant<C: Checks, T: ?Sized + Pun, F: Fields>(
  ptr: *const T,
  input: &mut Input,
) -> Fault {
  // SAFETY: The requirements of `validate_fields` are those of this call, and `C::Whole` marks
  // every part.
  unsafe { validate_fields::<C::Whole, Root, T, F>(ptr, input) }
}

/// Returns whether every field of `F` has values.
const fn inhabited<F: Fields>() -> bool {
  match F::FIELD {
    Some(field) => field.layout.is_inhabited() && inhabited::<F::Next>(),
    None => true,
  }
}

/// Returns whether the union at `ptr` is a valid value of its field `V` or of one after it.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `ptr` is valid for reads of a `T`, not necessarily aligned.
/// - `V` is `T::Variants` or a list that `Variants::Next` reaches from it.
/// - Every byte that the checks of `V` and of the fields after it read, which check every part, is
///   initialized, for the fields that have values, up to the first that accepts the value ([Enums
///   and unions](crate::analysis#enums-and-unions)).
const unsafe fn validate_union<C: Checks, T: ?Sized + Pun, V: Variants>(
  ptr: *const T,
  input: &mut Input,
) -> bool {
  if const { V::TAG.is_none() } {
    return false;
  }
  // SAFETY: `V` is in the list of the variants of `T`, by contract on the caller, so `V::Fields` is
  // the one field of a variant in the layout of the union, at offset 0 (`Variants`, section
  // Safety). No field before `V` accepted the value, so every byte that the checks of `V` read is
  // initialized, by contract on the caller, as `validate_fields` requires. The next fields are
  // checked only if `V` does not accept the value, so the requirements of that call are those of
  // this call. Nothing is read of a field that has no value, which no bytes are, as in
  // `validate_variants`.
  unsafe {
    (const { inhabited::<V::Fields>() }
      && validate_variant::<C, T, V::Fields>(ptr, input).is_null())
      || validate_union::<C, T, V::Next>(ptr, input)
  }
}

/// Returns where a part that `C` marks of the `len` elements at `ptr` is not valid ([`Fault`]), in
/// blocks where [`Layout::block`](layout::Layout::block) says.
///
/// # Safety
///
/// The caller must ensure that `ptr` is valid for reads of `len` consecutive `T`s, each as
/// [`validate`] requires.
const unsafe fn validate_elems<C: Checks, P: Path, T: Pun>(
  ptr: *const T,
  len: usize,
  input: &mut Input,
) -> Fault {
  // Elements of size 0 are all at one place, so the first one tells whether they are valid. Where
  // they hold eager aims, each one claims the pointees of the first again, so the second one is
  // valid only if what it claims has no byte, and those after it are then as the second one. So the
  // time does not grow with a length that no byte bounds.
  let most = const {
    if size_of::<T>() > 0 {
      usize::MAX
    } else if T::LAYOUT.holds_eager_aims() {
      2
    } else {
      1
    }
  };
  let len = if len > most { most } else { len };
  let mut i = 0;
  // Without a stop within a block, the optimizer can vectorize the checks, which it cannot do in a
  // loop that may stop at each element.
  let block = const { T::LAYOUT.block() };
  if block > 1 {
    // The elements in whole blocks. A bound computed once gave a loop of fewer instructions than
    // a comparison with what is left of `len`.
    let blocks = len - len % block;
    while i < blocks {
      let (mut valid, mut j) = (true, 0);
      while j < block {
        // SAFETY: `i + j < len`, since `i < blocks`, both multiples of `block`, so
        // `i + block <= blocks <= len`, and `j < block`. `ptr` is valid for
        // reads of `len` elements, by contract on the caller, so `add(i + j)` stays within them
        // and points to an element that meets the requirements of `validate`.
        valid &= unsafe { validate::<C, P, T>(ptr.add(i + j), input) }.is_null();
        j += 1;
      }
      if !valid {
        // The loop below checks the block again, one element at a time, and finds where.
        break;
      }
      i += block;
    }
  }
  while i < len {
    // SAFETY: `i < len`. `ptr` is valid for reads of `len` elements, by contract on the caller,
    // so `add(i)` stays within them and points to an element that meets the requirements of
    // `validate`.
    let fault = unsafe { validate::<C, P, T>(ptr.add(i), input) };
    if !fault.is_null() {
      return fault;
    }
    i += 1;
  }
  VALID
}

/// Returns where a part that `C` marks of the field `F` of the `T` at `ptr`, or of the fields after
/// it, is not valid ([`Fault`]). A field restricted by `#[pun(valid(..))]` is checked against its
/// restriction.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - The requirements of [`validate`] hold, with the same `C`, `P` and `T`.
/// - `F` is a field of `T`: of the struct, or of the variant of the enum that the value at `ptr`
///   is.
///
/// # Compile-time errors
///
/// An instance compiles only if `F::Path<P>` is the leaf of the field in the layout ([`FieldAt`]).
const unsafe fn validate_fields<C: Checks, P: Path, T: ?Sized + Pun, F: Fields>(
  ptr: *const T,
  input: &mut Input,
) -> Fault {
  /// Returns from `validate_fields` where the field `$F` is not valid, or where no field is left.
  macro_rules! check_field {
    ($F:ty) => {
      if const { <$F as Fields>::FIELD.is_none() } {
        return VALID;
      }
      // The field as constants: its offset, and whether it is restricted. A copy of `FIELD` would be
      // a local of this function, which is on the stack while the field is checked, in a build
      // without optimizations.
      let (offset, restricted) = const {
        match <$F as Fields>::FIELD {
          Some(field) => (field.offset(), field.restriction().is_some()),
          None => (0, false),
        }
      };
      const { FieldAt::<P, $F>::PLACED };
      // SAFETY: `$F` is a field of `T`, by contract on the caller, and its `FIELD` is its place in
      // the layout of `T` (`Fields`, section Safety). `ptr` points to the start of a `T` that is
      // valid for reads, by the requirements of `validate`, so in one allocation, and `T` has a
      // field of type `Type` at `offset`. These are the requirements of `ptr::field`, and that field
      // is valid for reads.
      // - A restricted field meets the requirements of `validate_restricted`.
      // - Any other field is a `Type` at the place `Path<P>`, which the assertion above shows is the
      //   leaf of the field. What `C` marks there is what it marks of the field in `T`. So the field
      //   meets the requirements of `validate`.
      let fault = unsafe {
        let field = ptr::field::<T, <$F as Fields>::Type>(ptr, offset);
        if restricted {
          fails(validate_restricted::<C, P, T, $F>(ptr), field.cast())
        } else {
          validate::<C, <$F as Fields>::Path<P>, <$F as Fields>::Type>(field, input)
        }
      };
      if !fault.is_null() {
        return fault;
      }
    };
  }
  // Four fields in one instance, since instances nest at most `recursion_limit` deep, 128 by
  // default, and a type that points at itself nests those of its fields in place and in a loop.
  check_field!(F);
  check_field!(F::Next);
  check_field!(<F::Next as Fields>::Next);
  check_field!(<<F::Next as Fields>::Next as Fields>::Next);
  // SAFETY: The requirements of the call for the next fields are those of this call.
  unsafe {
    validate_fields::<C, P, T, <<<F::Next as Fields>::Next as Fields>::Next as Fields>::Next>(
      ptr, input,
    )
  }
}

/// The field `F` at the place `P`, asserted once, so that a refusal is reported once.
struct FieldAt<P, F>(PhantomData<P>, PhantomData<F>);

impl<P: Path, F: Fields> FieldAt<P, F> {
  /// The field must be where its layout says, since `#[pun(crate = ..)]` may name another `At`.
  const PLACED: () = {
    let leaf = match F::FIELD {
      Some(field) => P::LEAF + field.leaf(),
      None => P::LEAF,
    };
    assert!(<F::Path<P> as Path>::LEAF == leaf, "not where the field is");
  };
}

/// Returns whether the restricted field `F` at `ptr` has one of its values, if `C` marks it.
///
/// # Safety
///
/// The caller must ensure the requirements of [`validate_fields`], with `F` a restricted field.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn validate_restricted<C: Checks, P: Path, T: ?Sized + Pun, F: Fields>(
  ptr: *const T,
) -> bool {
  // `None` for a field that is not restricted, of which this function is never called, though
  // `validate_fields`, which calls it, compiles it for every field.
  let Some((offset, spec)) = (const {
    match F::FIELD {
      Some(field) => match field.restriction() {
        Some(spec) => Some((field.offset(), spec)),
        None => None,
      },
      None => None,
    }
  }) else {
    return true;
  };
  // SAFETY: `ptr` points to the start of a `T` that is valid for reads, which has the field at
  // `offset`, by contract on the caller, so `add` stays within it. A restricted field is a scalar
  // leaf, read only if it is marked, so its bytes are initialized, as `Spec::matches` requires.
  (const { !C::MARKS.any(<F::Path<P> as Path>::LEAF, 1) })
    || unsafe { spec.matches(ptr.cast::<u8>().add(offset)) }
}

/// Returns whether `C` marks a rule of `T` at the place `P`.
const fn rules_marked<C: Checks, P: Path, T: ?Sized + Pun>() -> bool {
  C::MARKS.any(P::LEAF + T::LAYOUT.rule_leaf(0), T::LAYOUT.rules().len())
}

/// Returns whether `C` marks the rule `r` of `T` at the place `P`, if there is one.
const fn rule_marked<C: Checks, P: Path, T: ?Sized + Pun>(r: usize) -> bool {
  r < T::LAYOUT.rules().len() && C::MARKS.any(P::LEAF + T::LAYOUT.rule_leaf(r), 1)
}

/// Returns whether the rule `r` of `T` is an aim at the cursor that a later marked one needs.
const fn step_needed<C: Checks, P: Path, T: ?Sized + Pun>(r: usize) -> bool {
  let rules = T::LAYOUT.rules();
  if r >= rules.len() || !rules[r].at_cursor() {
    return false;
  }
  let mut i = r + 1;
  while i < rules.len() {
    if rules[i].at_cursor() && rule_marked::<C, P, T>(i) {
      return true;
    }
    i += 1;
  }
  false
}

/// Returns where the struct at `ptr` does not meet the rules of `T` that `C` marks at the place `P`
/// ([`Fault`]): the struct, or where a pointee of its eager aims is not valid.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `ptr` is valid for reads of a `T`, not necessarily aligned.
/// - The bytes of that `T` that its rules read are initialized: those of the fields that the rules
///   load and, if one of the rules reads bytes by offset ([`Layout::rules_read_bytes`]), all of
///   them, padding included.
/// - If `T` has an aim at a stored place, the `T` is within the bytes of `input`, which are valid
///   for reads and initialized.
///
/// # Compile-time errors
///
/// An instance compiles only if `T::Rules` lists the rules of `T` ([`listed`]).
///
/// [`Layout::rules_read_bytes`]: layout::Layout::rules_read_bytes
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn check_rules<C: Checks, P: Path, T: ?Sized + Pun>(
  ptr: *const T,
  input: &mut Input,
) -> Fault {
  const { RulesOf::<T>::LISTED };
  let (len, tail, size) = tail_of(ptr);
  let head = const { T::LAYOUT.tail_shape().start };
  // SAFETY: `tail_of` returns `size`, the extent of the `T` at `ptr`, which is at most its size,
  // and the tail of `tail` bytes starts at `head`, so `head + tail <= size`. That `T` is valid for
  // reads, so its first `size` bytes are, the bytes that its rules read are initialized, and it is
  // within `input` if it has an aim at a stored place, by contract on the caller, as
  // `check_listed` requires.
  unsafe { check_listed::<C, P, T, T::Rules>(ptr.cast(), size, (head, tail), len, 0, input) }
}

/// Returns where the struct at `base`, of `size` bytes, does not meet the rules from `L` on that
/// `C` marks at the place `P` ([`Fault`]). Its tail is the `tail` bytes from `head`, of `len`
/// elements, and the aims at the cursor before `L` end at `cursor`.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `base` is valid for reads of the `size` bytes of a `T`.
/// - `head + tail <= size` and `cursor <= tail`.
/// - The bytes of that `T` that its rules read are initialized, as [`check_rules`] requires, and so
///   are the bytes of `input`, within which the `T` is if it has an aim at a stored place.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn check_listed<C: Checks, P: Path, T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  (head, tail): (usize, usize),
  len: usize,
  cursor: usize,
  input: &mut Input,
) -> Fault {
  if const { L::RULE == usize::MAX } {
    return VALID;
  }
  // Whether the rule is an aim, and what the value of its expression must be. These are constants,
  // since a copy of the rule would stay on the stack while a pointee is checked, in a build without
  // optimizations. The end of the list has no rule, and is not reached here.
  let (aim, wanted) = const {
    match T::LAYOUT.rule(L::RULE) {
      Some(Rule::Aim(_)) => (true, Wanted::NotZero),
      Some(Rule::Size(_)) => (false, Wanted::Size),
      Some(Rule::Len(_)) => (false, Wanted::Len),
      Some(Rule::Assert(_)) | None => (false, Wanted::NotZero),
    }
  };
  let cursor = if const { !rule_marked::<C, P, T>(L::RULE) } {
    if const { !step_needed::<C, P, T>(L::RULE) } {
      cursor
    } else {
      // SAFETY: The requirements of `cursor_step` are those of this call.
      match unsafe { cursor_step::<T, L, true>(base, size, (head, tail), cursor) } {
        Some(Step { end, .. }) => end,
        None => return base,
      }
    }
  } else if aim {
    // An aim at the cursor, whose pointee must fit in the tail, or at a stored place. The pointee
    // of an eager aim is checked in `check_next` or `check_stored`, and an aim at a stored place is
    // eager.
    let next = const {
      let () = AimOf::<T, L>::CHECKED;
      matches!(T::LAYOUT.rule(L::RULE), Some(Rule::Aim(Aim { start: Start::Next(_), .. })))
    };
    if next {
      // SAFETY: The requirements of `check_next` are those of this call.
      match unsafe { check_next::<C, T, L>(base, size, (head, tail), cursor, input) } {
        Ok(cursor) => cursor,
        Err(fault) => return fault,
      }
    } else {
      // SAFETY: The requirements of `check_stored` are those of this call.
      let fault = unsafe { check_stored::<C, T, L>(base, size, input) };
      if !fault.is_null() {
        return fault;
      }
      cursor
    }
  } else {
    // SAFETY: `InRule<T, L>` is the rule `L::RULE` of `T`, whose expression is `L::Expr`. `base`
    // is valid for reads of the `size` bytes of a `T`, which cover its sized fields, and the
    // bytes that the rule reads are initialized, by contract on the caller. This is what `eval`
    // requires.
    let Some(value) = (unsafe { eval::<InRule<T, L>, L::Expr>(base, size) }) else {
      return base;
    };
    let holds = match wanted {
      Wanted::Size => value == size as u128,
      Wanted::Len => value == len as u128,
      Wanted::NotZero => value != 0,
    };
    if !holds {
      return base;
    }
    cursor
  };
  // SAFETY: `cursor <= tail`: an aim at the cursor moves it to at most `tail`. The other
  // requirements of the call for the next rules are those of this call.
  unsafe { check_listed::<C, P, T, L::Next>(base, size, (head, tail), len, cursor, input) }
}

/// The rules of `T`, whose list is asserted once, so that a refusal is reported once.
struct RulesOf<T: ?Sized>(PhantomData<T>);

impl<T: ?Sized + Pun> RulesOf<T> {
  /// `T::Rules` lists the rules of `T` ([`listed`]).
  const LISTED: () = assert!(listed::<T, T::Rules>(0), "not the rules of the struct");
}

/// What the value of a rule must be.
#[derive(Clone, Copy)]
enum Wanted {
  /// The size of the value (`size`).
  Size,
  /// The length of its tail (`len`).
  Len,
  /// Not zero (`assert`).
  NotZero,
}

/// Returns the cursor after the aim at the cursor `L` of the struct `T` at `base`, or where it
/// fails ([`Fault`]). Out of line without optimizations, so that the frames of the recursion do not
/// hold its locals.
///
/// # Safety
///
/// The caller must ensure the requirements of [`check_listed`].
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(debug_assertions, inline(never))]
const unsafe fn check_next<C: Checks, T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  (head, tail): (usize, usize),
  cursor: usize,
  input: &mut Input,
) -> Result<usize, Fault> {
  let (eager, align) = const {
    match T::LAYOUT.rule(L::RULE) {
      Some(Rule::Aim(aim)) => (matches!(aim.check(), Check::Eager), aim.align),
      _ => (false, 1),
    }
  };
  // SAFETY: The requirements of `cursor_step` are those of this call.
  let Some(Step { value, end, len, .. }) =
    (unsafe { cursor_step::<T, L, true>(base, size, (head, tail), cursor) })
  else {
    return Err(base);
  };
  if !eager {
    return Ok(end);
  }
  // SAFETY: `value <= head + tail <= size` (`cursor_step`), within the bytes of the `T`.
  let addr = unsafe { base.add(value) };
  // An eager pointee is aligned for its type, which its read relies on, and has a size that its
  // type has.
  let Some(len) = len else { return Err(base) };
  if !aligned(addr, align) {
    return Err(base);
  }
  // SAFETY: The value of the pointee is at `addr` with the length `len`, and its prefix before it,
  // within the bytes of the `T` (`cursor_step`), which are valid for reads and initialized, by
  // contract on the caller, and within those of `input` if the `T` is, as `check_placed` requires.
  let fault = unsafe { check_placed::<C, L::Pointee>(addr, len, input) };
  if fault.is_null() { Ok(end) } else { Err(fault) }
}

/// Returns where the pointee of the eager aim at a stored place `L` of the struct `T` at `base` is
/// not valid ([`Fault`]): `base` where the aim leads to no pointee that fits ([`find_stored`]).
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `base` is valid for reads of the `size` bytes of a `T`, within the bytes of `input`.
/// - The bytes that its rules read are initialized.
/// - The bytes of `input` are in one allocation, valid for reads and initialized.
const unsafe fn check_stored<C: Checks, T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  input: &mut Input,
) -> Fault {
  let (before, shared) = const {
    let shared = matches!(T::LAYOUT.rule(L::RULE), Some(Rule::Aim(aim)) if aim.shared);
    (size_of::<<L::Pointee as Pointee>::Prefix>(), shared && !C::SHARED)
  };
  if shared {
    // SAFETY: The requirements of `check_shared` are those of this call.
    return unsafe { check_shared::<T, L>(base, size, input) };
  }
  // SAFETY: The requirements of `find_stored` are those of this call.
  let Some((to, wanted)) = (unsafe { find_stored::<T, L>(base, size, input) }) else {
    return base;
  };
  // SAFETY: `before <= to <= input.len` (`find_stored`), so `add` stays within the bytes of
  // `input`, in one allocation, and so does `sub`.
  let (addr, start) = unsafe { (input.start.add(to), input.start.add(to - before)) };
  if before > 0 {
    // SAFETY: The `before` bytes of the prefix are at `start`, within the bytes of `input`, which
    // are valid for reads and initialized, as `validate` requires, and `C::Whole` marks every part.
    let fault =
      unsafe { validate::<C::Whole, Root, <L::Pointee as Pointee>::Prefix>(start.cast(), input) };
    if !fault.is_null() {
      return fault;
    }
  }
  // SAFETY: The `input.len - to` bytes at `addr` are the end of the bytes of `input`, which are
  // valid for reads and initialized, and the prefix of the pointee is before them, as `measure`
  // requires. The size of the value is at most these bytes, so `to + size` does not overflow.
  let Some((Some(len), size)) = (unsafe { measure::<L::Pointee>(wanted, addr, input.len - to) })
  else {
    return base;
  };
  // What a shared aim reaches is claimed by nothing, and takes its size from the budget of bytes,
  // since other aims may reach it.
  if const { C::SHARED } {
    input.end_window(to - before, const { C::LOOP.some() });
    // SAFETY: As below.
    return unsafe { check_value::<C, L::Pointee, true, true>(addr, (len, size), input) };
  }
  if !input.claim(to - before, to + size, const { C::LOOP.some() }) {
    return base;
  }
  // SAFETY: The value is at `addr` with the length `len`, within the bytes of `input`, which are
  // valid for reads and initialized, as `check_value` requires.
  unsafe { check_value::<C, L::Pointee, true, false>(addr, (len, size), input) }
}

/// Returns where what the shared aim `L` of the struct `T` at `base` reaches is not valid
/// ([`Fault`]), in a check of its own over all the bytes. Its loops are its own, since those of the
/// check that found the aim would claim what they take, and it nests no other such check. It gives
/// back what is left of the budget, so that a cycle through shared aims ends.
///
/// # Safety
///
/// The caller must ensure the requirements of [`check_stored`].
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn check_shared<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  input: &mut Input,
) -> Fault {
  let mut shared = Input {
    loops: core::ptr::null_mut(),
    cursor: 0,
    hi: input.len,
    open: core::ptr::null_mut(),
    ..*input
  };
  // SAFETY: `shared` spans the bytes of `input`, so the requirements of `check_stored` are those of
  // this call. With `Shared`, it does not come back here.
  let fault = unsafe { check_stored::<Shared, T, L>(base, size, &mut shared) };
  (input.budget, input.limit) = (shared.budget, shared.limit);
  fault
}

/// Returns where the value of the pointee of the aim at a stored place `L` is, from the start of
/// `input`, and its [`Size`], if it is within the bytes, after its prefix ([`stored_at`]), aligned,
/// and its sized part fits.
///
/// # Safety
///
/// The caller must ensure the requirements of [`check_stored`].
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(debug_assertions, inline(never))]
const unsafe fn find_stored<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  input: &Input,
) -> Option<(usize, Size)> {
  let (align, head) = const {
    let align = match T::LAYOUT.rule(L::RULE) {
      Some(Rule::Aim(aim)) => aim.align,
      _ => 1,
    };
    (align, <<L::Pointee as Pointee>::Value as Pun>::LAYOUT.head())
  };
  // SAFETY: The requirements of `stored_at` are those of this call.
  let Some((to, wanted)) = (unsafe { stored_at::<T, L>(base, size, input) }) else {
    return None;
  };
  // SAFETY: `to <= input.len` (`stored_at`), so `add` stays within the bytes of `input`, in one
  // allocation.
  let addr = unsafe { input.start.add(to) };
  if !aligned(addr, align) || input.len - to < head {
    return None;
  }
  Some((to, wanted))
}

/// Returns where the pointee `P` of an eager aim at the cursor, at `addr` with the tail length
/// `len`, is not valid ([`Fault`]). It claims nothing, so it never waits for a loop, which would
/// give it a window without a claim.
///
/// # Safety
///
/// The caller must ensure that the `P` at `addr` with that length, and its prefix before it, are
/// within the bytes of `input` or of a value within them, which are in one allocation, valid for
/// reads and initialized.
const unsafe fn check_placed<C: Checks, P: ?Sized + Pointee>(
  addr: *const u8,
  len: usize,
  input: &mut Input,
) -> Fault {
  let before = const { size_of::<P::Prefix>() };
  let start = addr.wrapping_sub(before);
  if before > 0 {
    // SAFETY: The `before` bytes of the prefix are at `start`, within the bytes of `input` or of a
    // value within them, which are valid for reads and initialized, as `validate` requires, and
    // `C::Whole` marks every part.
    let fault = unsafe { validate::<C::Whole, Root, P::Prefix>(start.cast(), input) };
    if !fault.is_null() {
      return fault;
    }
  }
  // The value exists in the bytes: its size does not overflow.
  let Some(size) = const { <P::Value as Pun>::LAYOUT }.size_of_val(len) else { return addr };
  // The pointees at the cursor of a struct share no byte, and lie within it: each is checked once
  // for each check of the struct, so it takes nothing from the budget.
  // SAFETY: The requirements of `check_value` are those of this call.
  unsafe { check_value::<C, P, false, false>(addr, (len, size), input) }
}

/// Returns where the value of the pointee `P` at `addr`, of tail length `len` and size `size`, is
/// not valid ([`Fault`]).
///
/// If its type holds an eager aim and has an identity, and it may wait (`WAITS`: just claimed, or
/// within what a shared aim reaches, where nothing is claimed), it waits for the loop of its type
/// ([`waits`]): in a value of a loop, where its parts are not left, as a chain link past
/// [`IN_PLACE`] parts, or where a `const` would leave no frame for that loop ([`in_place`]).
///
/// # Safety
///
/// The caller must ensure that the value of `P` at `addr` with that length is within the bytes of
/// `input` or of a value within them, which are in one allocation, valid for reads and initialized.
const unsafe fn check_value<
  C: Checks,
  P: ?Sized + Pointee,
  const WAITS: bool,
  const SPENDS: bool,
>(
  addr: *const u8,
  (len, size): (usize, usize),
  input: &mut Input,
) -> Fault {
  let (before, parts, nested) = const {
    let parts = parts::<P>();
    (size_of::<P::Prefix>(), parts, parts.saturating_add(AIM_PARTS - in_place::<C, P>()))
  };
  let value = ptr::from_raw_parts::<P::Value>(addr, len);
  // An empty slice holds no aim, whatever its elements hold, and is checked in place at once. A
  // pointee waits for a loop in a value of a loop, or, in place, past `in_place` parts: where its
  // parts are not left, it is compared with `parts`, as `Input::nest` compares it below, so that
  // the optimizer drops that comparison, which the check of each element of a list made otherwise.
  let is_empty = const { matches!(<P::Value as Pun>::LAYOUT.kind, Kind::Slice(_)) } && len == 0;
  // A pointee that was claimed takes nothing from the budget of bytes: its claim moved the cursor
  // forward, which bounds the claims. One at the cursor is within the bytes of its struct, which
  // no other pointee at the cursor shares. One of no byte moved nothing: it takes 1 if it holds an
  // eager aim, as pointees of no byte may nest each other at any width (`Input::spends`), and
  // nothing otherwise, since it nests no other pointee.
  let bytes = size.saturating_add(before);
  let spends = if bytes == 0 { !is_empty && const { holds_aims::<P>() } } else { SPENDS };
  if spends && !input.spends(bytes) {
    return addr;
  }
  if const { WAITS && loops::<P>() }
    && !is_empty
    && (const { C::LOOP.some() }
      || input.parts < if const { in_place::<C, P>() < AIM_PARTS } { nested } else { parts })
  {
    // SAFETY: The requirements of `waits` are those of this call, and a pointee that waits was
    // claimed just before, or nothing is claimed in this check (`WAITS`).
    return unsafe { waits::<C, P>(addr, len, input) };
  }
  // An empty slice has no part to check, so that no check of it is called where a check of its
  // type is not inlined, as for the leaves of a tree.
  if is_empty {
    return VALID;
  }
  // A pointee that holds no eager aim nests the check of no other pointee: its check is as deep as
  // its own parts, a constant of its type, as the check of a value at the top of the bytes is, so
  // it takes no parts. Counting them stopped a chain of values, each with a list of numbers, where
  // the last value fitted in the parts and its list did not.
  let parts = if const { !holds_aims::<P>() } { 0 } else { parts };
  if !input.nest(parts) {
    return addr;
  }
  // Every part of the value is checked: with `C::Whole`, or with `All` where it holds no eager
  // aim, whatever the loop, so that a value without pointees has one instance of its check, or with
  // `InPlace` for a link of a chain. Each is a call of `validate` from here, which takes no frame
  // between them in a `const` (`in_place`).
  // SAFETY: The value of `P` at `addr` is within the bytes of `input` or of a value within them,
  // which are valid for reads and initialized, by contract on the caller, so every byte that a
  // check reads is. These are the requirements of `validate`, which each of these checks marks
  // every part for, and the pointees of its aims are within `input` too.
  let fault = unsafe {
    if const { !C::SHARED && !holds_aims::<P>() } {
      validate::<All, Root, P::Value>(value, input)
    } else if const { !C::SHARED && loops::<P>() && !C::LOOP.some() && links::<P>() } {
      validate::<InPlace<P>, Root, P::Value>(value, input)
    } else {
      validate::<C::Whole, Root, P::Value>(value, input)
    }
  };
  input.leave(parts);
  fault
}

/// Returns whether a pointee of `P` may wait for a loop: its type holds an eager aim and has an
/// identity.
const fn loops<P: ?Sized + Pointee>() -> bool {
  holds_aims::<P>() && P::POINTEE_ID.known()
}

/// Returns whether the pointee `P`, checked with `C`, is a chain link nested in another.
const fn chained<C: Checks, P: ?Sized + Pointee>() -> bool {
  C::MARK.is(&Looped::<P>::LOOP) && links::<P>()
}

/// Returns whether a value of `P`, with its prefix, holds one eager aim at most, as a chain link
/// does.
const fn links<P: ?Sized + Pointee>() -> bool {
  <P::Value as Pun>::LAYOUT
    .most_eager_aims()
    .saturating_add(<P::Prefix as Pun>::LAYOUT.most_eager_aims())
    <= 1
}

/// Returns how many layout parts a check with `C` nests in place before a pointee of `P` waits for
/// its loop: [`IN_PLACE`] for a chain link, [`AIM_PARTS`] otherwise, and, if a `const` may check it
/// ([`aligned`]), no more than the values of `P` that fit in [`FRAMES`] less [`RESERVED`].
const fn in_place<C: Checks, P: ?Sized + Pointee>() -> usize {
  let kept = if chained::<C, P>() { IN_PLACE } else { AIM_PARTS };
  if P::POINTEE_ALIGN > 1 {
    return kept;
  }
  // A value that nests no pointee that holds an eager aim nests no frames either.
  let level = level::<P>();
  if level == 0 {
    return kept;
  }
  let room = (FRAMES - RESERVED).saturating_sub(looped::<P>() + frames::<P::Value>().1);
  let fit = (room / level).saturating_mul(parts::<P>());
  if fit < kept { fit } else { kept }
}

/// Returns the counts of frames of a check in a `const` for `P` ([`crate::hook::frames`]).
#[cfg(feature = "verdict")]
pub const fn model<P: ?Sized + Pointee>() -> crate::hook::Frames {
  let (parts, mut used, mut nested) = (parts::<P>(), 0, 0);
  loop {
    // The first one is found in the value at the top, and the others, if they are links of a
    // chain, in a value checked with `InPlace`.
    let room =
      if nested > 0 && links::<P>() { in_place::<InPlace<P>, P>() } else { in_place::<All, P>() };
    if parts == 0 || used + parts > room {
      break;
    }
    (used, nested) = (used + parts, nested + 1);
  }
  crate::hook::Frames {
    level: level::<P>(),
    looped: looped::<P>(),
    deepest: frames::<P::Value>().1,
    parts,
    nested,
    reserved: RESERVED,
    caller: CALLER,
  }
}

/// Returns the frames from the check of `P` in place to that of its deepest pointee that holds an
/// eager aim, one less through a prefix, checked next to its value.
const fn level<P: ?Sized + Pointee>() -> usize {
  frames::<P::Value>().0 + frames::<P::Prefix>().0.saturating_sub(1)
}

/// Returns [`level`] for `P` in a loop: 3 more, for [`waits`], [`start`] and [`run`].
const fn looped<P: ?Sized + Pointee>() -> usize {
  level::<P>() + 3
}

/// Returns the layout parts of the value and the prefix of `P`, at most half of [`AIM_PARTS`], so
/// that a value of a type with more is checked too, and one within it.
const fn parts<P: ?Sized + Pointee>() -> usize {
  let parts = <P::Value as Pun>::LAYOUT.parts().saturating_add(<P::Prefix as Pun>::LAYOUT.parts());
  if parts < AIM_PARTS / 2 { parts } else { AIM_PARTS / 2 }
}

/// Returns the frames of evaluation of the check of a value of `T`, its [`validate`] included, to
/// its deepest pointee that holds an eager aim, or 0, and to its deepest call. These functions
/// follow the calls of the validation, and `tests/frames.rs` of `puns-model` compares them with
/// `rustc`. A pointee that holds an eager aim but has no identity is checked in place, as deep as
/// the parts allow, and only its [`check_value`] is counted.
///
/// The calls counted are [`validate`] of each part, [`validate_elems`], [`validate_fields`],
/// [`validate_enum`], [`validate_variants`], [`validate_union`], [`validate_variant`],
/// [`check_rules`] and [`check_listed`] for each item of their lists, the evaluation of each
/// expression down to the [`steps`] that applies an operation ([`steps_frames`]), what places,
/// measures and checks the pointee of each aim ([`aim_deepest`]), the check of the value of a
/// pointee that holds no eager aim, and [`waits`] for one that does. What these calls call takes no
/// more than [`RESERVED`].
const fn frames<T: ?Sized + Pun>() -> (usize, usize) {
  match T::LAYOUT.shape() {
    Shape::Scalar(_) | Shape::Pattern(_) => (0, 1),
    // `validate`, then `validate_elems`.
    Shape::Array(_) | Shape::Slice => below(2, frames::<T::Elem>()),
    // `validate`, then `validate_fields` for each field, and `check_rules` then `check_listed` for
    // each rule.
    Shape::Struct => deeper(fields_frames::<T::Fields>(2), rules_frames::<T, T::Rules>(3)),
    // `validate`, then `validate_union` for each field of a union, which holds no eager aim
    // (`Layout::union`), or `validate_enum`, then `validate_variants` for each variant.
    Shape::Enum(layout) => variants_frames::<T::Variants>(if layout.union { 2 } else { 3 }),
  }
}

/// Returns [`frames`] through the field `F` and those after it, from `at` frames deep.
const fn fields_frames<F: Fields>(at: usize) -> (usize, usize) {
  /// The frames of the field `$F`, `$rest` for those after it.
  macro_rules! field_frames {
    ($F:ty, $rest:expr) => {
      match <$F as Fields>::FIELD {
        None => (0, at),
        // A scalar, checked by `validate_restricted`, which `RESERVED` counts.
        Some(field) if field.restriction().is_some() => deeper((0, at), $rest),
        Some(_) => deeper(below(at, frames::<<$F as Fields>::Type>()), $rest),
      }
    };
  }
  // The four fields that one instance of `validate_fields` checks.
  field_frames!(
    F,
    field_frames!(
      F::Next,
      field_frames!(
        <F::Next as Fields>::Next,
        field_frames!(
          <<F::Next as Fields>::Next as Fields>::Next,
          fields_frames::<<<<F::Next as Fields>::Next as Fields>::Next as Fields>::Next>(at + 1)
        )
      )
    )
  )
}

/// Returns [`frames`] through the variant `V` and those after it, from `at` frames deep.
const fn variants_frames<V: Variants>(at: usize) -> (usize, usize) {
  if V::TAG.is_none() {
    return (0, at);
  }
  let this = if inhabited::<V::Fields>() { fields_frames::<V::Fields>(at + 2) } else { (0, at) };
  deeper(this, variants_frames::<V::Next>(at + 1))
}

/// Returns [`frames`] through the rule `L` of `T` and those after it, from `at` frames deep,
/// counting [`check_shared`] for every shared aim.
const fn rules_frames<T: ?Sized + Pun, L: Rules>(at: usize) -> (usize, usize) {
  if L::RULE == usize::MAX {
    return (0, at);
  }
  let this = match T::LAYOUT.rule(L::RULE) {
    Some(Rule::Size(_) | Rule::Len(_) | Rule::Assert(_)) => (0, at + evaluated::<L::Expr>()),
    Some(Rule::Aim(aim)) => {
      let pointee = if matches!(aim.check(), Check::Eager) && holds_aims::<L::Pointee>() {
        at + shared_frames(&aim) + if matches!(aim.start, Start::Next(_)) { 3 } else { 2 }
      } else {
        0
      };
      (pointee, at + aim_deepest::<L>(&aim))
    }
    None => (0, at),
  };
  deeper(this, rules_frames::<T, L::Next>(at + 1))
}

/// Returns the frames below the [`check_listed`] of the aim `L`.
///
/// At a stored place: [`check_stored`], and for a shared aim [`check_shared`] and [`check_stored`]
/// again, then [`find_stored`], [`stored_at`], [`value_of`], [`pointer_at`] and the expression of
/// the place, or [`stored_at`] and that of the extent; [`measure`]; the check of the prefix;
/// [`check_value`]. At the cursor: [`check_next`], then [`cursor_step`], the expression of the
/// extent or [`measure`]; and, for an eager aim, [`check_placed`], then the prefix or
/// [`check_value`].
const fn aim_deepest<L: Rules>(aim: &Aim) -> usize {
  let extent = match aim.extent {
    Extent::Length(_) | Extent::Bytes(_) => evaluated::<L::Extent>(),
    Extent::Pointee | Extent::Rest => 0,
  };
  let measured = 1 + measuring::<L::Pointee>(aim);
  let before = <<L::Pointee as Pointee>::Prefix as Pun>::LAYOUT;
  let prefix = if before.size() > 0 { frames::<<L::Pointee as Pointee>::Prefix>().1 } else { 0 };
  let checked = pointee_deepest::<L::Pointee>();
  match aim.start {
    Start::Stored(_) => {
      let found = most(4 + evaluated::<L::Expr>(), 2 + extent);
      1 + shared_frames(aim) + most(found, most(measured, most(prefix, checked)))
    }
    Start::Next(Check::Eager) => 1 + most(1 + most(extent, measured), 1 + most(prefix, checked)),
    Start::Next(Check::Lazy) => 2 + most(extent, measured),
  }
}

/// Returns the frames of [`length`] below [`measure`] for the pointee `P` of `aim`.
const fn measuring<P: ?Sized + Pointee>(aim: &Aim) -> usize {
  let layout = <P::Value as Pun>::LAYOUT;
  match aim.extent {
    _ if !layout.is_unsized() => 0,
    Extent::Pointee if P::LENGTH.is_none() => length_frames::<P::Value>(),
    // Through `sized_as` and `counted`.
    Extent::Bytes(_) | Extent::Rest if layout.stride() == 0 && counts::<P::Value>() => {
      2 + length_frames::<P::Value>()
    }
    _ => 0,
  }
}

/// Returns the frames of [`length`] for `T`, to the deepest [`steps`] of its length rule.
const fn length_frames<T: ?Sized + Pun>() -> usize {
  let own = match T::LAYOUT.length_rule() {
    Some(rule) => rule.base == 0 && sizing::<T, T::Rules>() != usize::MAX,
    // `length` is called for a type that stores its length only (`Aim::new`).
    None => return 1,
  };
  if own {
    1 + length_listed_frames::<T, T::Rules>()
  } else {
    1 + length_frames::<<<T::Fields as Fields>::Last as Fields>::Type>()
  }
}

/// Returns the frames of [`length_listed`] from the rule `L` of `T`.
const fn length_listed_frames<T: ?Sized + Pun, L: Rules>() -> usize {
  match T::LAYOUT.rule(L::RULE) {
    _ if L::RULE == usize::MAX => 1,
    Some(Rule::Size(_) | Rule::Len(_)) => 1 + evaluated::<L::Expr>(),
    _ => 1 + length_listed_frames::<T, L::Next>(),
  }
}

/// Returns the frames of the check of `P` in a loop, from its [`check_value`].
const fn pointee_deepest<P: ?Sized + Pointee>() -> usize {
  if !holds_aims::<P>() {
    1 + frames::<P::Value>().1
  } else if loops::<P>() {
    2
  } else {
    1
  }
}

/// Returns the frames of [`check_shared`] and [`check_stored`] again for a shared `aim`.
const fn shared_frames(aim: &Aim) -> usize {
  if aim.shared { 2 } else { 0 }
}

/// Returns the frames of [`eval`] and [`steps`] for the operations `S`.
const fn evaluated<S: Steps>() -> usize {
  1 + steps_frames::<S>()
}

/// Returns the frames of [`steps`] for the operations `S`.
const fn steps_frames<S: Steps>() -> usize {
  match S::KIND {
    TWO => 1 + most(steps_frames::<S::A>(), steps_frames::<S::B>()),
    WALK => 2 + most(steps_frames::<S::Cond>(), steps_frames::<S::Then>()),
    _ => 1,
  }
}

/// Returns the frames of [`frames`], `above` more.
const fn below(above: usize, (pointee, deepest): (usize, usize)) -> (usize, usize) {
  (if pointee == 0 { 0 } else { above + pointee }, above + deepest)
}

const fn most(a: usize, b: usize) -> usize {
  if a > b { a } else { b }
}

const fn deeper(a: (usize, usize), b: (usize, usize)) -> (usize, usize) {
  (most(a.0, b.0), most(a.1, b.1))
}

/// Returns whether `P` holds an eager aim, in its value or its prefix.
const fn holds_aims<P: ?Sized + Pointee>() -> bool {
  <P::Value as Pun>::LAYOUT.holds_eager_aims() || <P::Prefix as Pun>::LAYOUT.holds_eager_aims()
}

/// Returns where the pointee of type `P` at `value`, found by a check with `C`, is not valid
/// ([`Fault`]): it waits for the loop of its type, or starts the first loop ([`start`]). What is out
/// of line is called last, with the pointee in registers, so that the check of a chain link has no
/// frame.
///
/// # Safety
///
/// The caller must ensure the requirements of [`check_value`] for the pointee, the last claim of
/// the check, and that a loop runs only if `C` checks a value of the innermost loop (`C::LOOP`).
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn waits<C: Checks, P: ?Sized + Pointee>(
  value: *const u8,
  len: usize,
  input: &mut Input,
) -> Fault {
  // A loop runs only where a value of a loop is checked, with `Looped`, which the checks within it
  // keep, so whether one runs is a constant.
  if const { !C::LOOP.some() } {
    // SAFETY: No loop runs, and the requirements of `start` for the pointee are those of this
    // call.
    return unsafe { start::<P, C::Loop<P>>(value, len, input.len, input) };
  }
  // The types of `P` and of the loop are constants, so that the check of a value of a loop compares
  // nothing to put a pointee of its type in it.
  if const { !C::LOOP.is(&Looped::<P>::LOOP) } {
    // SAFETY: The requirements of `waits_below` are those of this call.
    return unsafe { waits_below::<C, P>(value, len, input) };
  }
  let loops = input.loops;
  // SAFETY: A loop runs, so `loops` points to the loops of the check, in the frame of `start`, which
  // nothing else uses while this runs. The innermost one is that of `P`, as `put` requires.
  unsafe {
    if !(*loops).next.value.is_null() {
      return put::<P, C::Loop<P>>((*loops).running, value, len, input);
    }
    (*loops).next = Waiting::new(value, len);
    input.open = &raw mut (*loops).next.hi;
  }
  VALID
}

/// Returns where the pointee of type `P` at `value` is not valid ([`Fault`]), where another loop is
/// the innermost one: it waits for the loop of its type, if one runs below, or starts one.
///
/// # Safety
///
/// The caller must ensure the requirements of [`check_value`] for the pointee, the last claim of
/// the check, and that a loop runs, whose value `C` checks.
#[inline(never)]
const unsafe fn waits_below<C: Checks, P: ?Sized + Pointee>(
  value: *const u8,
  len: usize,
  input: &mut Input,
) -> Fault {
  let of = const { &Looped::<P>::LOOP };
  // SAFETY: A loop runs, so `loops` points to the loops of the check, in the frame of `start`, and
  // each loop that runs is in the frame of its `run`, with the one below it as its `outer`. Nothing
  // else uses them while this runs. The requirements of `run` and `put` are those of this call.
  unsafe {
    let mut at = (*input.loops).running;
    while !at.is_null() && !(*at).of.is(of) {
      at = (*at).outer;
    }
    if at.is_null() {
      run::<P, C::Loop<P>>(Waiting::new(value, len), input)
    } else {
      put::<P, C::Loop<P>>(at, value, len, input)
    }
  }
}

/// Puts the pointee of type `P` at `value` on top of the entries of the loop `of`, or in the place of
/// an entry that it checks first where they are full ([`make_room`]), and returns where that one is
/// not valid ([`Fault`]). The pointee is passed in registers: written to the stack in parts and read
/// back whole, it would wait for these writes.
///
/// # Safety
///
/// The caller must ensure that `of` is the loop of `P` that runs, in the frame of its [`run`],
/// which nothing else uses while this runs, and that the pointee is the last claim of the check.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn put<P: ?Sized + Pointee, L: Checks>(
  of: *mut Running,
  value: *const u8,
  len: usize,
  input: &mut Input,
) -> Fault {
  // SAFETY: `of` is a loop that runs, by contract on the caller, and `waiting < WAITING` where an
  // entry is written, so it is within the entries.
  unsafe {
    let waiting = (*of).waiting;
    if waiting == WAITING {
      return make_room::<P, L>(of, value, len, input);
    }
    let entry = Running::entries(of).add(waiting);
    entry.write(Waiting::new(value, len));
    (*of).waiting = waiting + 1;
    input.open = &raw mut (*entry).hi;
  }
  VALID
}

/// Returns where an entry of the loop `of`, whose entries are full, is not valid ([`Fault`]),
/// checked at once, in loops of its own, and puts the pointee at `value` in its place.
///
/// It takes an entry of a small window, the last one or the smallest. The windows of the entries
/// share no byte, so the smallest has at most a [`SPLIT`]th of the bytes that these loops check, and
/// the loops that this nests are as deep as the logarithm of the bytes, whatever the data. An entry
/// whose window is not known yet is not taken: each loop that runs keeps one at most.
///
/// In a check that claims nothing, the windows are those that the claims would have, which hold for
/// pointees in the order of a copy only. In another order, any entry may be taken, and the check
/// stops at a limit where these loops nest past that logarithm.
///
/// # Safety
///
/// The caller must ensure the requirements of [`put`].
#[cold]
#[inline(never)]
const unsafe fn make_room<P: ?Sized + Pointee, L: Checks>(
  of: *mut Running,
  value: *const u8,
  len: usize,
  input: &mut Input,
) -> Fault {
  // SAFETY: `of` is a loop that runs, by contract on the caller, whose entries were all written.
  // Each holds a pointee within the bytes of `input`, in one allocation, at or after their start,
  // as `offset_from_unsigned` requires.
  let (entry, first, from, span) = unsafe {
    let (entries, span) = (Running::entries(of), (*input.loops).span / SPLIT);
    // The last entry first: it is often the one put last, whose window is small, so that few calls
    // look at every entry.
    let mut entry = entries.add(WAITING - 1);
    let mut from = (*entry).value.offset_from_unsigned(input.start);
    let (mut least, mut i) = ((*entry).hi.wrapping_sub(from), WAITING - 1);
    while least > span && i > 0 {
      i -= 1;
      let at = (*entries.add(i)).value.offset_from_unsigned(input.start);
      let window = (*entries.add(i)).hi.wrapping_sub(at);
      if window < least {
        (entry, from, least) = (entries.add(i), at, window);
      }
    }
    (entry, entry.read(), from, span)
  };
  if span == 0 || const { !L::SHARED } && first.hi >= Waiting::TAIL {
    input.limit = true;
    return value;
  }
  let Some(size) = const { <P::Value as Pun>::LAYOUT }.size_of_val(first.len) else {
    // SAFETY: The size of the pointee was measured where it was claimed, and does not overflow.
    unsafe { core::hint::unreachable_unchecked() }
  };
  let mut inner = Input {
    loops: core::ptr::null_mut(),
    cursor: from + size,
    hi: first.hi,
    open: core::ptr::null_mut(),
    ..*input
  };
  // SAFETY: `inner` spans the bytes of `input`, and no loop runs in it. The pointee is a `P` within
  // them, as `put` wrote it, whose own pointees are claimed from its end, in its window.
  let fault = unsafe { start::<P, L>(first.value, first.len, span, &mut inner) };
  (input.budget, input.limit) = (inner.budget, inner.limit);
  // SAFETY: `entry` is an entry of `of`, as above, which the check of its pointee did not use.
  unsafe {
    entry.write(Waiting::new(value, len));
    input.open = &raw mut (*entry).hi;
  }
  if fault.is_null() && const { !L::SHARED } {
    fails(inner.cursor <= inner.hi, first.value)
  } else {
    fault
  }
}

/// A pointee that waits for the loop of its type ([`run`]).
#[derive(Clone, Copy)]
struct Waiting {
  /// Where its value starts, or null for no pointee.
  value: *const u8,
  len: usize,
  /// Where the claims of its pointees must end: the start of the next claim of the sequence that
  /// claimed it, the end of that sequence's window, [`Waiting::OPEN`] or [`Waiting::TAIL`].
  hi: usize,
}

impl Waiting {
  /// No pointee.
  const NONE: Self = Self { value: core::ptr::null(), len: 0, hi: 0 };

  /// The `hi` of a pointee while no claim follows its own: past any byte.
  const OPEN: usize = usize::MAX;

  /// The `hi` of the last claim of the sequence in which a loop started, while the loop checks other
  /// sequences: past any byte.
  const TAIL: usize = usize::MAX - 1;

  const fn new(value: *const u8, len: usize) -> Self {
    Self { value, len, hi: Self::OPEN }
  }
}

/// How many pointees may wait for one loop at once, but for the next one: 0.8 KiB on a 64-bit
/// target. A balanced tree of two pointees for each value keeps as many as it is deep.
const WAITING: usize = 32;

/// What [`make_room`] divides the bytes of a check by, for the loops that it nests: how many of the
/// [`WAITING`] entries have a window, where at most as many others, one for each loop that runs,
/// have none.
const SPLIT: usize = 16;

/// The loops of a check ([`run`]), in the frame of [`start`].
pub struct Loops {
  /// The innermost loop that runs, or null.
  running: *mut Running,
  /// The pointee that the innermost loop checks next, so that a chain takes no entry.
  next: Waiting,
  /// At most how many bytes the pointees of these loops may have in all.
  span: usize,
}

/// The type of a pointee, as a proof of an aim tells it (`Aim::equals`).
pub struct PointeeType {
  /// A hash of the identity, compared first.
  key: u64,
  /// The identity ([`Id::equals`]).
  id: &'static Id,
  /// The size of its value, without its tail.
  size: usize,
  /// The alignment of its value and its prefix.
  align: usize,
}

impl PointeeType {
  /// No type: [`Id::NONE`], which equals no identity.
  const NONE: Self = Self { key: 0, id: &Id::NONE, size: 0, align: 0 };

  const fn some(&self) -> bool {
    self.id.known()
  }

  const fn is(&self, other: &Self) -> bool {
    self.key == other.key
      && self.size == other.size
      && self.align == other.align
      && self.id.equals(other.id)
  }
}

/// A loop that runs, in the frame of its [`run`], with the pointees that wait for it.
struct Running {
  of: &'static PointeeType,
  /// The loop below it, or null.
  outer: *mut Running,
  /// How many entries are in use, the first ones.
  waiting: usize,
  entries: MaybeUninit<[Waiting; WAITING]>,
}

impl Running {
  /// Returns where the entries of `this` are.
  ///
  /// # Safety
  ///
  /// The caller must ensure that `this` points to a `Running`.
  #[cfg_attr(not(debug_assertions), inline(always))]
  const unsafe fn entries(this: *mut Self) -> *mut Waiting {
    // SAFETY: `this` points to a `Running`, by contract on the caller.
    unsafe { (&raw mut (*this).entries).cast() }
  }
}

/// Returns where the pointee of type `P` at `value`, or one that waits for a loop, is not valid
/// ([`Fault`]): the first loop, whose frame holds the loops of the check ([`Loops`]). The pointees
/// have at most `span` bytes in all. Cold, so that they are on the stack only while loops run.
///
/// # Safety
///
/// The caller must ensure that no loop runs, and the requirements of [`check_value`] for the
/// pointee, the last claim of the check.
#[cold]
#[inline(never)]
const unsafe fn start<P: ?Sized + Pointee, L: Checks>(
  value: *const u8,
  len: usize,
  span: usize,
  input: &mut Input,
) -> Fault {
  let mut loops = Loops { running: core::ptr::null_mut(), next: Waiting::NONE, span };
  input.loops = &raw mut loops;
  // SAFETY: No loop ran before this one, and the requirements of `run` for the pointee are those of
  // this call.
  let fault = unsafe { run::<P, L>(Waiting::new(value, len), input) };
  input.loops = core::ptr::null_mut();
  // No loop is below the first one, so no pointee waits once it returns.
  input.open = core::ptr::null_mut();
  fault
}

/// Returns where `first`, of type `P`, or a pointee that waits for this loop, is not valid
/// ([`Fault`]): the next pointee first, then the entries, the last first. Values of `P` are checked
/// with [`Looped<P>`], so a chain takes one frame, and the loops that run at once are of different
/// types.
///
/// # Sequences
///
/// Claims are made in sequences, each claim starting at or after the end of the one before it
/// ([`Input::claim`]), and the last ending within the sequence's window, all the bytes for the
/// first. A pointee checked where it is found, or that a loop takes while nothing was claimed after
/// it ([`Waiting::OPEN`]), goes on in the sequence that claimed it. Any other starts a sequence at
/// the end of its claim, whose window ends where the next claim of the sequence that claimed it
/// starts, so windows and claims share no byte.
///
/// The sequence in which a loop starts goes on in the entry of its last claim ([`Waiting::TAIL`]),
/// and after the loop returns. Where it ends on a pointee that waits for a loop below, the loop
/// gives [`Input::open`] back, so that the next claim ends that pointee's window. It returns with
/// the largest end of its claims as the cursor, since every other window ends at or before a claim
/// of the sequence that its pointee waited in. A loop compares the cursor of a sequence with its
/// window where the sequence ends, and returns the pointee whose sequence it is if its claims end
/// past it. So the sequence in which a loop started is compared by the loop below, which names the
/// pointee whose own pointees end past its window.
///
/// A check that claims nothing (`L::SHARED`) ends the windows at the same places, for [`make_room`]
/// alone, and compares nothing with them.
///
/// # Safety
///
/// The caller must ensure that a loop runs, the first one or this one ([`start`]), and the
/// requirements of [`check_value`] for `first`, a `P`, the last claim of the check.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn run<P: ?Sized + Pointee, L: Checks>(first: Waiting, input: &mut Input) -> Fault {
  let loops = input.loops;
  let mut running = Running {
    of: const { &Looped::<P>::LOOP },
    // SAFETY: A loop runs, the first one or this one (`start`), so `loops` points to the loops, in
    // the frame of `start`, which nothing else uses while this runs.
    outer: unsafe { (*loops).running },
    waiting: 0,
    entries: MaybeUninit::uninit(),
  };
  // The loop and the loops are read and written through these pointers only, since the checks within
  // the loop put pointees in them, and `Input::open` points into them.
  let this = &raw mut running;
  // SAFETY: As above. The next pointee is that of the loop below, which takes it once this returns.
  let next_below = unsafe {
    (*loops).running = this;
    let next = (*loops).next;
    (*loops).next = Waiting::NONE;
    next
  };
  // The loops that run at once are of different types, one frame each, so each has the parts of a
  // budget of its own, of which each of its values takes the same.
  let parts_below = input.parts;
  input.parts = AIM_PARTS - const { parts::<P>() };
  // The sequence in which the loop starts: the end of its window, whether the sequence of `pointee`
  // is that one, and, from the first other sequence on, the largest end of its claims and the `hi`
  // of the pointee that waits since the last of them.
  let window = input.hi;
  let mut tail = const { !L::SHARED };
  let mut aside: Option<(usize, *mut usize)> = None;
  let mut pointee = first;
  // The pointee whose sequence the check is in, once it is not the one in which the loop started.
  let mut owner = first.value;
  let fault = loop {
    let value = ptr::from_raw_parts::<P::Value>(pointee.value, pointee.len);
    // SAFETY: The value of `pointee` is a `P` within the bytes of `input`, by contract on the caller
    // for the first, and as `waits` put the others, and this loop is the innermost one, as
    // `Looped<P>` requires of the pointees that wait for it.
    let fault = unsafe { validate::<L, Root, P::Value>(value, input) };
    if !fault.is_null() {
      break fault;
    }
    // SAFETY: `this` points to this loop, in this frame, and `loops` to the loops, as above. The
    // entries below `waiting` were written (`put`).
    unsafe {
      if !(*loops).next.value.is_null() {
        pointee = (*loops).next;
        (*loops).next.value = core::ptr::null();
      } else if (*this).waiting > 0 {
        (*this).waiting -= 1;
        pointee = Running::entries(this).add((*this).waiting).read();
      } else {
        // The last sequence ends within its window, unless it is the one in which the loop started,
        // which is not over.
        break if tail || const { L::SHARED } {
          VALID
        } else {
          fails(input.cursor <= input.hi, owner)
        };
      }
    }
    if pointee.hi == Waiting::OPEN {
      // Nothing was claimed since its claim: its pointees are claimed after it, in the same
      // sequence, and `Input::open`, which pointed to it, points to nothing.
      input.open = core::ptr::null_mut();
      continue;
    }
    // The sequence ends within its window, likewise.
    if const { !L::SHARED } && !tail && input.cursor > input.hi {
      break owner;
    }
    let (high, mut kept) = match aside {
      Some(aside) => aside,
      None => (0, core::ptr::null_mut()),
    };
    if !input.open.is_null() {
      // A pointee waits since the last claim. Its window ends where this sequence does, unless it is
      // the one in which the loop started, which goes on in that pointee.
      // SAFETY: `open` is not null, so it is valid for writes, as the field says.
      unsafe { *input.open = if tail { Waiting::TAIL } else { input.hi } };
      if tail {
        kept = input.open;
      }
      input.open = core::ptr::null_mut();
    }
    tail = pointee.hi == Waiting::TAIL;
    if tail {
      kept = core::ptr::null_mut();
    }
    aside = Some((if input.cursor > high { input.cursor } else { high }, kept));
    // The sequence of `pointee` starts at the end of its claim.
    // SAFETY: The value of `pointee` is within the bytes of `input`, in one allocation, at or after
    // their start, as `offset_from_unsigned` requires.
    let from = unsafe { pointee.value.offset_from_unsigned(input.start) };
    let Some(size) = const { <P::Value as Pun>::LAYOUT }.size_of_val(pointee.len) else {
      // SAFETY: The size of the pointee was measured where it was claimed, and does not overflow.
      unsafe { core::hint::unreachable_unchecked() }
    };
    (input.cursor, input.hi) = (from + size, if tail { window } else { pointee.hi });
    owner = pointee.value;
  };
  input.parts = parts_below;
  // SAFETY: As above. `open` and `kept` are null or valid for writes, as `Input::open` says.
  unsafe {
    if let Some((high, kept)) = aside {
      // The sequence in which the loop started goes on where it returns, from the largest end of its
      // claims, with the pointee that waits since the last of them.
      if !tail {
        if !input.open.is_null() {
          *input.open = input.hi;
        }
        if !kept.is_null() {
          *kept = Waiting::OPEN;
        }
        input.open = kept;
      }
      input.cursor = if input.cursor > high { input.cursor } else { high };
      input.hi = window;
    }
    (*loops).running = (*this).outer;
    (*loops).next = next_below;
  }
  fault
}

/// Asserts that the pointee of the aim `L` of `T` stores its length where its extent is what it
/// stores, which [`Aim::new`] cannot assert, since the pointee may hold the aim, and, if eager, has
/// no unspecified layout without the `unstable` feature.
pub const fn pointee_checked<T: ?Sized + Pun, L: Rules>() {
  let Some(Rule::Aim(aim)) = T::LAYOUT.rule(L::RULE) else { return };
  assert!(
    !matches!(aim.extent, Extent::Pointee)
      || L::Pointee::LENGTH.is_some()
      || <<L::Pointee as Pointee>::Value as Pun>::LAYOUT.stores_length(),
    "{}",
    STORES_LENGTH
  );
  assert!(
    matches!(aim.check(), Check::Lazy)
      || <<L::Pointee as Pointee>::Value as Pun>::LAYOUT.checks_kept()
        && <<L::Pointee as Pointee>::Prefix as Pun>::LAYOUT.checks_kept(),
    "the pointee of an eager aim has a part whose layout Rust leaves to the compiler (a struct, \
     a tuple or an enum of the `Rust` representation), and something to check in it.\nAdd \
     `#[repr(C)]` (or `#[repr(u8)]` to an enum), or enable the `unstable` feature of `puns`"
  );
}

/// The aim `L` of `T`, whose pointee is asserted once, so that a refusal is reported once.
struct AimOf<T: ?Sized, L>(PhantomData<L>, PhantomData<T>);

impl<T: ?Sized + Pun, L: Rules> AimOf<T, L> {
  /// What the pointee of the aim must be ([`pointee_checked`]).
  const CHECKED: () = pointee_checked::<T, L>();
}

/// The refusal of a pointee that does not store its length where its extent is what it stores.
const STORES_LENGTH: &str = "the pointee of an aim whose extent is what it stores is sized, a \
                             `Thin`, or stores its length in its sized fields: a `size` or `len` \
                             rule that reads no byte by offset";

/// Where the pointee of an aim at the cursor is ([`cursor_step`]).
#[derive(Copy, Clone)]
pub struct Step {
  /// Where its value starts, from the start of the struct.
  pub value: usize,
  /// The size of its value, in bytes.
  pub size: usize,
  /// Where the cursor is after it, from the start of the tail.
  pub end: usize,
  /// Its tail length, if its size is one of its type.
  pub len: Option<usize>,
}

/// Returns where the pointee of the aim at the cursor `L` of the struct `T` at `base`, of `size`
/// bytes, is, after the aims at the cursor that end at `cursor` in the tail of `tail` bytes from
/// `head`.
///
/// The value of the pointee starts at the cursor, after its prefix, rounded up to its alignment by
/// its offset from the start of the struct. With `STRICT`, the step fails where the pointee does
/// not fit in the tail, or its expression fails. Without it, the step never fails: a pointee that
/// would start past the tail is empty at its end, and one that does not fit, or whose expression
/// fails, takes the rest of the tail, since safe code may have written the fields after the check
/// ([Regions](crate::reference::aims#regions)). Either way, the pointee ends within the tail, and
/// its length is `None` where its size is not one of its type.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `base` is valid for reads of the `size` bytes of a `T`.
/// - The bytes that its rules read and those of its tail are initialized.
/// - `head + tail <= size` and `cursor <= tail`.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn cursor_step<T: ?Sized + Pun, L: Rules, const STRICT: bool>(
  base: *const u8,
  size: usize,
  (head, tail): (usize, usize),
  cursor: usize,
) -> Option<Step> {
  // Named for every rule of a struct, and called for an aim at the cursor only.
  let (extent, align, before) = const {
    let before = size_of::<<L::Pointee as Pointee>::Prefix>();
    match T::LAYOUT.rule(L::RULE) {
      Some(Rule::Aim(Aim { start: Start::Next(_), extent, align, .. })) => (extent, align, before),
      _ => (Extent::Rest, 1, before),
    }
  };
  // SAFETY: `head + tail <= size` and `cursor <= tail`, and `size <= isize::MAX`, the size of the
  // bytes of a `T`, which `base` is valid for reads of, by contract on the caller. Said to the
  // compiler, these remove the checks of overflow that a read of a region would otherwise make.
  unsafe {
    core::hint::assert_unchecked(
      size <= isize::MAX as usize && head <= size && tail <= size - head && cursor <= tail,
    );
  };
  let (end, room) = (head + tail, tail - cursor);
  // The bytes before the value, from the cursor: its prefix, then up to its alignment by its offset
  // from the start of the struct. They are 0 for a pointee of alignment 1 that stores nothing,
  // which the compiler then checks not at all. `head + cursor <= size`, so the sums do not
  // overflow below `isize::MAX`, and an alignment past the end of the tail gives no room.
  let at = head + cursor;
  let pad = match (at + before).checked_next_multiple_of(align) {
    Some(value) => value - at,
    None => usize::MAX,
  };
  if pad > room {
    if STRICT {
      return None;
    }
    // Empty, at the end of the tail, with no room for what it stores before its value.
    return Some(Step { value: end, size: 0, end: tail, len: None });
  }
  let (value, rest) = (at + pad, room - pad);
  let fallback = if STRICT { None } else { Some(Size::Bytes(rest as u128)) };
  let wanted = match extent {
    Extent::Pointee => Some(Size::Pointee),
    // SAFETY: `InRule<T, L, 1>` is the length or the size of the pointee, the second expression of
    // the rule, whose operations are `L::Extent`. `base` is valid for reads of the `size` bytes of
    // a `T`, which cover its sized fields, and the bytes that the rule reads are initialized, by
    // contract on the caller. This is what `eval` requires.
    Extent::Length(_) => match unsafe { eval::<InRule<T, L, 1>, L::Extent>(base, size) } {
      Some(n) => Some(Size::Length(n)),
      None => fallback,
    },
    // SAFETY: As above.
    Extent::Bytes(_) => match unsafe { eval::<InRule<T, L, 1>, L::Extent>(base, size) } {
      Some(n) => Some(Size::Bytes(n)),
      None => fallback,
    },
    Extent::Rest => Some(Size::Bytes(rest as u128)),
  };
  let Some(wanted) = wanted else { return None };
  // SAFETY: `value <= end <= size`, and the `rest` bytes from there are the end of the tail, valid
  // for reads and initialized, by contract on the caller, with the prefix of the pointee before
  // them, after the cursor, in the tail, as `measure` requires.
  let measured = unsafe { measure::<L::Pointee>(wanted, base.add(value), rest) };
  match measured {
    Some((len, n)) => Some(Step { value, size: n, end: value + n - head, len }),
    None if STRICT => None,
    // What remains, which may not be a size of the type, for what reads it to refuse.
    None => Some(Step {
      value,
      size: rest,
      end: tail,
      // SAFETY: As above, the `rest` bytes from `value` are valid for reads and initialized.
      len: unsafe { sized_as::<<L::Pointee as Pointee>::Value>(base.add(value), rest) },
    }),
  }
}

/// How large the pointee of an aim is, as its rule says.
#[derive(Copy, Clone)]
pub enum Size {
  /// What the pointee stores ([`Extent::Pointee`]).
  Pointee,
  /// A tail length ([`Extent::Length`]).
  Length(u128),
  /// This many bytes ([`Extent::Bytes`], [`Extent::Rest`]).
  Bytes(u128),
}

/// Returns the size of the value of the pointee `P` at `addr`, as `size` says, if it fits in the
/// `room` bytes, and the length of its tail if the size is one of `P`.
///
/// # Safety
///
/// The caller must ensure that `addr` is valid for reads of `room` initialized bytes, and, if `P`
/// stores its length before its value, that its prefix, before `addr`, is.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn measure<P: ?Sized + Pointee>(
  size: Size,
  addr: *const u8,
  room: usize,
) -> Option<(Option<usize>, usize)> {
  let (layout, thin) = const { (<P::Value as Pun>::LAYOUT, P::LENGTH.is_some()) };
  let len = match size {
    Size::Pointee if !layout.is_unsized() => {
      return if layout.size() <= room { Some((Some(0), layout.size())) } else { None };
    }
    Size::Pointee if !thin && room < layout.head() => return None,
    Size::Pointee => {
      let value = if thin {
        // SAFETY: The length that a `Thin` stores is right before `addr`, in initialized bytes, by
        // contract on the caller, as `stored_length` requires.
        unsafe { stored_length::<P>(addr) }
      } else {
        // SAFETY: `addr` is valid for reads of `room` initialized bytes, by contract on the
        // caller, which cover the `head` bytes of the sized fields of the value, and of the struct
        // in it that has the rule, which stores the length (`Aim::new`). These are the
        // requirements of `length`.
        unsafe { length::<P::Value>(addr, layout.head()) }
      };
      match value {
        Some(value) if value <= usize::MAX as u128 && thin => value as usize,
        Some(value) if value <= usize::MAX as u128 => match elements::<P::Value>(value as usize) {
          Some(len) => len,
          None => return None,
        },
        _ => return None,
      }
    }
    Size::Length(len) if len <= usize::MAX as u128 => len as usize,
    Size::Bytes(n) if n <= room as u128 => {
      let n = n as usize;
      // SAFETY: `addr` is valid for reads of `room` initialized bytes, by contract on the caller,
      // and `n <= room`.
      return Some((unsafe { sized_as::<P::Value>(addr, n) }, n));
    }
    Size::Length(_) | Size::Bytes(_) => return None,
  };
  // A length: its value fits only if its elements do.
  if room < layout.head() || layout.stride() != 0 && len > (room - layout.head()) / layout.stride()
  {
    return None;
  }
  match layout.size_of_val(len) {
    Some(size) if size <= room => Some((Some(len), size)),
    _ => None,
  }
}

/// Returns the length that the `Thin` pointee `P` at `addr` stores right before it, if it is not
/// negative.
///
/// # Safety
///
/// The caller must ensure that the bytes of the prefix of `P`, before `addr`, are valid for reads
/// and initialized.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn stored_length<P: ?Sized + Pointee>(addr: *const u8) -> Option<u128> {
  let Some(spec) = (const { P::LENGTH }) else { return None };
  // SAFETY: The length is the last `spec.size` bytes of the prefix, right before `addr`, which are
  // valid for reads and initialized, by contract on the caller, as `load` requires.
  let value = unsafe { layout::load(addr.sub(spec.size), spec.size, spec.endian) };
  if matches!(spec.number, layout::Number::Signed) && value >> (8 * spec.size - 1) != 0 {
    return None;
  }
  Some(value)
}

/// Returns the length of the tail that the pointee `P` at `addr` stores, as [`measure`] finds it,
/// or 0 if it is sized.
///
/// # Safety
///
/// The caller must ensure that `P` stores its length (`Layout::stores_length`, or a `Thin`), that
/// a valid value of `P`, aligned, is at `addr`, after the prefix of `P`, and that the length that
/// it stores is the length of its tail. A pointee whose extent is what it stores, which
/// [`check_stored`] or [`check_next`] checked, is one.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn own_length<P: ?Sized + Pointee>(addr: *const u8) -> usize {
  let (unsized_, head, thin) = const {
    let layout = <P::Value as Pun>::LAYOUT;
    (layout.is_unsized(), layout.head(), P::LENGTH.is_some())
  };
  if !unsized_ {
    return 0;
  }
  let len = if thin {
    // SAFETY: The prefix of `P` is before `addr`, valid and initialized, by contract on the
    // caller, as `stored_length` requires.
    match unsafe { stored_length::<P>(addr) } {
      Some(value) if value <= usize::MAX as u128 => Some(value as usize),
      _ => None,
    }
  } else {
    // SAFETY: The `head` bytes at `addr` are the sized fields of the valid value there, valid for
    // reads and initialized, by contract on the caller. They cover the sized fields of the struct
    // in it that has the rule, which stores the length. These are the requirements of `length`.
    match unsafe { length::<P::Value>(addr, head) } {
      Some(value) if value <= usize::MAX as u128 => elements::<P::Value>(value as usize),
      _ => None,
    }
  };
  let Some(len) = len else {
    // SAFETY: The pointee at `addr` stores the length of its tail, by contract on the caller: the
    // length itself for a `Thin` or a `len` rule, or the size of a value with that many elements
    // for a `size` rule, which `elements` turns into that length, as `measure` does.
    unsafe { core::hint::unreachable_unchecked() }
  };
  len
}

/// Returns the tail length of the `P` of `size` bytes at `addr`, trailing padding included, if there
/// is one.
///
/// # Safety
///
/// The caller must ensure that `addr` is valid for reads of `size` initialized bytes.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn sized_as<P: ?Sized + Pun>(addr: *const u8, size: usize) -> Option<usize> {
  let layout = const { P::LAYOUT };
  if !layout.is_unsized() {
    return if size == layout.size() { Some(0) } else { None };
  }
  let (head, stride) = (layout.head(), layout.stride());
  let len = match size & !(layout.align() - 1) {
    room if room < head => return None,
    // SAFETY: `addr` is valid for reads of `size` initialized bytes, by contract on the caller,
    // which cover the `head` bytes of the sized fields.
    _ if stride == 0 => unsafe { counted::<P>(addr, size, 0) },
    room => Some((room - head) / stride),
  };
  match len {
    Some(len) if matches!(layout.size_of_val(len), Some(fits) if fits == size) => Some(len),
    _ => None,
  }
}

/// Returns where the value of the pointee of the aim at a stored place `L` of the struct `T` at
/// `base` is, from the start of `input`, and how large the aim says it is. It returns `None` unless
/// the value starts within the bytes of `input`, after its prefix.
///
/// # Safety
///
/// The caller must ensure that `base` is valid for reads of the `size` bytes of a `T`, which are
/// within the bytes of `input`, and that the bytes that its rules read are initialized.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn stored_at<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  input: &Input,
) -> Option<(usize, Size)> {
  // Named for every rule of a struct, and called for an aim at a stored place only.
  let (extent, before, value_at) = const {
    let (before, at) = (size_of::<<L::Pointee as Pointee>::Prefix>(), L::Pointee::VALUE_AT);
    match T::LAYOUT.rule(L::RULE) {
      Some(Rule::Aim(Aim { start: Start::Stored(_), extent, .. })) => (extent, before, at),
      _ => (Extent::Pointee, before, at),
    }
  };
  // SAFETY: `base` is within the bytes of `input`, at or after their start, in one allocation, by
  // contract on the caller, as `offset_from_unsigned` requires.
  let from = unsafe { base.offset_from_unsigned(input.start) };
  // SAFETY: As for `pointer_at`, whose requirements are those of this call.
  let Some(to) = (unsafe { value_of::<T, L>(base, size, from, value_at) }) else { return None };
  if to < before || to > input.len {
    return None;
  }
  let wanted = match extent {
    Extent::Pointee => Size::Pointee,
    // SAFETY: `InRule<T, L, 1>` is the length of the pointee, the second expression, and the
    // requirements of `eval` are those of this call, as above.
    Extent::Length(_) => match unsafe { eval::<InRule<T, L, 1>, L::Extent>(base, size) } {
      Some(n) => Size::Length(n),
      None => return None,
    },
    // `Aim::new` makes no such aim at a stored place.
    Extent::Bytes(_) | Extent::Rest => return None,
  };
  Some((to, wanted))
}

/// Returns where the value of the pointee of the aim at a stored place `L` of the struct `T` at
/// `base` is, from where `from` counts: `from`, plus the aim's expression as an `i128`, plus
/// `value_at`, if that is a `usize`, by checked arithmetic.
///
/// # Safety
///
/// The caller must ensure the requirements of [`pointer_at`].
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn value_of<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  from: usize,
  value_at: usize,
) -> Option<usize> {
  // SAFETY: The requirements of `pointer_at` are those of this call.
  let Some(at) = (unsafe { pointer_at::<T, L>(base, size) }) else { return None };
  let to = match at.checked_add(value_at as i128) {
    Some(at) => (from as i128).checked_add(at),
    None => None,
  };
  match to {
    #[expect(clippy::cast_sign_loss, reason = "not negative, as the guard finds")]
    Some(to) if to >= 0 && to <= usize::MAX as i128 => Some(to as usize),
    _ => None,
  }
}

/// How many layout parts of pointees the check of eager aims nests, one within another, at most: in
/// place, and again in each of its loops.
///
/// It bounds the stack of the functions that check bytes in place ([Bounds of a
/// check](crate::reference::aims#bounds-of-a-check)), since a pointee whose type holds an eager aim
/// and has an identity waits for a loop of its type rather than nest past it.
/// [`Error::Limit`](crate::Error::Limit) says which pointees never wait: the check fails where these
/// nest past this many parts.
///
/// A check that reaches no shared aim takes at most 38.0 KiB of stack on x86-64 and 39.3 KiB on
/// aarch64 without optimizations, and 3.7 KiB and 3.8 KiB with them, at any depth. One that reaches
/// a shared aim takes at most twice that, plus what the parts nest of one pointee without eager
/// aims and of each loop of another type within a loop. The most, 47.9 KiB on x86-64 and 49.6 KiB
/// on aarch64 without optimizations, or 4.7 KiB and 4.9 KiB with them, is for a cycle of three
/// types whose last value lends another such cycle.
///
/// Where more pointees wait than the 32 that a loop holds, the check takes one of them at once, in
/// loops of its own, which nest at most once for each factor of 16 in the number of bytes. For data
/// of one type, each nesting takes 5.1 KiB more on x86-64 and 5.3 KiB on aarch64 without
/// optimizations, and 1.1 KiB with them. It takes more for data of several types.
///
/// These are the deepest byte of the stack that the check changed, on each shape of
/// `tests/aims.rs`, 3 to 100,000 deep, on 2026-12-24 with Rust 1.99.1 on the Linux runners of
/// GitHub. `tests/aims.rs` checks each shape past this many parts on a thread of 64 KiB. On
/// `thumbv7em-none-eabihf`, the frames are about half as large, about 20 KiB without optimizations,
/// which is not measured.
pub const AIM_PARTS: usize = 64;

/// How many layout parts of a chain a check nests in place before a link waits for its loop,
/// leaving the rest of [`AIM_PARTS`] to what no loop takes.
const IN_PLACE: usize = 24;

/// The frames of evaluation that Rust allows a `const` by default (`recursion_limit`).
const FRAMES: usize = 128;

/// The frames that a check in a `const` leaves to its caller.
const CALLER: usize = 9;

/// The frames that [`in_place`] leaves out: [`CALLER`], and 8 that [`frames`] does not count, which
/// `tests/frames.rs` of `puns-model` measures: the function of the crate and the one that it calls
/// before the check of the value at the top ([`Plan::front`](crate::Plan::front),
/// [`Plan::try_cast`](crate::Plan::try_cast) or [`Plan::back`](crate::Plan::back)), and the calls
/// below those that [`frames`] counts.
const RESERVED: usize = CALLER + 8;

/// The bytes that a check reads, and what the check of eager aims may still spend in them.
///
/// Claimed pointees share no byte ([`Input::claim`]), so the time of a check grows with the bytes.
/// The pointee of a shared aim, and one of no byte that holds an eager aim, take from a budget of
/// twice the bytes plus [`AIM_PARTS`]. `repr(C)` keeps `budget` and `parts` apart: a load of both
/// waits for both stores, which took 10% more cycles on a check that nests pointees in place.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Input {
  start: *const u8,
  /// The bytes that pointees may still take.
  budget: usize,
  len: usize,
  /// How many more layout parts the check may nest.
  parts: usize,
  /// Whether the check stopped at a budget.
  limit: bool,
  /// The loops of the check, or null while none runs.
  loops: *mut Loops,
  /// The end of the last claim of the sequence of the check ([`run`]).
  pub(crate) cursor: usize,
  /// Where the claims of that sequence must end.
  hi: usize,
  /// The `hi` of the pointee that waits since the last claim, or null. It points into [`Loops`],
  /// valid for writes and fixed: only [`waits`] and [`run`] set it, and [`start`] resets it before
  /// the frame of the first loop ends.
  open: *mut usize,
}

impl Input {
  /// The `len` bytes at `start`, whose value's pointees are claimed from `cursor`.
  #[inline(always)]
  pub const fn new(start: *const u8, len: usize, cursor: usize) -> Self {
    Self {
      start,
      budget: len.saturating_mul(2).saturating_add(AIM_PARTS),
      len,
      parts: AIM_PARTS,
      limit: false,
      loops: core::ptr::null_mut(),
      cursor,
      hi: len,
      open: core::ptr::null_mut(),
    }
  }

  /// Returns the error of a check of these bytes that found `fault`, which is not null:
  /// `Error::Limit` if it stopped at a budget, or else `Error::Validity` where `fault` is.
  #[inline(always)]
  pub const fn error(&self, fault: Fault) -> crate::Error {
    if self.limit {
      return crate::Error::Limit;
    }
    // SAFETY: A check returns the address of a part that it read, a value, a struct or a pointee,
    // within the bytes of `input`, at or after `start`, in their allocation, as
    // `offset_from_unsigned` requires.
    crate::Error::Validity { at: unsafe { fault.offset_from_unsigned(self.start) } }
  }

  /// Claims the bytes of a pointee from `from` to `to`, prefix included, if they start at or after
  /// the cursor, which never goes back, so claims share no byte, and a pointee that two aims reach,
  /// or a cycle, fails. If `looped`, the window of the pointee that waits since the last claim ends
  /// where this claim starts. A pointee of no byte may be reached twice, since no write can change
  /// it.
  #[cfg_attr(not(debug_assertions), inline(always))]
  const fn claim(&mut self, from: usize, to: usize, looped: bool) -> bool {
    if from < self.cursor {
      return false;
    }
    self.end_window(from, looped);
    self.cursor = to;
    true
  }

  /// If `looped`, ends the window of the pointee that waits since the last one, if any, at `from`,
  /// where the next pointee starts.
  #[cfg_attr(not(debug_assertions), inline(always))]
  const fn end_window(&mut self, from: usize, looped: bool) {
    if looped && !self.open.is_null() {
      // SAFETY: `open` is not null, so it is valid for writes, as the field says.
      unsafe { *self.open = from };
      self.open = core::ptr::null_mut();
    }
  }

  /// Takes `size` bytes, or 1 for none, from the budget of bytes, if enough are left.
  const fn spends(&mut self, size: usize) -> bool {
    let cost = if size == 0 { 1 } else { size };
    if self.budget < cost {
      self.limit = true;
      return false;
    }
    self.budget -= cost;
    true
  }

  /// Takes `parts` parts, if enough are left.
  const fn nest(&mut self, parts: usize) -> bool {
    if self.parts < parts {
      self.limit = true;
      return false;
    }
    self.parts -= parts;
    true
  }

  const fn leave(&mut self, parts: usize) {
    self.parts += parts;
  }
}

/// Returns whether `addr` is aligned to `align`. An alignment of 1 reads no address, which a
/// `const` cannot read.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn aligned(addr: *const u8, align: usize) -> bool {
  align <= 1 || ptr::is_aligned(addr, align)
}

/// Returns the tail length of `D` whose `size` or `len` rule gives `value`, if there is one.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn elements<D: ?Sized + Pun>(value: usize) -> Option<usize> {
  let (stride, before, count) = const {
    let layout = D::LAYOUT;
    match layout.length_rule() {
      Some(rule) => (layout.stride(), layout.head() - rule.base, rule.elements),
      None => (0, 0, true),
    }
  };
  match () {
    () if count => Some(value),
    // Elements of size 0 make no size: a size tells no length but 0.
    () if stride == 0 => {
      if value == before {
        Some(0)
      } else {
        None
      }
    }
    () if value >= before && (value - before).is_multiple_of(stride) => {
      Some((value - before) / stride)
    }
    () => None,
  }
}

/// Returns whether `L` lists the rules of `T` with an expression or an aim, from the `from`th on,
/// with their operations and pointees ([`covers`]).
const fn listed<T: ?Sized + Pun, L: Rules>(from: usize) -> bool {
  let rules = T::LAYOUT.rules();
  let mut i = from;
  while i < rules.len() && !rules[i].listed() {
    i += 1;
  }
  if L::RULE == usize::MAX {
    return i >= rules.len();
  }
  if L::RULE != i {
    return false;
  }
  let first = match rules[i].ops() {
    Some(_) => covers::<InRule<T, L>, L::Expr>(),
    None => <L::Expr as Steps>::KIND == crate::steps::NONE,
  };
  let second = match rules[i].extent_ops() {
    Some(_) => covers::<InRule<T, L, 1>, L::Extent>(),
    None => <L::Extent as Steps>::KIND == crate::steps::NONE,
  };
  let pointee = match rules[i].aim() {
    Some(aim) => {
      aim.size == L::Pointee::POINTEE_SIZE
        && aim.align == L::Pointee::POINTEE_ALIGN
        && (!aim.id.known() || aim.id.equals(&L::Pointee::POINTEE_ID))
    }
    None => true,
  };
  first && second && pointee && listed::<T, L::Next>(i + 1)
}

/// Returns whether `S` spans the operations of `X`. [`steps`] and [`walk`] assert its walks.
const fn covers<X: Ops, S: Steps>() -> bool {
  !X::OPS.is_empty() && S::FIRST == 0 && S::END == X::OPS.len()
}

/// Returns the value of the `size` or `len` rule that sets the length of the `T` at `base`
/// ([`layout::Layout::length_rule`]), found through the types (`Fields::Last`).
///
/// # Errors
///
/// Returns `None` if the expression of the rule fails.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `T` has such a rule, by `length_rule`.
/// - `base` is valid for reads of `n` bytes, which cover the sized fields of the struct that has the
///   rule, and those that the rule reads are initialized.
///
/// # Compile-time errors
///
/// An instance compiles only if, where the rule is not that of `T`, the last field of `T::Fields`
/// is the last field of the layout, and has that rule.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn length<T: ?Sized + Pun>(base: *const u8, n: usize) -> Option<u128> {
  // The rule is the struct's own, or of its last field: the one that `length_rule` finds.
  let (own, offset) = const {
    let rule = T::LAYOUT.length_rule();
    let own = match rule {
      Some(rule) => rule.base == 0 && sizing::<T, T::Rules>() != usize::MAX,
      None => false,
    };
    let fields = T::LAYOUT.struct_fields();
    let offset = if fields.is_empty() { 0 } else { fields[fields.len() - 1].offset };
    if let (Some(rule), false) = (rule, own) {
      // The last field, by the types, is the last field of the layout, which has that rule.
      let last = <<T::Fields as Fields>::Last as Fields>::FIELD;
      let inner = <<<T::Fields as Fields>::Last as Fields>::Type as Pun>::LAYOUT.length_rule();
      assert!(
        matches!(last, Some(field) if field.offset() == offset)
          && matches!(inner, Some(inner) if inner.base + offset == rule.base
            && inner.elements == rule.elements
            && layout::same_ops(inner.ops, rule.ops)),
        "not the last field of the struct"
      );
    }
    (own, offset)
  };
  if own {
    // SAFETY: `own` is `true`, so the rule is that of `T`. The requirements of `length_listed` are
    // those of this call.
    return unsafe { length_listed::<T, T::Rules>(base, n) };
  }
  // SAFETY: The rule is that of the last field of `T`, at `offset`, whose type has the rule,
  // which the assertion above shows. The `n` bytes at `base` cover the sized fields of the struct
  // that has the rule, which is in that field, by contract on the caller. So `offset <= n`, and
  // `add(offset)` stays within the `n` bytes, as `add` requires. The `n - offset` bytes from there
  // are valid for reads and cover the same sized fields, and those that the rule reads are
  // initialized. These are the requirements of `length` for the type of the last field.
  unsafe { length::<<<T::Fields as Fields>::Last as Fields>::Type>(base.add(offset), n - offset) }
}

/// Returns the length of the tail of the `T` at `addr`, whose elements have size 0, so that no size
/// tells it: what its `len` rule gives, or `other` without one. It is 0 if `T` is sized, or if its
/// elements have no value, since the analysis finds nothing to check in elements without a byte.
///
/// # Safety
///
/// The caller must ensure the requirements of [`length`], if `T` has a `len` rule.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn counted<T: ?Sized + Pun>(
  addr: *const u8,
  n: usize,
  other: usize,
) -> Option<usize> {
  if const { !T::LAYOUT.is_unsized() || T::LAYOUT.ends_empty() } {
    return Some(0);
  }
  if const { !counts::<T>() } {
    return Some(other);
  }
  // SAFETY: `T` has a `len` rule, so the requirements are those of this call.
  match unsafe { length::<T>(addr, n) } {
    Some(value) if value <= usize::MAX as u128 => Some(value as usize),
    _ => None,
  }
}

/// Returns whether a `len` rule gives the length of a `T`.
const fn counts<T: ?Sized + Pun>() -> bool {
  matches!(T::LAYOUT.length_rule(), Some(rule) if rule.elements)
}

/// Returns the index of the first `size` or `len` rule of `T` in `L`, or `usize::MAX`.
const fn sizing<T: ?Sized + Pun, L: Rules>() -> usize {
  match T::LAYOUT.rule(L::RULE) {
    _ if L::RULE == usize::MAX => usize::MAX,
    Some(Rule::Size(_) | Rule::Len(_)) => L::RULE,
    _ => sizing::<T, L::Next>(),
  }
}

/// Returns the value of the first `size` or `len` rule of `T` in `L`.
///
/// # Errors
///
/// Returns `None` if there is no such rule or if its expression fails.
///
/// # Safety
///
/// The caller must ensure the requirements of [`length`].
///
/// # Compile-time errors
///
/// An instance compiles only if `T::Rules` lists the rules of `T` ([`listed`]).
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn length_listed<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  n: usize,
) -> Option<u128> {
  if const { L::RULE == usize::MAX } {
    return None;
  }
  if const { matches!(T::LAYOUT.rule(L::RULE), Some(Rule::Size(_) | Rule::Len(_))) } {
    const { RulesOf::<T>::LISTED };
    // SAFETY: `InRule<T, L>` is a rule of `T`, the struct that has the rule. `base` is valid for
    // reads of `n` bytes, which cover its sized fields, and those that the rule reads are
    // initialized, by contract on the caller. This is what `eval` requires.
    return unsafe { eval::<InRule<T, L>, L::Expr>(base, n) };
  }
  // SAFETY: The requirements of the call for the next rules are those of this call.
  unsafe { length_listed::<T, L::Next>(base, n) }
}

/// Returns the step of the cursor ([`cursor_step`] without `STRICT`, which never fails) to the
/// pointee of the aim at the cursor `rule` of the struct `T` at `base`, from the rule `L` and the
/// cursor `cursor` on. The pointee ends within the tail, at most `size` bytes from `base`.
///
/// # Safety
///
/// The caller must ensure the requirements of [`cursor_step`].
///
/// # Compile-time errors
///
/// An instance compiles only if `T::Rules` lists the rules of `T` ([`listed`]), and the rule `rule`
/// is an aim at the cursor.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn region_at<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
  (head, tail): (usize, usize),
  rule: usize,
  cursor: usize,
) -> Step {
  const { RulesOf::<T>::LISTED };
  let next =
    const { matches!(T::LAYOUT.rule(L::RULE), Some(Rule::Aim(Aim { start: Start::Next(_), .. }))) };
  assert!(L::RULE != usize::MAX, "no such aim");
  let cursor = if next {
    // SAFETY: The requirements of `cursor_step` are those of this call.
    let step = unsafe { cursor_step::<T, L, false>(base, size, (head, tail), cursor) };
    let Some(step) = step else { unreachable!() };
    if L::RULE == rule {
      return step;
    }
    step.end
  } else {
    cursor
  };
  // SAFETY: `cursor <= tail`: a step ends within the tail. The other requirements of the call for
  // the next rules are those of this call.
  unsafe { region_at::<T, L::Next>(base, size, (head, tail), rule, cursor) }
}

/// Returns where the pointee of the aim at a stored place `L` of the struct `T` at `base` starts,
/// from `base`: its expression as an `i128`, or `None` if it fails or `L` is not such an aim.
///
/// # Safety
///
/// The caller must ensure that `base` is valid for reads of the `size` bytes of a `T`, and that
/// the bytes that its rules read are initialized.
///
/// # Compile-time errors
///
/// An instance compiles only if `T::Rules` lists the rules of `T` ([`listed`]).
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn pointer_at<T: ?Sized + Pun, L: Rules>(
  base: *const u8,
  size: usize,
) -> Option<i128> {
  let stored = const {
    let () = RulesOf::<T>::LISTED;
    matches!(T::LAYOUT.rule(L::RULE), Some(Rule::Aim(Aim { start: Start::Stored(_), .. })))
  };
  if !stored {
    return None;
  }
  // SAFETY: `InRule<T, L>` is a rule of `T`. `base` is valid for reads of the `size` bytes of a
  // `T`, which cover its sized fields, and the bytes that the rule reads are initialized, by
  // contract on the caller. This is what `eval` requires.
  #[expect(clippy::cast_possible_wrap, reason = "two's complement, as the aim says")]
  match unsafe { eval::<InRule<T, L>, L::Expr>(base, size) } {
    Some(at) => Some(at as i128),
    None => None,
  }
}

/// Returns the length or the size in bytes that the aim `L` of the struct `T` at `base` gives its
/// pointee, or `None` if it fails or gives none.
///
/// # Safety
///
/// The caller must ensure the requirements of [`pointer_at`].
///
/// # Compile-time errors
///
/// An instance compiles only if `T::Rules` lists the rules of `T` ([`listed`]).
#[cfg_attr(not(debug_assertions), inline(always))]
pub const unsafe fn given<T: ?Sized + Pun, L: Rules>(base: *const u8, size: usize) -> Option<u128> {
  let given = const {
    let () = RulesOf::<T>::LISTED;
    matches!(
      T::LAYOUT.rule(L::RULE),
      Some(Rule::Aim(Aim { extent: Extent::Length(_) | Extent::Bytes(_), .. }))
    )
  };
  if !given {
    return None;
  }
  // SAFETY: `InRule<T, L, 1>` is the second expression of the rule, whose operations are
  // `L::Extent`. The requirements of `eval` are those of this call.
  unsafe { eval::<InRule<T, L, 1>, L::Extent>(base, size) }
}

// -------------------------------------------------------------------------------------------------
// Expressions

/// Returns the value of the expression `X`, whose operations are `S`, over the `size` bytes of the
/// struct at `base`, or, for a `size` or `len` rule, the bytes that can be read.
///
/// # Errors
///
/// Returns `None` if the expression fails ([How a rule
/// fails](crate::reference::rules#how-a-rule-fails)).
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `base` is valid for reads of `size` bytes, which cover the sized fields of the struct of which
///   `X` is a rule.
/// - The bytes that `X` reads are initialized: those of the fields that it loads and, if it reads
///   bytes by offset ([`Layout::rules_read_bytes`]), all `size` bytes.
///
/// [`Layout::rules_read_bytes`]: layout::Layout::rules_read_bytes
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn eval<X: Ops, S: Steps>(base: *const u8, size: usize) -> Option<u128> {
  let mut machine = Machine::NEW;
  // SAFETY: The requirements of `steps` are those of this call.
  if unsafe { steps::<X, S>(&mut machine, base, size) } { Some(machine.result()) } else { None }
}

/// Applies the operations `S` of the expression `X` to `machine`.
///
/// # Errors
///
/// Returns `false` if an operation fails, which is the failure of the expression.
///
/// # Safety
///
/// The caller must ensure the requirements of [`eval`].
///
/// # Compile-time errors
///
/// An instance compiles only if `S` is a walk exactly where `X` has an [`Op::Walk`].
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn steps<X: Ops, S: Steps>(
  machine: &mut Machine,
  base: *const u8,
  size: usize,
) -> bool {
  // An operation that `S` says is not a walk must not be one. This makes every walk applied by
  // `walk`, since `Machine::apply` does not apply walks.
  const {
    assert!(
      S::KIND != ONE || matches!(op_at(X::OPS, S::AT), Some(op) if !matches!(op, Op::Walk { .. })),
      "not the operations of the expression"
    );
  };
  // SAFETY: `op` is the operation at `S::AT` of `X::OPS`, the expression of a rule in the layout of
  // a struct, or of a walk in one (`InRule`, `InWalk`). `Layout::structure` accepted these
  // operations (`check_ops`): a load reads 1 to 16 bytes within the sized fields. `base` is valid
  // for reads of `size` bytes, which cover the sized fields of the struct, by contract on the
  // caller. `op` is an operation of `X`, so the bytes that it reads are initialized, by contract on
  // the caller. These are the requirements of `Machine::apply`. The requirements of the calls
  // for the parts and the walks are those of this call.
  unsafe {
    match const { S::KIND } {
      ONE => match const { op_at(X::OPS, S::AT) } {
        Some(op) => machine.apply(op, S::AT, const { Planned::<X>::PLAN.how[S::AT] }, base, size),
        None => false,
      },
      TWO => {
        if !steps::<X, S::A>(machine, base, size) {
          return false;
        }
        steps::<X, S::B>(machine, base, size)
      }
      WALK => walk::<X, S>(machine, base, size),
      _ => true,
    }
  }
}

/// Applies the [`Op::Walk`] `W` of `X` to `machine` ([Walks](crate::reference::rules#walks)),
/// unless that part is not computed.
///
/// # Errors
///
/// Returns `false` if the condition or the next expression fails, or if the walk takes more steps
/// than [`walk_limit`] allows for `size`.
///
/// # Safety
///
/// The caller must ensure the requirements of [`eval`].
///
/// # Compile-time errors
///
/// An instance compiles only if `X` has an [`Op::Walk`] where `W` is a walk, and `W` spans every
/// operation of its two expressions.
#[cfg_attr(not(debug_assertions), inline(always))]
const unsafe fn walk<X: Ops, W: Steps>(
  machine: &mut Machine,
  base: *const u8,
  size: usize,
) -> bool {
  // A walk where `W` says, whose expressions are every operation of both of its own.
  const {
    assert!(
      W::KIND != WALK
        || matches!(op_at(X::OPS, W::AT), Some(Op::Walk { .. }))
          && covers::<W::InCond<X>, W::Cond>()
          && covers::<W::InThen<X>, W::Then>(),
      "not the operations of the expression"
    );
  };
  let Some(Op::Walk { var, .. }) = (const { op_at(X::OPS, W::AT) }) else {
    return false;
  };
  // The walk is in a part of the expression that is not computed.
  if !machine.computes(W::AT) {
    return true;
  }
  // The width that the state fits, which the optimizer cannot find in a loop.
  let fits = const { Planned::<X>::PLAN.how[W::AT].result };
  let mut state = fit(machine.top(), fits);
  let (mut steps, limit) = (0, walk_limit(size));
  let result = loop {
    let (mut cond, mut next) = (machine.enter(var, state), machine.enter(var, state));
    // SAFETY: The condition of the walk is an expression of the same rule, over the same bytes.
    // The requirements of `steps` are those of this call.
    if !unsafe { self::steps::<W::InCond<X>, W::Cond>(&mut cond, base, size) } {
      break None;
    }
    if cond.result() == 0 {
      break Some(state);
    }
    if steps == limit {
      break None;
    }
    steps += 1;
    // SAFETY: As for the condition above.
    if !unsafe { self::steps::<W::InThen<X>, W::Then>(&mut next, base, size) } {
      break None;
    }
    state = fit(next.result(), fits);
  };
  machine.replace(result)
}

// -------------------------------------------------------------------------------------------------

/// Returns the tail length of the struct at `ptr`, the tail's size, and the struct's
/// [extent](crate::reference::layouts#padding-and-extent): its size if it is sized, whose tail is
/// its last field, and otherwise the offset of its slice plus the slice's size. The tail starts at
/// `Layout::tail_shape`.
#[cfg_attr(not(debug_assertions), inline(always))]
pub const fn tail_of<T: ?Sized + Pun>(ptr: *const T) -> (usize, usize, usize) {
  let (layout, shape) = const { (T::LAYOUT, T::LAYOUT.tail_shape()) };
  if const { T::LAYOUT.is_unsized() } {
    // The value exists: its size does not overflow.
    let len = ptr::metadata(ptr);
    (len, len * layout.stride(), layout.head() + len * layout.stride())
  } else {
    (shape.len, shape.bytes, layout.size())
  }
}
