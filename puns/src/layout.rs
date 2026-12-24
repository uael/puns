//! Layouts of types as values, and the checksums that rules compute.
//!
//! A *layout* is what `puns` knows of a type ([Layouts](crate::reference::layouts)). [`Spec`] and
//! [`Endian`] describe a [`Scalar`](crate::Scalar), [`Dfa`] is an automaton over bytes, [`crc32`],
//! [`sum16`] and [`Crc`] are checksums of rules, and [`UNSTABLE`] tells whether the `unstable`
//! feature is enabled. The other items are for the code that `#[derive(Pun)]` writes, and are not
//! part of the public API.

use core::mem;

#[doc(hidden)]
pub use crate::discover::Desc;
use crate::{
  narrow::{self, How, fit},
  ptr,
};

// -------------------------------------------------------------------------------------------------
// `Endian`

/// The byte order of a scalar.
///
/// # Examples
///
/// ```
/// use puns::layout::Endian;
///
/// let native = if cfg!(target_endian = "little") { Endian::Little } else { Endian::Big };
/// assert_eq!(Endian::NATIVE, native);
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Endian {
  /// The least significant byte first.
  Little,
  /// The most significant byte first.
  Big,
}

impl Endian {
  /// The byte order of the target.
  pub const NATIVE: Endian =
    if cfg!(target_endian = "little") { Endian::Little } else { Endian::Big };

  #[inline]
  pub(crate) const fn is_little(self) -> bool {
    matches!(self, Endian::Little)
  }

  #[inline]
  pub(crate) const fn equals(self, other: Endian) -> bool {
    self.is_little() == other.is_little()
  }
}

// -------------------------------------------------------------------------------------------------
// `Spec`

#[derive(Copy, Clone, Debug)]
pub(crate) enum Valid {
  /// Any bytes, uninitialized bytes included.
  Uninit,
  /// Any initialized bytes.
  Any,
  /// Inclusive ranges in the scalar's byte order: sorted, disjoint, not adjacent, never empty, and
  /// never every value, which is [`Valid::Any`].
  In(&'static [(u128, u128)]),
}

/// The size, the byte order and the valid values of a scalar.
///
/// A `Spec` is the [`SPEC`](crate::Scalar::SPEC) of a [`Scalar`](crate::Scalar)
/// ([Scalars](crate::reference::layouts#scalars)).
///
/// A `Spec` *accepts* the values that a target
/// [requires](crate::reference::how_puns_decides#requirements), and is *known* to hold those that
/// every value of the type holds, whatever safe code does, which a source proves. The two differ
/// only for a field restricted by [`valid`](macro@crate::Pun#valid), which accepts fewer, and for
/// [`Spec::maybe_uninit`], known to hold anything.
///
/// # Examples
///
/// ```
/// use puns::Scalar;
///
/// assert!(bool::SPEC.contains(1) && !bool::SPEC.contains(2));
/// // A surrogate is not a `char`.
/// assert!(char::SPEC.contains(0x41) && !char::SPEC.contains(0xd800));
/// ```
#[derive(Copy, Clone, Debug)]
pub struct Spec {
  pub(crate) size: usize,
  pub(crate) endian: Endian,
  pub(crate) valid: Valid,
  /// What the scalar is *known* to hold ([`Spec`]), while `valid` is what it accepts.
  pub(crate) known: Valid,
  pub(crate) number: Number,
  /// Whether `known` is exactly what Rust allows (`bool`, `char`, `NonZero`, derived enums without
  /// fields). `rustc` puts a niche outside these values ([`assume`](crate::assume)).
  pub(crate) validity: bool,
  pub(crate) stored: Option<&'static Layout>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Number {
  Unsigned,
  Signed,
  Not,
}

#[inline]
pub(crate) const fn max_value(size: usize) -> u128 {
  if size >= 16 { u128::MAX } else { (1u128 << (8 * size)) - 1 }
}

impl Spec {
  /// Returns the scalar of the size of `T` that accepts any initialized bytes, in the target's byte
  /// order.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::Spec;
  ///
  /// let spec = Spec::any::<u16>();
  /// assert!(spec.contains(0) && spec.contains(0xffff) && !spec.contains(0x1_0000));
  /// ```
  #[inline]
  #[must_use]
  pub const fn any<T>() -> Self {
    let size = size_of::<T>();
    Self {
      size,
      endian: Endian::NATIVE,
      valid: Valid::Any,
      known: Valid::Any,
      number: Number::Unsigned,
      validity: false,
      stored: None,
    }
  }

  /// Returns the scalar of a tag of `size` bytes of an enum of the `Rust` representation.
  ///
  /// # Panics
  ///
  /// Panics if `size` is greater than 16.
  pub(crate) const fn of_size(size: usize) -> Self {
    assert!(size <= 16, "a scalar is at most 16 bytes wide");
    Self {
      size,
      endian: Endian::NATIVE,
      valid: Valid::Any,
      known: Valid::Any,
      number: Number::Unsigned,
      validity: false,
      stored: None,
    }
  }

  /// Returns the scalar of the size of `T` that accepts any bytes, uninitialized ones included.
  ///
  /// Nothing is known of a source there: it is padding.
  ///
  /// # Examples
  ///
  /// ```
  /// use core::mem::MaybeUninit;
  ///
  /// use puns::{Scalar, layout::Spec};
  ///
  /// /// A `u16` that may not be set yet.
  /// #[derive(Clone, Copy)]
  /// #[repr(transparent)]
  /// struct Slot(MaybeUninit<u16>);
  ///
  /// // SAFETY: `Slot` is `repr(transparent)` over a `MaybeUninit<u16>`, so any bytes are a valid
  /// // `Slot`, which holds no `UnsafeCell`.
  /// unsafe impl Scalar for Slot {
  ///   const SPEC: Spec = Spec::uninit::<Slot>();
  /// }
  ///
  /// // The padding byte of the tuple may be in a `Slot`.
  /// let _: [Slot; 2] = puns::pun((1u8, 2u16));
  /// ```
  #[inline]
  #[must_use]
  pub const fn uninit<T>() -> Self {
    let (size, endian) = (size_of::<T>(), Endian::NATIVE);
    Self {
      size,
      endian,
      valid: Valid::Uninit,
      known: Valid::Uninit,
      number: Number::Unsigned,
      validity: false,
      stored: None,
    }
  }

  /// Returns the scalar of the size of `T` whose value, in the byte order `endian`, is in one of
  /// `ranges`, as [`Spec::with_ranges`] takes them.
  ///
  /// # Panics
  ///
  /// Panics if `T` is not 1 to 16 bytes, or if `ranges` are not as [`Spec::with_ranges`] requires.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::{Endian, Spec};
  ///
  /// let spec = Spec::ranges::<u8>(Endian::NATIVE, &[(1, 3), (7, 7)]);
  /// assert!(spec.contains(3) && spec.contains(7) && !spec.contains(5));
  /// ```
  #[must_use]
  pub const fn ranges<T>(endian: Endian, ranges: &'static [(u128, u128)]) -> Self {
    let size = size_of::<T>();
    Self {
      size,
      endian,
      valid: Valid::Any,
      known: Valid::Any,
      number: Number::Unsigned,
      validity: false,
      stored: None,
    }
    .with_ranges(ranges)
  }

  /// Returns the same scalar, whose values are those of `ranges`.
  ///
  /// The ranges are inclusive, sorted, disjoint and not adjacent. The scalar accepts them and is
  /// known to hold them, since the type guarantees them. A single range of every value accepts any
  /// initialized bytes, as [`Spec::any`] does. To require more of a field, use
  /// [`valid`](macro@crate::Pun#valid).
  ///
  /// # Panics
  ///
  /// Panics if the scalar is not 1 to 16 bytes, if `ranges` is empty, if a range is empty or holds
  /// a value too large for the scalar, or if the ranges are not sorted, overlap or are adjacent.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::Spec;
  ///
  /// let digit = Spec::any::<u8>().with_ranges(&[(b'0' as u128, b'9' as u128)]);
  /// assert!(digit.contains(b'7'.into()) && !digit.contains(b'a'.into()));
  /// ```
  ///
  /// Adjacent ranges are written as one:
  ///
  /// ```should_panic
  /// let _ = puns::layout::Spec::any::<u8>().with_ranges(&[(0, 4), (5, 9)]);
  /// ```
  #[must_use]
  pub const fn with_ranges(self, ranges: &'static [(u128, u128)]) -> Self {
    let size = self.size;
    assert!(size >= 1 && size <= 16, "a constrained scalar must be 1 to 16 bytes wide");
    assert!(!ranges.is_empty(), "a scalar must have at least one valid value");
    let max = max_value(size);
    let mut i = 0;
    while i < ranges.len() {
      let (lo, hi) = ranges[i];
      assert!(lo <= hi && hi <= max, "scalar range is empty or out of bounds");
      if i > 0 {
        let prev = ranges[i - 1].1;
        assert!(prev < lo && lo - prev > 1, "scalar ranges must be sorted and non-adjacent");
      }
      i += 1;
    }
    let full = ranges.len() == 1 && ranges[0].0 == 0 && ranges[0].1 == max;
    let valid = if full { Valid::Any } else { Valid::In(ranges) };
    Self { valid, known: valid, ..self }
  }

  /// Returns the same scalar, in which a source may hold uninitialized bytes.
  ///
  /// A target still requires initialized bytes that `self` accepts, while nothing is known of a
  /// source, as with [`Spec::uninit`]. This describes bytes that are the scalar or padding, with no
  /// way to tell which. Requiring the scalar's values is sound in either case, and so is knowing
  /// nothing.
  ///
  /// # Panics
  ///
  /// Panics if `self` accepts any initialized bytes, or uninitialized ones.
  ///
  /// # Examples
  ///
  /// ```
  /// use core::mem::MaybeUninit;
  ///
  /// use puns::{Scalar, layout::{Endian, Spec}};
  ///
  /// /// A byte that a target requires to be 0, and that a source may hold uninitialized.
  /// #[derive(Clone, Copy)]
  /// #[repr(transparent)]
  /// struct Zero(MaybeUninit<u8>);
  ///
  /// // SAFETY: `Zero` is `repr(transparent)` over a `MaybeUninit<u8>`, so any byte, uninitialized
  /// // or not, is a valid `Zero`, which holds no `UnsafeCell`.
  /// unsafe impl Scalar for Zero {
  ///   const SPEC: Spec = Spec::ranges::<u8>(Endian::NATIVE, &[(0, 0)]).maybe_uninit();
  /// }
  ///
  /// // As a target, a `Zero` requires the byte 0.
  /// assert!(puns::from_bytes::<Zero>(&[0]).is_ok() && puns::from_bytes::<Zero>(&[3]).is_err());
  /// ```
  #[must_use]
  pub const fn maybe_uninit(self) -> Self {
    assert!(
      matches!(self.valid, Valid::In(_)),
      "only a scalar that restricts its values may also be uninitialized"
    );
    Self { known: Valid::Uninit, ..self }
  }

  #[inline]
  pub(crate) const fn may_be_uninit(&self) -> bool {
    matches!(self.known, Valid::Uninit)
  }

  /// Returns the same scalar, whose bytes are not an integer.
  ///
  /// This is the scalar of a floating-point number, a `bool`, a `char` or an enum, which a rule
  /// does not read as a field ([Fields in a rule](crate::reference::rules#fields-in-a-rule)).
  ///
  /// # Examples
  ///
  /// The `SPEC` of `f32` is `Spec::any::<f32>().not_a_number()`, so a rule does not read it:
  ///
  /// ```compile_fail,E0080
  /// #[derive(puns::Pun)]
  /// #[repr(C)]
  /// #[pun(assert(x > 0))]
  /// struct Reading {
  ///   x: f32,
  /// }
  ///
  /// let _ = puns::from_bytes::<Reading>(&[0; 4]);
  /// ```
  #[must_use]
  pub const fn not_a_number(self) -> Self {
    Self { number: Number::Not, ..self }
  }

  /// Returns the same scalar, whose bytes are a signed integer in two's complement.
  ///
  /// A rule reads such a field only under a cast (`field as u128`, `field as u16`), which
  /// sign-extends it as Rust does ([Fields in a rule](crate::reference::rules#fields-in-a-rule)).
  ///
  /// # Examples
  ///
  /// The `SPEC` of [`i16be`](crate::num::i16be) is
  /// `Spec::any::<i16be>().with_endian(Endian::Big).signed()`:
  ///
  /// ```
  /// use puns::{Pun, num::i16be};
  ///
  /// /// A change of -10 to 10: `-3 as u16` is `0xfffd`, as in Rust.
  /// #[derive(Pun)]
  /// #[repr(C)]
  /// #[pun(assert((delta as u16) <= 10 || (delta as u16) >= 0xfff6))]
  /// struct Change {
  ///   delta: i16be,
  /// }
  ///
  /// assert!(puns::from_bytes::<Change>(&(-3i16).to_be_bytes()).is_ok());
  /// assert!(puns::from_bytes::<Change>(&(-11i16).to_be_bytes()).is_err());
  /// ```
  #[must_use]
  pub const fn signed(self) -> Self {
    Self { number: Number::Signed, ..self }
  }

  #[must_use]
  pub(crate) const fn validity(self) -> Self {
    Self { validity: true, ..self }
  }

  /// Returns the same scalar, whose bytes are a value of the type `T`, of the same size.
  ///
  /// Declare it for a struct around a type with a niche, such as a `NonZero`. The scalar's niche is
  /// then that of `T`, in the bytes and byte order of `T`, whatever the scalar accepts, so `puns`
  /// [assumes](crate::reference::layouts#what-puns-assumes) the layout of an `Option` of it, which
  /// is otherwise unspecified without the `unstable` feature. A struct around a `u8` whose
  /// constructor keeps it from 1 to 5 is a `u8`, which has no niche, so its `Option` has a tag.
  /// Only the niche is read from `T`, not its alignment: the enum is laid out with the scalar's, so
  /// a `repr(C, packed)` struct around a `NonZero<i32>` declares `NonZero<i32>`.
  /// A false declaration fails to compile, so it is not a condition of the `# Safety` of
  /// [`Scalar`](crate::Scalar).
  ///
  /// # Panics
  ///
  /// Panics if `T` does not have the scalar's size. In the `SPEC` of a [`Scalar`](crate::Scalar),
  /// this is a compile error.
  ///
  /// # Examples
  ///
  /// ```
  /// use core::num::NonZero;
  ///
  /// use puns::{Scalar, layout::{Endian, Spec}};
  ///
  /// #[derive(Clone, Copy, Debug, PartialEq)]
  /// #[repr(transparent)]
  /// struct U32le(NonZero<u32>);
  ///
  /// // SAFETY: `U32le` is `repr(transparent)` over a `NonZero<u32>`, so it is any four initialized
  /// // bytes but zeros, which `SPEC` accepts, and it holds no `UnsafeCell`.
  /// unsafe impl Scalar for U32le {
  ///   const SPEC: Spec = Spec::ranges::<U32le>(Endian::Little, &[(1, u32::MAX as u128)])
  ///     .stored_as::<NonZero<u32>>();
  /// }
  ///
  /// // `None` is the zeros of the `NonZero`, so an `Option<U32le>` is 4 bytes, proven.
  /// assert_eq!(puns::pun::<Option<U32le>, [u8; 4]>(None), [0; 4]);
  /// assert_eq!(puns::try_pun::<[u8; 4], Option<U32le>>([0; 4]), Ok(None));
  /// ```
  #[must_use]
  pub const fn stored_as<T: crate::Pun>(self) -> Self {
    assert!(
      size_of::<T>() == self.size,
      "the type that the bytes of a scalar are must have the size of the scalar"
    );
    Self { stored: Some(const { &T::LAYOUT }), ..self }
  }

  /// Returns whether `T` has a size of 0.
  #[doc(hidden)]
  #[must_use]
  pub const fn is_zero_sized<T>() -> bool {
    size_of::<T>() == 0
  }

  /// Returns [`Spec::ranges`] in the target's byte order, not a number: the scalar of an enum
  /// without fields.
  ///
  /// # Panics
  ///
  /// Panics as [`Spec::ranges`] does.
  #[doc(hidden)]
  #[must_use]
  pub const fn native_ranges<T>(ranges: &'static [(u128, u128)]) -> Self {
    // An enum without fields: Rust allows exactly its discriminants.
    Self::ranges::<T>(Endian::NATIVE, ranges).not_a_number().validity()
  }

  /// Returns `sorted_ranges` of `values`.
  #[doc(hidden)]
  #[must_use]
  pub const fn sorted_ranges<const N: usize>(values: [u128; N]) -> ([(u128, u128); N], usize) {
    sorted_ranges(values)
  }

  /// Returns [`range`] of these bounds.
  ///
  /// # Panics
  ///
  /// Panics if the range is empty.
  #[doc(hidden)]
  #[must_use]
  pub const fn range<T>(start: Option<u128>, end: Option<u128>, inclusive: bool) -> (u128, u128) {
    range::<T>(start, end, inclusive)
  }

  /// Returns [`merge_ranges`] of `ranges`.
  #[doc(hidden)]
  #[must_use]
  pub const fn merge_ranges<const N: usize>(
    ranges: [(u128, u128); N],
  ) -> ([(u128, u128); N], usize) {
    merge_ranges(ranges)
  }

  /// Returns [`bits_of`] of `value`.
  ///
  /// # Panics
  ///
  /// Panics if `T` is larger than 16 bytes.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - Every byte of `value` is initialized.
  #[doc(hidden)]
  #[must_use]
  pub const unsafe fn bits_of<T>(value: T) -> u128 {
    // SAFETY: Every byte of `value` is initialized, by contract on the caller. This is the
    // requirement of `bits_of`.
    unsafe { bits_of(value) }
  }

  /// Returns whether the scalar requires more than its type guarantees (`#[pun(valid(..))]`), so
  /// that a requirement of the source proves it.
  #[inline]
  pub(crate) const fn is_soft(&self) -> bool {
    matches!(self.known, Valid::Any) && matches!(self.valid, Valid::In(_))
  }

  /// Returns the same scalar, whose value is its bytes in the byte order `endian`.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::{Pun, Scalar, layout::{Endian, Spec}};
  ///
  /// /// Two bytes that a rule reads as a big-endian number.
  /// #[derive(Clone, Copy)]
  /// #[repr(transparent)]
  /// struct Port([u8; 2]);
  ///
  /// // SAFETY: `Port` is `repr(transparent)` over a `[u8; 2]`, so it is any two initialized bytes,
  /// // which `SPEC` accepts, and it holds no `UnsafeCell`.
  /// unsafe impl Scalar for Port {
  ///   const SPEC: Spec = Spec::any::<Port>().with_endian(Endian::Big);
  /// }
  ///
  /// #[derive(Pun)]
  /// #[repr(C)]
  /// #[pun(assert(port == 80))]
  /// struct Http {
  ///   port: Port,
  /// }
  ///
  /// assert!(puns::from_bytes::<Http>(&[0, 80]).is_ok());
  /// assert!(puns::from_bytes::<Http>(&[80, 0]).is_err());
  /// ```
  #[inline]
  #[must_use]
  pub const fn with_endian(self, endian: Endian) -> Self {
    Self { endian, ..self }
  }

  /// Returns whether the scalar is at most 16 bytes and initialized in every value, so that
  /// [`Spec::load`] can read it.
  #[doc(hidden)]
  #[must_use]
  pub const fn is_integer(&self) -> bool {
    self.size <= 16 && !matches!(self.known, Valid::Uninit) && !matches!(self.valid, Valid::Uninit)
  }

  /// Returns the scalar at `ptr`, read as an unsigned integer in its byte order.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - [`Spec::is_integer`] is `true` of `self`.
  /// - `ptr` is valid for reads of `self.size` bytes, which are initialized. It need not be
  ///   aligned.
  #[doc(hidden)]
  #[inline(always)]
  #[must_use]
  pub const unsafe fn load(&self, ptr: *const u8) -> u128 {
    // SAFETY: `self.is_integer()` is `true`, by contract on the caller, so `self.size` is at most
    // 16. `ptr` is valid for reads of `self.size` initialized bytes, by contract on the caller.
    // These are the requirements of `load`.
    unsafe { load(ptr, self.size, self.endian) }
  }

  #[inline]
  pub(crate) const fn is_constrained(&self) -> bool {
    matches!(self.valid, Valid::In(_))
  }

  /// Returns whether the scalar accepts `value`, the value of its bytes as an unsigned integer.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::{Endian, Spec};
  ///
  /// let spec = Spec::ranges::<u8>(Endian::NATIVE, &[(1, 9)]);
  /// assert!(spec.contains(1) && spec.contains(9));
  /// assert!(!spec.contains(0) && !spec.contains(10));
  /// ```
  #[must_use]
  pub const fn contains(&self, value: u128) -> bool {
    match self.valid {
      Valid::Uninit | Valid::Any => self.size >= 16 || value <= max_value(self.size),
      Valid::In(ranges) => contains(ranges, value),
    }
  }

  /// Returns whether the scalar accepts the value of its bytes at `ptr`.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - If the scalar accepts some values but not all (`Spec::ranges`), `ptr` is valid for reads of
  ///   `self.size` bytes, which are initialized. It need not be aligned.
  #[inline(always)]
  pub(crate) const unsafe fn matches(&self, ptr: *const u8) -> bool {
    match self.valid {
      Valid::Uninit | Valid::Any => true,
      // SAFETY: The scalar accepts some values but not all, so `ptr` is valid for reads of
      // `self.size` initialized bytes, by contract on the caller. Only `Spec::with_ranges` makes a
      // `Valid::In`, and it asserts that the size is 1 to 16. These are the requirements of `load`.
      Valid::In(ranges) => contains(ranges, unsafe { load(ptr, self.size, self.endian) }),
    }
  }
}

/// Returns whether `value` is in one of the inclusive `ranges`, whose bounds must be in order.
#[inline(always)]
pub(crate) const fn contains(ranges: &[(u128, u128)], value: u128) -> bool {
  let mut i = 0;
  // A few ranges: a comparison each, without a branch, so that the validation of a slice can be
  // vectorized (see `validate::validate_elems`).
  if ranges.len() <= 8 {
    let mut found = false;
    while i < ranges.len() {
      found |= value.wrapping_sub(ranges[i].0) <= ranges[i].1 - ranges[i].0;
      i += 1;
    }
    return found;
  }
  while i < ranges.len() {
    if ranges[i].0 <= value && value <= ranges[i].1 {
      return true;
    }
    i += 1;
  }
  false
}

/// Returns the unsigned integer of `size` bytes at `ptr`, in the byte order `endian`.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `size` is at most 16.
/// - `ptr` is valid for reads of `size` bytes, which are initialized. It need not be aligned.
#[inline(always)]
pub(crate) const unsafe fn load(ptr: *const u8, size: usize, endian: Endian) -> u128 {
  let mut buf = [0u8; 16];
  // SAFETY: This satisfies the safety contract of `copy_nonoverlapping` [1]:
  // - `ptr` is valid for reads of `size` bytes, by contract on the caller.
  // - `buf` is 16 bytes, and `size <= 16`, by contract on the caller. So the `size` bytes at
  //   `buf` or at `buf + 16 - size` are valid for writes, and `add(16 - size)` stays within `buf`.
  // - A `u8` is aligned at any address.
  // - `buf` is a local of this function, which no pointer from the caller reaches, so the two
  //   regions do not overlap.
  // The bytes of `buf` are then initialized, those that are copied by contract on the caller.
  //
  // [1] Per https://doc.rust-lang.org/1.99.0/core/ptr/fn.copy_nonoverlapping.html:
  //
  //     Behavior is undefined if any of the following conditions are violated:
  //
  //     - `src` must be valid for reads of `count * size_of::<T>()` bytes or that number must be
  //       0.
  //     - `dst` must be valid for writes of `count * size_of::<T>()` bytes or that number must
  //       be 0.
  //     - Both `src` and `dst` must be properly aligned.
  //     - The region of memory beginning at `src` with a size of `count * size_of::<T>()` bytes
  //       must not overlap with the region of memory beginning at `dst` with the same size.
  unsafe {
    match endian {
      Endian::Little => {
        core::ptr::copy_nonoverlapping(ptr, buf.as_mut_ptr(), size);
        u128::from_le_bytes(buf)
      }
      Endian::Big => {
        core::ptr::copy_nonoverlapping(ptr, buf.as_mut_ptr().add(16 - size), size);
        u128::from_be_bytes(buf)
      }
    }
  }
}

#[inline(always)]
pub(crate) const fn sign_extend(value: u128, size: usize) -> u128 {
  if size >= 16 {
    return value;
  }
  let shift = 128 - 8 * size as u32;
  ((value << shift).cast_signed() >> shift).cast_unsigned()
}

/// Returns the inclusive ranges of `values`, sorted, disjoint and not adjacent, and their count:
/// they are the first elements of the array, and the others are `(0, 0)`.
#[must_use]
#[doc(hidden)]
pub const fn sorted_ranges<const N: usize>(mut values: [u128; N]) -> ([(u128, u128); N], usize) {
  // Insertion sort.
  let mut i = 1;
  while i < N {
    let mut j = i;
    while j > 0 && values[j - 1] > values[j] {
      values.swap(j - 1, j);
      j -= 1;
    }
    i += 1;
  }
  // Merge duplicates and neighbors.
  let (mut ranges, mut len, mut i) = ([(0, 0); N], 0, 0);
  while i < N {
    if len > 0 && values[i] - ranges[len - 1].1 <= 1 {
      ranges[len - 1].1 = values[i];
    } else {
      ranges[len] = (values[i], values[i]);
      len += 1;
    }
    i += 1;
  }
  (ranges, len)
}

// -------------------------------------------------------------------------------------------------
// `Layout`

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Uniform {
  No,
  Pad,
  Any,
}

/// What a layout has in common with every layout that Rust allows ([Unspecified
/// layouts](crate::reference::layouts#unspecified-layouts)). Without the `unstable` feature, a
/// layout that is not `fixed` is opaque to the analysis, with the exception that [Unspecified
/// layouts](crate::analysis#unspecified-layouts) states.
#[derive(Copy, Clone, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "six facts of a layout, each asked alone")]
pub(crate) struct Stable {
  /// The offsets of the parts and the size are the same in every layout that Rust allows, or every
  /// layout is the same bytes (`Layout::rust`).
  pub(crate) fixed: bool,
  /// Each byte belongs to the same part in every layout. It is `fixed`, except for a struct whose
  /// field orders all make the same bytes, such as `(u8, u8)`.
  pub(crate) ordered: bool,
  /// The size is the same in every layout.
  pub(crate) size: bool,
  /// Every part, at any depth, is `fixed`.
  pub(crate) deep: bool,
  /// Every byte is initialized in every layout. Used only if not `fixed`.
  pub(crate) init: bool,
  /// Rust specifies the representation of the node itself, or `puns` assumes it
  /// ([`Layout::assumed`]). A specified node may still not be `fixed`, where the size of a part is
  /// not.
  pub(crate) specified: bool,
}

impl Stable {
  pub(crate) const FIXED: Self = Self::computed(true, true);

  const fn opaque(size: bool, init: bool) -> Self {
    Self { fixed: false, ordered: false, size, deep: false, init: size && init, specified: false }
  }

  const fn computed(size: bool, deep: bool) -> Self {
    Self { fixed: size, ordered: size, size, deep: size && deep, init: false, specified: true }
  }

  const fn of_parts(parts: &[Field]) -> Self {
    let (mut size, mut deep, mut i) = (true, true, 0);
    while i < parts.len() {
      size &= parts[i].layout.stable.size;
      deep &= parts[i].layout.stable.deep;
      i += 1;
    }
    Self::computed(size, deep)
  }

  const fn of_variants(variants: &[Variant]) -> Self {
    let (mut size, mut deep, mut i) = (true, true, 0);
    while i < variants.len() {
      size &= variants[i].layout.stable.size;
      deep &= variants[i].layout.stable.deep;
      i += 1;
    }
    Self::computed(size, deep)
  }

  const fn of_part(part: &Layout) -> Self {
    Self::computed(part.stable.size, part.stable.deep)
  }
}

/// The identity of a type, which tells two types apart where their layouts are the same.
///
/// [The same type](crate::reference::layouts#the-same-type) says what it is for, and [How the
/// derive names a type](crate::reference::layouts#how-the-derive-names-a-type) how the derive makes
/// one. Two identities are equal only if both are known, with the same name, length and parameters,
/// except that `ManuallyDrop<T>` is `T` (`Id::equals`). [`Id::NONE`], and an identity with a
/// parameter that has none, equals no identity, not even itself.
#[doc(hidden)]
#[derive(Copy, Clone, Debug)]
pub struct Id {
  name: &'static str,
  args: &'static [Id],
  /// The length of an array, or the value that tells apart types of one name, such as that of a
  /// const parameter. An aim compares nothing else of two pointees of one size and alignment, so it
  /// is the whole value.
  len: u128,
}

impl Id {
  /// The identity of a type that has none, equal to no identity.
  pub const NONE: Self = Self { name: "", args: &[], len: 0 };

  pub(crate) const MANUALLY_DROP: &'static str = "ManuallyDrop";

  /// Returns the identity of the type `name`, whose parameters have the identities `args`.
  #[doc(hidden)]
  #[must_use]
  pub const fn new(name: &'static str, args: &'static [Id]) -> Self {
    Self { name, args, len: 0 }
  }

  /// Returns the identity of the type `name` of the length or the value `len`, whose parameters have
  /// the identities `args`.
  #[doc(hidden)]
  #[must_use]
  pub const fn sized(name: &'static str, args: &'static [Id], len: u128) -> Self {
    Self { name, args, len }
  }

  /// Returns the identity of the value of a const parameter. On stable Rust, a const parameter is an
  /// integer, a `bool` or a `char`, whose type the generic type declares, so distinct values of one
  /// parameter are distinct `i128`s and identities.
  #[doc(hidden)]
  #[must_use]
  pub const fn value(value: i128) -> Self {
    Self::sized("const", &[], value.cast_unsigned())
  }

  pub(crate) const fn known(&self) -> bool {
    if self.name.is_empty() {
      return false;
    }
    let mut i = 0;
    while i < self.args.len() {
      if !self.args[i].known() {
        return false;
      }
      i += 1;
    }
    true
  }

  const fn unwrapped(&self) -> &Self {
    let mut id = self;
    while id.args.len() == 1 && same_name(id.name, Self::MANUALLY_DROP) {
      id = &id.args[0];
    }
    id
  }

  /// Returns whether `self` and `other` are of the same type once the `ManuallyDrop`s that wrap the
  /// whole of either are taken off. Those of a parameter stay, since `-Zrandomize-layout` may
  /// arrange `S<ManuallyDrop<u8>, u16>` and `S<u8, u16>` differently.
  pub(crate) const fn equals(&self, other: &Id) -> bool {
    self.unwrapped().same(other.unwrapped())
  }

  /// Returns a hash of the identity as [`Id::equals`] compares it. Equal hashes do not prove equal
  /// identities.
  pub(crate) const fn key(&self) -> u64 {
    self.unwrapped().hash(0xcbf2_9ce4_8422_2325)
  }

  const fn hash(&self, mut h: u64) -> u64 {
    const PRIME: u64 = 0x0100_0000_01b3;
    let name = self.name.as_bytes();
    let mut i = 0;
    while i < name.len() {
      h = (h ^ name[i] as u64).wrapping_mul(PRIME);
      i += 1;
    }
    h = (h ^ self.len as u64).wrapping_mul(PRIME);
    h = (h ^ (self.len >> 64) as u64).wrapping_mul(PRIME);
    let mut i = 0;
    while i < self.args.len() {
      h = self.args[i].hash(h);
      i += 1;
    }
    h
  }

  const fn same(&self, other: &Id) -> bool {
    if !self.known() || !other.known() || self.len != other.len {
      return false;
    }
    if !same_name(self.name, other.name) || self.args.len() != other.args.len() {
      return false;
    }
    let mut i = 0;
    while i < self.args.len() {
      if !self.args[i].same(&other.args[i]) {
        return false;
      }
      i += 1;
    }
    true
  }
}

const fn same_name(a: &str, b: &str) -> bool {
  let (a, b) = (a.as_bytes(), b.as_bytes());
  if a.len() != b.len() {
    return false;
  }
  let mut i = 0;
  while i < a.len() {
    if a[i] != b[i] {
      return false;
    }
    i += 1;
  }
  true
}

#[derive(Copy, Clone, Debug)]
pub(crate) enum Kind {
  /// A scalar, which is also the layout of an enum without fields.
  Scalar(Spec),
  Array(&'static Layout, usize),
  Slice(&'static Layout),
  /// A struct: its fields, sorted by offset, and its rules. This is also the layout of a variant,
  /// of padding, and of `MaybeUninit`.
  Struct(&'static [Field], &'static [Rule]),
  Pattern(&'static Dfa),
  /// An enum with fields, a union, or a type without values: a tag, and the fields of the variant
  /// that the tag selects.
  Enum(&'static Enum),
}

/// The tag and the variants of an enum with fields, or the fields of a union.
#[derive(Debug)]
#[doc(hidden)]
pub struct Enum {
  /// The tag, a scalar of size 0 for a union and a type without values.
  pub(crate) tag: Field,
  pub(crate) variants: &'static [Variant],
  /// The size and alignment that the representation gives, before any `align(N)`. Unused for a
  /// union.
  pub(crate) specified: (usize, usize),
  /// Whether this is a union, whose variants are its fields, valid if one of them is.
  pub(crate) union: bool,
}

#[doc(hidden)]
impl Enum {
  /// Returns the enum that `repr(C)`, `repr(u8)` or another integer type, or both, specify, laid
  /// out as RFC 2195 describes.
  ///
  /// Each variant is a `repr(C)` struct of its fields, its *shadow*, of the size and alignment in
  /// `shadows`. With `repr(C)`, the tag is `outside` the shadows, which start at `fields`
  /// ([`Enum::fields`]). With an integer type alone, the tag starts each shadow, and `fields` is 0.
  ///
  /// # Panics
  ///
  /// Panics if `fields` is not where the shadows start, or if the size of the enum overflows a
  /// `usize`.
  #[must_use]
  pub const fn new(
    tag: &'static Layout,
    outside: bool,
    shadows: &[(usize, usize)],
    fields: usize,
    variants: &'static [Variant],
  ) -> Self {
    let (mut size, mut align, mut i) = (0, 1, 0);
    while i < shadows.len() {
      if shadows[i].0 > size {
        size = shadows[i].0;
      }
      if shadows[i].1 > align {
        align = shadows[i].1;
      }
      i += 1;
    }
    let specified = if outside {
      assert!(fields == Self::fields(tag, shadows), "not where the fields of the variants are");
      let align = if tag.align > align { tag.align } else { align };
      (tail_offset(fields + size, align), align)
    } else {
      assert!(fields == 0, "not where the fields of the variants are");
      (tail_offset(size, align), align)
    };
    Self { tag: Field::new(0, tag), variants, specified, union: false }
  }

  /// Returns the enum of the `Rust` representation that `rustc` laid out, as `discover.rs` found
  /// it.
  #[doc(hidden)]
  #[must_use]
  pub const fn discovered(
    tag: &'static Layout,
    offset: usize,
    variants: &'static [Variant],
    specified: (usize, usize),
  ) -> Self {
    Self { tag: Field::new(offset, tag), variants, specified, union: false }
  }

  /// Returns the `repr(C)` union of `fields`.
  #[doc(hidden)]
  #[must_use]
  pub const fn union(fields: &'static [Variant]) -> Self {
    Self { tag: Field::new(0, &NO_TAG), variants: fields, specified: (0, 1), union: true }
  }

  const NEVER: Self =
    Self { tag: Field::new(0, &NO_TAG), variants: &[], specified: (0, 1), union: false };

  /// Returns where the variants' fields start in a `repr(C)` enum, whose tag is outside the
  /// `shadows` (`Enum::new`).
  ///
  /// # Panics
  ///
  /// Panics if the offset overflows a `usize`.
  #[must_use]
  pub const fn fields(tag: &Layout, shadows: &[(usize, usize)]) -> usize {
    let (mut align, mut i) = (1, 0);
    while i < shadows.len() {
      if shadows[i].1 > align {
        align = shadows[i].1;
      }
      i += 1;
    }
    tail_offset(tag.size, align)
  }
}

/// A variant of an enum with fields, or a field of a union.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub struct Variant {
  /// The value of the tag for this variant, if `ranges` is `None`. Otherwise, the index of the
  /// variant ([`Layout::variant_tag`]).
  pub(crate) tag: u128,
  /// The values of the tag for this variant, as sorted inclusive ranges, if they are not `tag`
  /// alone.
  pub(crate) ranges: Option<&'static [(u128, u128)]>,
  pub(crate) holds_tag: bool,
  /// The enum when it is this variant, a struct of its fields in which the tag is padding, except
  /// in the variant that holds it.
  pub(crate) layout: &'static Layout,
}

#[derive(Copy, Clone)]
pub(crate) struct Tags {
  one: (u128, u128),
  ranges: Option<&'static [(u128, u128)]>,
}

impl Tags {
  pub(crate) const fn range(lo: u128, hi: u128) -> Self {
    Self { one: (lo, hi), ranges: None }
  }

  /// Returns the set of the values of `ranges`, which must be sorted.
  pub(crate) const fn of(ranges: &'static [(u128, u128)]) -> Self {
    Self { one: (0, 0), ranges: Some(ranges) }
  }

  pub(crate) const fn len(&self) -> usize {
    match self.ranges {
      Some(ranges) => ranges.len(),
      None => 1,
    }
  }

  /// Returns the `index`th range.
  ///
  /// # Panics
  ///
  /// Panics if `index` is not less than [`Tags::len`], unless the set is one range.
  pub(crate) const fn get(&self, index: usize) -> (u128, u128) {
    match self.ranges {
      Some(ranges) => ranges[index],
      None => self.one,
    }
  }

  pub(crate) const fn has(&self, value: u128) -> bool {
    let mut i = 0;
    while i < self.len() {
      let (lo, hi) = self.get(i);
      if lo <= value && value <= hi {
        return true;
      }
      i += 1;
    }
    false
  }

  pub(crate) const fn meets(&self, other: &Tags) -> bool {
    let (mut mine, mut theirs) = (0, 0);
    while mine < self.len() && theirs < other.len() {
      let ((lo, hi), (other_lo, other_hi)) = (self.get(mine), other.get(theirs));
      if lo <= other_hi && other_lo <= hi {
        return true;
      }
      if hi < other_hi {
        mine += 1;
      } else {
        theirs += 1;
      }
    }
    false
  }

  pub(crate) const fn within(&self, other: &Tags) -> bool {
    let mut i = 0;
    while i < self.len() {
      let ((lo, hi), mut j, mut inside) = (self.get(i), 0, false);
      while j < other.len() {
        let (a, b) = other.get(j);
        inside |= a <= lo && hi <= b;
        j += 1;
      }
      if !inside {
        return false;
      }
      i += 1;
    }
    true
  }

  const fn equals(&self, other: &Tags) -> bool {
    if self.len() != other.len() {
      return false;
    }
    let mut index = 0;
    while index < self.len() {
      let (mine, theirs) = (self.get(index), other.get(index));
      if mine.0 != theirs.0 || mine.1 != theirs.1 {
        return false;
      }
      index += 1;
    }
    true
  }
}

#[doc(hidden)]
impl Variant {
  /// Returns the variant whose tag is `tag`, and whose fields are `layout`.
  #[must_use]
  pub const fn new(tag: u128, layout: &'static Layout) -> Self {
    Self { tag, ranges: None, holds_tag: false, layout }
  }

  /// Returns the tags of the variants of `E`, an enum with fields and a primitive or `C`
  /// representation, as unsigned integers in the target's byte order.
  ///
  /// `tags` are the variants of `T`, the enum without fields that the derive declares with the
  /// discriminants of `E`. A name in a discriminant may mean another item there, so each tag is
  /// compared with that of `E`. If `samples[i]` is a value of the variant `i`, it starts with its
  /// tag ([RFC 2195]), which must be the bytes of `tags[i]`. Otherwise, `declared[i]` tells whether
  /// the tag is known: `Some(true)` for an expression without a macro or an attribute that the
  /// derive parsed whole, `Some(false)` for another, and `None` for no discriminant, known if the
  /// tag before it is (the first is 0). A variant of which a value may exist (`exists`) needs a
  /// known tag.
  ///
  /// [RFC 2195]: https://rust-lang.github.io/rfcs/2195-really-tagged-unions.html
  ///
  /// # Panics
  ///
  /// Panics if `T` is larger than 16 bytes, or larger than `E`, if a sample does not start with the
  /// bytes of its variant of `T`, or if a variant of which a value may exist has no sample and a
  /// tag that is not known.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - Every byte of each of `tags` is initialized.
  /// - The first `size_of::<T>()` bytes of each sample are initialized.
  #[doc(hidden)]
  #[must_use]
  pub const unsafe fn declared_tags<E, T, const N: usize>(
    tags: &[T; N],
    samples: &Samples<E, N>,
    declared: [Option<bool>; N],
    exists: [bool; N],
  ) -> [u128; N] {
    let size = size_of::<T>();
    assert!(size <= 16, "an enum without fields cannot be larger than 16 bytes");
    assert!(size <= size_of::<E>(), "the tag is larger than the enum");
    let (mut bits, mut known, mut i) = ([0; N], true, 0);
    while i < N {
      // SAFETY: `size <= 16`, which is asserted above. `tags[i]` is a `T` in `tags`, a reference,
      // so it is valid for reads of `size` bytes, which are initialized, by contract on the caller.
      // These are the requirements of `load`.
      bits[i] = unsafe { load((&raw const tags[i]).cast(), size, Endian::NATIVE) };
      known = match &samples[i] {
        Some(sample) => {
          // SAFETY: `size <= 16`, and `size <= size_of::<E>()`, which are asserted above.
          // `sample` is a `MaybeUninit<E>` in `samples`, a reference, so it is valid for reads of
          // its first `size` bytes, which are initialized, by contract on the caller. These are
          // the requirements of `load`.
          let tag = unsafe { load(sample.as_ptr().cast(), size, Endian::NATIVE) };
          assert!(tag == bits[i], "a discriminant has another value where the derive declares it");
          true
        }
        None => match declared[i] {
          Some(literal) => literal,
          None => known,
        },
      };
      assert!(
        known || !exists[i],
        "the tag of a variant without a sample is not known: its discriminant must hold no macro \
         and no attribute, or it must have none after a variant whose tag is known"
      );
      i += 1;
    }
    bits
  }

  /// Returns the `index`th variant of an enum of the `Rust` representation, as `discover.rs` found
  /// it.
  #[doc(hidden)]
  #[must_use]
  pub const fn discovered(
    index: usize,
    ranges: &'static [(u128, u128)],
    holds_tag: bool,
    layout: &'static Layout,
  ) -> Self {
    Self { tag: index as u128, ranges: Some(ranges), holds_tag, layout }
  }

  pub(crate) const fn tags(&self) -> Tags {
    Tags { one: (self.tag, self.tag), ranges: self.ranges }
  }

  /// Returns whether some value of the tag selects the variant, and its fields have values.
  pub(crate) const fn is_present(&self) -> bool {
    !matches!(self.ranges, Some(ranges) if ranges.is_empty()) && self.layout.is_inhabited()
  }

  /// Returns whether some value of the tag selects the variant, and a value of its fields may
  /// exist.
  pub(crate) const fn may_exist(&self) -> bool {
    !matches!(self.ranges, Some(ranges) if ranges.is_empty()) && self.layout.may_exist()
  }

  /// Returns the fields of the variant, sorted by offset from the start of the enum.
  ///
  /// # Panics
  ///
  /// Panics if the layout of the variant is not a struct.
  pub(crate) const fn fields(&self) -> &'static [Field] {
    let Kind::Struct(fields, _) = self.layout.kind else { panic!("not a variant") };
    fields
  }
}

/// A field of a struct or of a variant.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub struct Field {
  /// The offset of the field in its struct, or in its enum for the field of a variant.
  pub(crate) offset: usize,
  pub(crate) layout: &'static Layout,
  pub(crate) index: usize,
  /// The number of leaves ([`Layout::leaves`]) of the fields declared before this one.
  pub(crate) leaf: usize,
  pub(crate) restricted: bool,
}

#[doc(hidden)]
impl Field {
  /// Returns the field at `offset` in its struct, of the layout `layout`.
  #[inline]
  #[must_use]
  pub const fn new(offset: usize, layout: &'static Layout) -> Self {
    Self { offset, layout, index: 0, leaf: 0, restricted: false }
  }

  /// Returns the field at `offset`, with the scalar `layout`, which requires more than the field
  /// type guarantees.
  ///
  /// # Panics
  ///
  /// Panics if `layout` is not a scalar.
  #[inline]
  #[must_use]
  pub const fn restricted(offset: usize, layout: &'static Layout) -> Self {
    assert!(matches!(layout.kind, Kind::Scalar(_)), "only scalar fields can be restricted");
    Self { offset, layout, index: 0, leaf: 0, restricted: true }
  }

  /// Returns the scalar of the field if it is restricted (`Field::restricted`), and `None`
  /// otherwise.
  #[doc(hidden)]
  #[must_use]
  pub const fn restriction(&self) -> Option<Spec> {
    match self.layout.kind {
      Kind::Scalar(spec) if self.restricted => Some(spec),
      _ => None,
    }
  }

  /// Returns the offset of the field in its struct, or in its enum for the field of a variant.
  #[doc(hidden)]
  #[must_use]
  pub const fn offset(&self) -> usize {
    self.offset
  }

  /// Returns the number of leaves of the fields declared before this one.
  #[doc(hidden)]
  #[must_use]
  pub const fn leaf(&self) -> usize {
    self.leaf
  }
}

/// The layout of a type.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub struct Layout {
  pub(crate) kind: Kind,
  /// The size of the type if it is `Sized`, and otherwise the offset of the first element of its
  /// tail slice.
  pub(crate) size: usize,
  pub(crate) align: usize,
  /// The size of an element of the tail slice, or 0 if the type is `Sized`.
  pub(crate) tail: usize,
  /// Whether the type is unsized, ending with a slice or a pattern.
  pub(crate) unsized_: bool,
  /// The number of leaves, the parts that the validation may have to check: scalars that accept
  /// only some values, patterns, enums with fields, unions, types without values, and the rules
  /// of a struct, its last leaves, in order ([`Layout::rule_leaf`]). The element of an array or a
  /// slice counts once.
  pub(crate) leaves: usize,
  pub(crate) uniform: Uniform,
  /// Whether a struct in the layout, at any depth, has rules. Those in the variants of an enum do
  /// not count, since the enum is checked as a whole.
  pub(crate) has_rules: bool,
  pub(crate) stable: Stable,
  pub(crate) id: Id,
}

#[derive(Copy, Clone)]
pub(crate) enum Shape {
  Scalar(Spec),
  Array(usize),
  Slice,
  Struct,
  Pattern(&'static Dfa),
  Enum(&'static Enum),
}

/// Returns the last of `fields` as declared, wherever its offset is. There must be one.
const fn last_declared(fields: &'static [Field]) -> &'static Field {
  let (mut last, mut i) = (&fields[0], 1);
  while i < fields.len() {
    if fields[i].index > last.index {
      last = &fields[i];
    }
    i += 1;
  }
  last
}

/// Returns `value` rounded up to a multiple of `align`, or `None` if that overflows a `usize`.
///
/// `align` must be a power of two.
#[inline]
pub(crate) const fn round_up(value: usize, align: usize) -> Option<usize> {
  match value.checked_add(align - 1) {
    Some(v) => Some(v & !(align - 1)),
    None => None,
  }
}

/// Returns the offset of a field of a `repr(C)` struct, as the representation specifies it: `end`,
/// where the previous field ends (0 for the first), rounded up to `align`, the alignment of the
/// field type, a power of two.
///
/// # Panics
///
/// Panics if the offset overflows a `usize`.
#[doc(hidden)]
#[must_use]
pub const fn tail_offset(end: usize, align: usize) -> usize {
  match round_up(end, align) {
    Some(offset) => offset,
    None => panic!("struct is too large"),
  }
}

const NO_TAG: Layout = Layout::scalar::<()>(Spec::any::<()>());

/// Does nothing. `Layout::PIN` holds instances of it, whose types name the types it pins.
fn pin<T>(_: T) {}

/// Whether the `unstable` feature is enabled.
///
/// [The `unstable` feature](crate::reference::layouts#the-unstable-feature) says what the
/// feature changes.
pub const UNSTABLE: bool = cfg!(feature = "unstable");

#[doc(hidden)]
impl Layout {
  /// The types whose functions the derive calls to make a layout, pinned to the types of this
  /// crate.
  #[doc(hidden)]
  #[expect(
    clippy::type_complexity,
    reason = "the derive writes this tuple of `fn` types out, with the paths it is told"
  )]
  pub const PIN: (
    fn(Layout),
    fn(Spec),
    fn(Id),
    fn(Rule),
    fn(Op),
    fn(Field),
    fn(Enum),
    fn(Variant),
    fn(Crc),
    fn(Checksum),
    fn(Varint),
  ) = (
    pin::<Layout>,
    pin::<Spec>,
    pin::<Id>,
    pin::<Rule>,
    pin::<Op>,
    pin::<Field>,
    pin::<Enum>,
    pin::<Variant>,
    pin::<Crc>,
    pin::<Checksum>,
    pin::<Varint>,
  );

  /// The types whose functions the derive calls to make aims, pinned as `Layout::PIN` pins the
  /// others.
  #[doc(hidden)]
  #[expect(
    clippy::type_complexity,
    reason = "the derive writes this tuple of `fn` types out, with the paths it is told"
  )]
  pub const PIN_AIMS: (fn(Aim), fn(Start), fn(Extent), fn(Check)) =
    (pin::<Aim>, pin::<Start>, pin::<Extent>, pin::<Check>);

  /// Ties the field of an eager aim to the `InPlace<T>` of this crate, where `T` is the field's
  /// type in the layout, as the crate docs of `puns-derive` ("The generated code") state.
  #[doc(hidden)]
  pub const fn in_place<T: ?Sized>(_: &mut *mut crate::InPlace<T>) {}

  /// Returns an uninitialized `T`, in which the derive measures the offsets of the fields.
  #[doc(hidden)]
  #[must_use]
  pub const fn uninit<T>() -> mem::MaybeUninit<T> {
    mem::MaybeUninit::uninit()
  }

  /// Returns a pointer to a `T` at the start of `memory`, whose slice tail, if any, has no element,
  /// in which `Offsets` measures the offsets of the fields. Every place of that `T` is in the
  /// allocation of `memory`, so a pointer to a field made with `&raw const`, and `byte_offset_from`
  /// between it and the result, are defined.
  ///
  /// # Panics
  ///
  /// Panics if such a `T` is larger than `N` bytes.
  ///
  /// # Safety
  ///
  /// The caller must ensure that either `T` is `Sized`, or `T` is a struct whose last field is a
  /// slice, `str`, or a struct whose last field is one of these, at any depth, and `probe` is
  /// `<[E] as Pun>::PROBE` cast to `*const T` with `as` casts only.
  #[doc(hidden)]
  #[must_use]
  pub const unsafe fn measure_base<T: ?Sized, const N: usize>(
    memory: &mem::MaybeUninit<[u8; N]>,
    probe: *const T,
  ) -> *const T {
    // SAFETY: By contract on the caller, `T` is `Sized`, or it is slice-tailed and `probe` is
    // `slice_from_raw_parts(null(), PROBE_LEN)` cast with `as` casts only, which are the
    // requirements of `verify`, and so of `head_size` and `with_empty_tail`.
    unsafe {
      assert!(ptr::head_size(probe) <= N, "the memory does not hold the struct");
      ptr::with_empty_tail(memory.as_ptr().cast(), probe)
    }
  }

  /// Returns what the experiments find of the layout of the enum `E` of the `Rust` representation
  /// (`discover`).
  ///
  /// # Panics
  ///
  /// Panics, with the reason, if the experiments find no layout of a shape that `rustc` gives, or
  /// if a sample is not its own variant.
  ///
  /// # Safety
  ///
  /// The call must be evaluated at compile time, in a `const` item or block. The experiments read
  /// bytes that may be uninitialized, and the variants of values whose tags may be invalid, which
  /// is undefined behavior at run time, and an error of const evaluation at compile time, which no
  /// documentation promises ([Errors of const
  /// evaluation](crate::reference::soundness#errors-of-const-evaluation)).
  #[doc(hidden)]
  #[must_use]
  pub const unsafe fn discover<E, const V: usize>(
    samples: &[mem::MaybeUninit<E>; V],
    fields: &[&[Field]; V],
  ) -> Desc<V> {
    // SAFETY: The call is evaluated at compile time, by contract on the caller, which is what
    // `discover` requires.
    unsafe { crate::discover::discover(samples, fields) }
  }

  /// Returns the layout of the enum `E` of the `Rust` representation, which the experiments found
  /// as `desc` from variants of the `fields`: `self` where `puns` assumes it (`assume`), and
  /// otherwise, and always with the `unstable` feature, `self` marked as one that Rust leaves to
  /// the compiler ([`Layout::unspecified`]).
  ///
  /// # Panics
  ///
  /// Panics if, without the `unstable` feature, the assumption applies and `rustc` laid the enum
  /// out otherwise.
  #[doc(hidden)]
  #[must_use]
  pub const fn assumed<E, const V: usize>(self, desc: &Desc<V>, fields: &[&[Field]; V]) -> Self {
    if !UNSTABLE && crate::assume::holds::<E, V>(desc, fields) { self } else { self.unspecified() }
  }

  /// Returns whether `puns` assumes the layout of the enum without fields `E` of the `Rust`
  /// representation, whose discriminants are `discriminants`, stored as `bits`.
  ///
  /// # Panics
  ///
  /// Panics if the assumption applies and `rustc` laid the enum out otherwise.
  #[doc(hidden)]
  #[must_use]
  pub const fn fieldless<E>(discriminants: &[i128], bits: &[u128]) -> bool {
    !UNSTABLE && crate::assume::fieldless::<E>(discriminants, bits)
  }

  /// Returns a pointer to the sample of the variant `index` in `samples`, or a null pointer if the
  /// variant has none.
  #[doc(hidden)]
  #[must_use]
  pub const fn sample_of<E, const N: usize>(samples: &Samples<E, N>, index: usize) -> *const E {
    match &samples[index] {
      Some(sample) => sample.as_ptr(),
      None => core::ptr::null(),
    }
  }

  /// Returns a copy of the sample at `sample` whose byte at `at`, if within an `E`, is `byte`.
  ///
  /// # Safety
  ///
  /// The caller must ensure that `sample` is not null, is aligned for `E`, and is valid for reads
  /// of `size_of::<E>()` bytes, which need not be initialized.
  #[doc(hidden)]
  #[must_use]
  pub const unsafe fn with_byte<E>(sample: *const E, at: usize, byte: u8) -> mem::MaybeUninit<E> {
    // SAFETY: `sample` is valid for reads of the bytes of an `E`, and aligned, by contract on the
    // caller, and so is the `MaybeUninit<E>` cast from it, which has the size and alignment of an
    // `E` [1]. A `MaybeUninit<E>` may hold any bytes, uninitialized ones included [2], so the copy
    // that `read` makes is valid. These are the requirements of `read` [3].
    //
    // [1] Per https://doc.rust-lang.org/1.99.0/core/mem/union.MaybeUninit.html#layout-1:
    //
    //     `MaybeUninit<T>` is guaranteed to have the same size, alignment, and ABI as `T`
    //
    // [2] Per https://doc.rust-lang.org/1.99.0/core/mem/union.MaybeUninit.html#validity:
    //
    //     `MaybeUninit<T>` has no validity requirements – any sequence of bytes of the
    //     appropriate length, initialized or uninitialized, are a valid representation.
    //
    // [3] Per https://doc.rust-lang.org/1.99.0/core/ptr/fn.read.html#safety:
    //
    //     - `src` must be valid for reads or `T` must be a ZST.
    //     - `src` must be properly aligned. [...]
    //     - `src` must point to a properly initialized value of type `T`.
    let mut copy = unsafe { core::ptr::read(sample.cast::<mem::MaybeUninit<E>>()) };
    if at < size_of::<E>() {
      // SAFETY: `at` is less than the size of an `E`, so `add(at)` stays within `copy`, a local of
      // the size of an `E` [1]. The byte there is valid for writes, and a `u8` is aligned at any
      // address [2].
      //
      // [1] Per https://doc.rust-lang.org/1.99.0/core/primitive.pointer.html#method.add:
      //
      //     If the computed offset is non-zero, then `self` must be derived from a pointer to
      //     some allocation, and the entire memory range between `self` and `result` (i.e.,
      //     `self.addr()..result`) must be in bounds of that allocation.
      //
      // [2] Per https://doc.rust-lang.org/1.99.0/core/ptr/fn.write.html#safety:
      //
      //     - `dst` must be valid for writes or `T` must be a ZST.
      //     - `dst` must be properly aligned.
      unsafe { copy.as_mut_ptr().cast::<u8>().add(at).write(byte) };
    }
    copy
  }

  /// Asserts that `read`, the variant of a sample of the variant `index` changed by
  /// `Layout::with_byte` past the tag that the derive read, is `index`.
  ///
  /// # Panics
  ///
  /// Panics if it is not: the tag of the enum as compiled is wider than the one the derive read.
  #[doc(hidden)]
  pub const fn same_variant(read: usize, index: usize) {
    assert!(
      read == index,
      "the tag of the enum is wider than the one of the representation that the derive read"
    );
  }

  /// Returns a `T` made from its layout alone, valid but with rules that may not hold, as a sample
  /// of a variant (`Layout::discover`).
  ///
  /// # Panics
  ///
  /// Panics if `T` has no value.
  #[doc(hidden)]
  #[must_use]
  pub const fn sample<T: crate::Pun>() -> mem::MaybeUninit<T> {
    crate::discover::sample::<T>()
  }

  /// Returns `value` as a sample, for `Layout::discover`.
  #[doc(hidden)]
  #[must_use]
  pub const fn wrap<T>(value: T) -> mem::MaybeUninit<T> {
    mem::MaybeUninit::new(value)
  }

  /// Returns whether every layout of `fields` has a value, so that a value made of these fields
  /// exists.
  #[doc(hidden)]
  #[must_use]
  pub const fn inhabited_all(fields: &[&'static Layout]) -> bool {
    let mut i = 0;
    while i < fields.len() {
      if !fields[i].is_inhabited() {
        return false;
      }
      i += 1;
    }
    true
  }

  /// Returns whether a value of the type of each layout of `fields` may exist in a source
  /// (`Layout::may_exist`), so that a value made of these fields may exist.
  #[doc(hidden)]
  #[must_use]
  pub const fn may_exist_all(fields: &[&'static Layout]) -> bool {
    let mut i = 0;
    while i < fields.len() {
      if !fields[i].may_exist() {
        return false;
      }
      i += 1;
    }
    true
  }

  /// Returns the offsets of `fields` in a `repr(C)` struct, and the size and alignment of the
  /// struct. Each field is its size and alignment, and they follow `start`, the end and the
  /// alignment of what comes before them, such as the tag of a variant.
  ///
  /// # Panics
  ///
  /// Panics if an offset or the size overflows a `usize`.
  #[doc(hidden)]
  #[must_use]
  pub const fn repr_c<const N: usize>(
    start: (usize, usize),
    fields: [(usize, usize); N],
  ) -> ([usize; N], (usize, usize)) {
    let (mut offsets, (mut end, mut align), mut i) = ([0; N], start, 0);
    while i < N {
      offsets[i] = tail_offset(end, fields[i].1);
      end = offsets[i] + fields[i].0;
      if fields[i].1 > align {
        align = fields[i].1;
      }
      i += 1;
    }
    (offsets, (tail_offset(end, align), align))
  }

  /// Returns the size and the alignment of `T`.
  #[doc(hidden)]
  #[must_use]
  pub const fn size_align<T>() -> (usize, usize) {
    (size_of::<T>(), align_of::<T>())
  }

  /// Returns the layout of the scalar type `T`, whose values `spec` describes.
  ///
  /// # Panics
  ///
  /// Panics if `spec` does not have the size of `T`.
  #[must_use]
  pub const fn scalar<T>(spec: Spec) -> Self {
    assert!(spec.size == size_of::<T>(), "`Spec` size mismatch");
    Self::of_scalar(spec, align_of::<T>())
  }

  pub(crate) const fn tag(spec: Spec) -> Self {
    Self::of_scalar(spec, 1)
  }

  const fn of_scalar(spec: Spec, align: usize) -> Self {
    Self {
      kind: Kind::Scalar(spec),
      size: spec.size,
      align,
      tail: 0,
      unsized_: false,
      leaves: spec.is_constrained() as usize,
      uniform: match spec.valid {
        Valid::Uninit => Uniform::Pad,
        Valid::Any => Uniform::Any,
        Valid::In(_) => Uniform::No,
      },
      has_rules: false,
      stable: Stable::FIXED,
      id: Id::NONE,
    }
  }

  /// Returns the same scalar, which requires its value to be in one of `ranges`, as a field with
  /// `#[pun(valid(..))]` does. It guarantees the same values as `self`, and accepts fewer.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a scalar of 1 to 16 bytes or a struct that
  /// [`valid`](macro@crate::Pun#valid) restricts as one, if it accepts uninitialized bytes
  /// ([`Spec::uninit`]), or if `ranges` are not as [`Spec::with_ranges`] requires or hold a value
  /// that the scalar does not accept.
  #[must_use]
  pub const fn restricted(&self, ranges: &'static [(u128, u128)]) -> Self {
    if let Kind::Struct(..) = self.kind {
      let Some(number) = self.number_field() else {
        panic!(
          "only scalars, and structs that Rust lays out as one integer and require nothing, can be \
           restricted"
        )
      };
      let Self { align, id, stable, .. } = *self;
      return Self { align, stable, id, ..number.restricted(ranges) };
    }
    let Kind::Scalar(spec) = self.kind else { panic!("only scalars can be restricted") };
    assert!(!matches!(spec.valid, Valid::Uninit), "only initialized scalars can be restricted");
    // The restriction is not something that the type of the field enforces.
    let new = Spec { known: spec.known, ..spec.with_ranges(ranges) };
    let mut i = 0;
    while i < ranges.len() {
      assert!(
        spec.contains(ranges[i].0) && spec.contains(ranges[i].1),
        "restricted to values that are not valid for the type"
      );
      if let Valid::In(old) = spec.valid {
        assert!(
          matches!(crate::analysis::relate_ranges(ranges, old), crate::analysis::Rel::Subset),
          "restricted to values that are not valid for the type"
        );
      }
      i += 1;
    }
    Self {
      kind: Kind::Scalar(new),
      leaves: new.is_constrained() as usize,
      uniform: if new.is_constrained() { Uniform::No } else { self.uniform },
      ..*self
    }
  }

  /// Returns the layout of the unsized type `T`, whose values are the bytes that `dfa` accepts, as
  /// `str` is. The layout has size 0 and alignment 1: its bytes start at offset 0.
  ///
  /// # Panics
  ///
  /// Panics if pointers to `T` are not represented as pointers to slices, or if a value of `T` is
  /// not its bytes alone. Also panics if `dfa` has no state or more than 64, or if an edge of a
  /// state is empty, leads to no state, or does not follow the edge before it.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `T` is a slice, `str`, or a struct whose last field is one of these, at any depth.
  /// - `probe` is `<[u8] as Pun>::PROBE`, a null `*const [u8]` whose length is 3, cast to
  ///   `*const T` with `as` casts only.
  /// - The size of a value of `T` whose tail has the length of the tail of `probe` is at most
  ///   `isize::MAX`.
  pub const unsafe fn pattern<T: ?Sized>(probe: *const T, dfa: &'static Dfa) -> Self {
    // SAFETY: By contract on the caller, `T` is a slice, `str`, or a struct whose last field is
    // one of these, and `probe` is `<[u8] as Pun>::PROBE` cast to `*const T` with `as` casts
    // only. `<[u8] as Pun>::PROBE` is `slice_from_raw_parts(null(), PROBE_LEN)`. These are the
    // requirements of `verify`.
    unsafe { ptr::verify::<T>(probe) };
    // SAFETY: This satisfies the safety contract of `size_of_val_raw` [1]. The unsized tail of `T`
    // is a slice or a `str`, by contract on the caller. The size of the value that `probe` points
    // to fits in an `isize`, by contract on the caller.
    //
    // [1] Per https://doc.rust-lang.org/1.99.0/core/mem/fn.size_of_val_raw.html:
    //
    //     If the unsized tail of `T` is: a slice `[U]`, `str`, or a trait object `dyn Trait`, then
    //     the size of the entire value (dynamic tail length + statically sized prefix) must fit in
    //     `isize`.
    assert!(unsafe { mem::size_of_val_raw(probe) } == ptr::PROBE_LEN, "not a byte string");
    dfa.check();
    Self {
      kind: Kind::Pattern(dfa),
      size: 0,
      align: 1,
      tail: 1,
      unsized_: true,
      leaves: 1,
      uniform: Uniform::No,
      has_rules: false,
      stable: Stable::FIXED,
      id: Id::NONE,
    }
  }

  /// Returns the layout of a type with the size and alignment of `T`, whose bytes are all padding,
  /// as those of `MaybeUninit<T>` are.
  #[must_use]
  pub const fn padding<T>() -> Self {
    Self {
      kind: Kind::Struct(&[], &[]),
      size: size_of::<T>(),
      align: align_of::<T>(),
      tail: 0,
      unsized_: false,
      leaves: 0,
      uniform: Uniform::Pad,
      has_rules: false,
      stable: Stable::FIXED,
      id: Id::NONE,
    }
  }

  /// Returns whether a check of a value of the layout has nothing to read.
  #[must_use]
  pub const fn is_free(&self) -> bool {
    self.leaves == 0
  }

  /// Returns whether the layout shows that every value is initialized bytes of a fixed size, so
  /// that a value can be read as bytes.
  #[must_use]
  pub const fn is_plain(&self) -> bool {
    match self.kind {
      Kind::Scalar(spec) => !spec.may_be_uninit(),
      Kind::Array(elem, _) => elem.is_plain(),
      Kind::Struct(fields, _) => {
        let (mut i, mut covered) = (0, 0);
        while i < fields.len() {
          // The fields are sorted by offset, so a field that does not start where the bytes covered
          // so far end leaves a hole.
          if fields[i].offset != covered || !fields[i].layout.is_plain() {
            return false;
          }
          covered += fields[i].layout.size;
          i += 1;
        }
        !self.unsized_ && covered == self.size
      }
      Kind::Slice(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
    }
  }

  /// Returns the layout of an array of `len` elements of the layout `elem`, one after another, the
  /// size of `elem` apart, with the alignment of `elem`.
  ///
  /// # Panics
  ///
  /// Panics if `elem` is unsized, or if the size of the array overflows a `usize`.
  #[must_use]
  pub const fn array(elem: &'static Layout, len: usize) -> Self {
    assert!(!elem.unsized_);
    Self {
      kind: Kind::Array(elem, len),
      size: match elem.size.checked_mul(len) {
        Some(size) => size,
        None => panic!("array is too large"),
      },
      align: elem.align,
      tail: 0,
      unsized_: false,
      leaves: elem.leaves,
      uniform: elem.uniform,
      has_rules: elem.has_rules,
      // Its elements are at multiples of their size.
      stable: Stable::of_part(elem),
      id: Id::NONE,
    }
  }

  /// Returns the layout of the slice `[T]`, whose elements have the layout `elem`.
  ///
  /// # Panics
  ///
  /// Panics if `elem` is unsized or does not have the size of `T`, or if pointers to `[T]` are not
  /// represented as `probe` says.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `probe` is `<[T] as Pun>::PROBE`, a null `*const [T]` whose length is 3.
  pub const unsafe fn slice<T>(probe: *const [T], elem: &'static Layout) -> Self {
    assert!(!elem.unsized_ && elem.size == size_of::<T>());
    // SAFETY: `[T]` is a slice, and `probe` is `<[T] as Pun>::PROBE` by contract on the caller,
    // which is `slice_from_raw_parts(null(), PROBE_LEN)`. These are the requirements of `verify`.
    unsafe { ptr::verify::<[T]>(probe) };
    Self {
      kind: Kind::Slice(elem),
      size: 0,
      align: elem.align,
      tail: elem.size,
      unsized_: true,
      leaves: elem.leaves,
      uniform: elem.uniform,
      has_rules: elem.has_rules,
      stable: Stable::of_part(elem),
      id: Id::NONE,
    }
  }

  /// Returns the layout of the struct `T`, of the fields `fields` and the rules `rules`.
  ///
  /// The size and alignment of `T` come from the compiler, and the bytes that `fields` do not cover
  /// are padding.
  ///
  /// # Panics
  ///
  /// Panics in any of the following cases.
  ///
  /// - A field other than the last is unsized, two fields overlap or are not sorted by offset, a
  ///   field ends past the size of `T`, or a field of size 0 is past the start of an unsized one.
  /// - A rule is not well formed, as `#[derive(Pun)]` writes it: it reads a field past the sized
  ///   fields, goes past a [limit of the evaluator], or is a `size` or `len` rule that reads the
  ///   size of the value.
  /// - `T` is sized, has a `len` rule, and its last field is neither an array nor a struct that
  ///   ends with one, at any depth.
  /// - The size of `T` is not the one that the layout computes, as for a `packed` struct that ends
  ///   with an aligned unsized field.
  /// - `T` is unsized, and pointers to `T` are not represented as `probe` says.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - If `T` is unsized, it is a struct whose last field is a slice, `str`, or a struct whose last
  ///   field is one of these, at any depth.
  /// - If `T` is unsized, `probe` is `<[E] as Pun>::PROBE`, a null `*const [E]` whose length is 3,
  ///   for the element type `E` of its tail (`u8` for `str`), cast to `*const T` with `as` casts
  ///   only. Otherwise `probe` may be any pointer, which is not read.
  /// - If `T` is unsized, the size of a value of `T` whose tail has 8 elements is at most
  ///   `isize::MAX`.
  ///
  /// [limit of the evaluator]: crate::reference::rules#limits-of-the-evaluator
  pub const unsafe fn structure<T: ?Sized>(
    probe: *const T,
    fields: &'static [Field],
    rules: &'static [Rule],
  ) -> Self {
    let (mut i, mut end, mut leaves) = (0, 0, rules.len());
    // The greatest offset of a field of size 0, which `end` does not count.
    let mut reach = 0;
    let mut has_rules = !rules.is_empty();
    let (mut all_any, mut all_pad) = (true, true);
    let mut tail: Option<&Field> = None;
    while i < fields.len() {
      let field = &fields[i];
      assert!(tail.is_none(), "only the last field of a struct can be unsized");
      leaves += field.layout.leaves;
      has_rules |= field.layout.has_rules;
      if field.layout.unsized_ {
        assert!(field.offset >= end, "fields must not overlap");
        tail = Some(field);
      } else if field.layout.size > 0 {
        assert!(field.offset >= end, "fields must be sorted and must not overlap");
        all_any &= field.offset == end && matches!(field.layout.uniform, Uniform::Any);
        all_pad &= matches!(field.layout.uniform, Uniform::Pad);
        end = field.offset + field.layout.size;
      } else if field.offset > reach {
        reach = field.offset;
      }
      i += 1;
    }
    match tail {
      None => {
        // SAFETY: This satisfies the safety contracts of `size_of_val_raw` and `align_of_val_raw`
        // [1], which are the same. If `T` is `Sized`, both are always safe to call. Otherwise, by
        // contract on the caller, the tail of `T` is a slice or a `str`, and `probe` is a null
        // pointer to a `T` whose tail has `PROBE_LEN` (3) elements. A value of `T` whose tail has 8
        // elements fits in an `isize`, by contract on the caller, and so does one of 3 elements.
        //
        // [1] Per https://doc.rust-lang.org/1.99.0/core/mem/fn.size_of_val_raw.html:
        //
        //     If `T` is `Sized`, this function is always safe to call.
        //
        //     If the unsized tail of `T` is: a slice `[U]`, `str`, or a trait object
        //     `dyn Trait`, then the size of the entire value (dynamic tail length + statically
        //     sized prefix) must fit in `isize`.
        let (size, align) = unsafe { (mem::size_of_val_raw(probe), mem::align_of_val_raw(probe)) };
        assert!(end <= size && reach <= size, "field out of bounds");
        let uniform = match (all_any && end == size, all_pad) {
          _ if size == 0 => Uniform::Any,
          (true, _) => Uniform::Any,
          (_, true) => Uniform::Pad,
          _ => Uniform::No,
        };
        check_rules(rules, end);
        let this = Self {
          kind: Kind::Struct(fields, rules),
          size,
          align,
          tail: 0,
          unsized_: false,
          leaves,
          uniform,
          has_rules,
          stable: Stable::FIXED,
          id: Id::NONE,
        };
        let this = Self { stable: this.specified_stable(), ..this };
        let mut i = 0;
        while i < rules.len() {
          assert!(
            !matches!(rules[i], Rule::Len(_)) || this.tail_shape().array,
            "`len` is about a last field that is or ends with an array, a slice or a `str`"
          );
          i += 1;
        }
        this
      }
      Some(field) => {
        // SAFETY: `T` has an unsized field, so it is unsized. By contract on the caller, it is a
        // struct whose last field is a slice, `str`, or a struct whose last field is one of these,
        // and `probe` is `<[E] as Pun>::PROBE` cast to `*const T` with `as` casts only.
        // `<[E] as Pun>::PROBE` is `slice_from_raw_parts(null(), PROBE_LEN)`. These are the
        // requirements of `verify`.
        unsafe { ptr::verify::<T>(probe) };
        assert!(reach <= field.offset, "field out of bounds");
        // SAFETY: This satisfies the safety contract of `align_of_val_raw`, which is that of
        // `size_of_val_raw` quoted above. The tail of `T` is a slice or a `str`. The tail of
        // `probe` has `PROBE_LEN` (3) elements, and a value of `T` whose tail has 8 elements fits
        // in an `isize`, by contract on the caller.
        let align = unsafe { mem::align_of_val_raw(probe) };
        check_rules(rules, end);
        let this = Self {
          kind: Kind::Struct(fields, rules),
          size: field.offset + field.layout.size,
          align,
          tail: field.layout.tail,
          unsized_: true,
          leaves,
          uniform: Uniform::No,
          has_rules,
          stable: Stable::FIXED,
          id: Id::NONE,
        };
        let this = Self { stable: this.specified_stable(), ..this };
        // Check the size model against the compiler.
        let mut len = 0;
        while len <= 8 {
          // SAFETY: `T` is a struct whose last field is a slice, `str`, or a struct whose last
          // field is one of these, and `verify` accepted `probe` above, so a `*const T` is
          // represented as a `*const [u8]`. These are the requirements of `raw_with_len`. The
          // pointer it returns has a tail of `len` elements, at most 8. A value of `T` whose tail
          // has 8 elements fits in an `isize`, by contract on the caller, and so does one with
          // fewer. This is the safety contract of `size_of_val_raw`, quoted above.
          let size = unsafe { mem::size_of_val_raw(ptr::raw_with_len(probe, len)) };
          assert!(
            matches!(this.size_of_val(len), Some(s) if s == size),
            "unsupported layout: the trailing padding of this unsized struct is not the one of \
             its unsized field (packed struct with an aligned unsized field?)",
          );
          len += 1;
        }
        this
      }
    }
  }

  /// Returns the layout of a variant of the enum `T`, of the fields `fields`.
  #[must_use]
  pub const fn variant<T>(fields: &'static [Field]) -> Self {
    let (mut i, mut leaves, mut has_rules) = (0, 0, false);
    while i < fields.len() {
      leaves += fields[i].layout.leaves;
      has_rules |= fields[i].layout.has_rules;
      i += 1;
    }
    Self {
      kind: Kind::Struct(fields, &[]),
      size: size_of::<T>(),
      align: align_of::<T>(),
      tail: 0,
      unsized_: false,
      leaves,
      uniform: Uniform::No,
      has_rules,
      stable: Stable::of_parts(fields),
      id: Id::NONE,
    }
  }

  /// Returns the layout of a variant of the enum `T` of the `Rust` representation, of the `fields`,
  /// sorted by offset.
  #[doc(hidden)]
  #[must_use]
  pub const fn rust_variant<T>(fields: &'static [Field]) -> Self {
    let layout = Self::variant::<T>(fields);
    let (mut sized, mut i) = (0, 0);
    while i < fields.len() {
      sized += (fields[i].layout.size > 0) as usize;
      i += 1;
    }
    Self {
      stable: Stable { ordered: layout.stable.ordered && sized <= 1, ..layout.stable },
      ..layout
    }
  }

  /// Returns the layout of the enum with fields `T`, whose tag and variants `layout` describes.
  ///
  /// # Panics
  ///
  /// Panics in any of the following cases.
  ///
  /// - The tag is not a scalar of at most 16 bytes that is always initialized, within the enum.
  /// - `T` is not laid out as `layout` says: the size of `T` is not the one that `layout`
  ///   specifies, rounded up to the alignment of `T`, or `T` is less aligned than `layout`
  ///   specifies.
  /// - A tag of a variant is not a valid value of the tag, the tags of a variant are not sorted, or
  ///   two variants share a tag.
  /// - A variant does not have the size of `T`, one of its fields is unsized, overlaps the one
  ///   before it, or ends past the size of `T`, or a field overlaps the tag in a variant that does
  ///   not hold it.
  /// - More than one variant holds the tag.
  #[must_use]
  pub const fn enumeration<T>(layout: &'static Enum) -> Self {
    let (size, tag) = (size_of::<T>(), &layout.tag);
    let Kind::Scalar(spec) = tag.layout.kind else { panic!("the tag of an enum is a scalar") };
    // An `align(N)` on the enum is the only thing that the shadows do not tell.
    assert!(
      align_of::<T>() >= layout.specified.1
        && size == tail_offset(layout.specified.0, align_of::<T>()),
      "the enum is not laid out as its representation specifies"
    );
    assert!(spec.is_integer() && tag.offset + spec.size <= size, "tag out of bounds");
    let (mut i, mut holders) = (0, 0);
    while i < layout.variants.len() {
      let variant = &layout.variants[i];
      let tags = variant.tags();
      let mut j = 0;
      while j < tags.len() {
        let (lo, hi) = tags.get(j);
        assert!(lo <= hi && spec.contains(lo) && spec.contains(hi), "not a value of the tag");
        assert!(j == 0 || tags.get(j - 1).1 < lo, "the tags of a variant are not sorted");
        j += 1;
      }
      holders += variant.holds_tag as usize;
      let (fields, mut j, mut end) = (variant.fields(), 0, 0);
      assert!(variant.layout.size == size, "not a variant of this enum");
      while j < fields.len() {
        let field = &fields[j];
        assert!(!field.layout.unsized_, "the fields of an enum are sized");
        if field.layout.size > 0 {
          let field_end = field.offset + field.layout.size;
          assert!(field.offset >= end && field_end <= size, "fields overlap or are out of bounds");
          // Only the variant of a niche holds the tag.
          assert!(
            variant.holds_tag || field_end <= tag.offset || field.offset >= tag.offset + spec.size,
            "a field overlaps the tag"
          );
          end = field_end;
        } else {
          assert!(field.offset <= size, "fields overlap or are out of bounds");
        }
        j += 1;
      }
      let mut j = 0;
      while j < i {
        assert!(!layout.variants[j].tags().meets(&tags), "two variants have the same tag");
        j += 1;
      }
      i += 1;
    }
    assert!(holders <= 1, "the tag is in the fields of two variants");
    Self {
      kind: Kind::Enum(layout),
      size,
      align: align_of::<T>(),
      tail: 0,
      unsized_: false,
      leaves: 1,
      uniform: Uniform::No,
      // What the fields of the variants require is a matter of the enum as a whole.
      has_rules: false,
      stable: Stable::of_variants(layout.variants),
      id: Id::NONE,
    }
  }

  // -----------------------------------------------------------------------------------------------
  // What every layout that Rust allows has (`docs/layouts.md`, "Layout independence")

  /// Returns the same layout, the layout of `T`, after asserting that the metadata of a pointer to
  /// `T` (`Pun::Metadata`) is `()` exactly when the layout is sized, as the derive declares it.
  ///
  /// # Panics
  ///
  /// Panics if the metadata of `T` says otherwise.
  #[doc(hidden)]
  #[must_use]
  pub const fn measured<T: ?Sized + crate::Pun>(self) -> Self {
    assert!(
      self.unsized_ == (size_of::<T::Metadata>() != 0),
      "the metadata of a type is `()` exactly when the type is sized"
    );
    self
  }

  /// Returns the same layout, of the type whose identity is `id`.
  #[doc(hidden)]
  #[must_use]
  pub const fn identified(self, id: Id) -> Self {
    Self { id, ..self }
  }

  /// Returns whether a part of the layout that only the same type proves, at any depth, has no
  /// identity, so that nothing proves it, not even the same type.
  pub(crate) const fn unidentified(&self) -> bool {
    if !self.stable.fixed {
      return !self.id.known();
    }
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) => false,
      Kind::Array(part, _) | Kind::Slice(part) => part.unidentified(),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          if fields[i].layout.unidentified() {
            return true;
          }
          i += 1;
        }
        false
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].layout.unidentified() {
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns the same layout, marked as one that Rust leaves to the compiler, except for a size of
  /// 0.
  #[doc(hidden)]
  #[must_use]
  pub const fn unspecified(self) -> Self {
    // An enum without variants, or of one variant whose fields have a size of 0, has none.
    Self { stable: Stable::opaque(self.size == 0, true), ..self }
  }

  /// Returns the same layout, marked as the same in every layout that Rust allows wherever the size
  /// of `like` is.
  #[doc(hidden)]
  #[must_use]
  pub const fn sized_like(self, like: &Layout) -> Self {
    Self { stable: Stable::computed(like.stable.size, true), ..self }
  }

  /// Returns the facts of a struct whose representation specifies its offsets, as `repr(C)` and
  /// `repr(transparent)` do.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a struct.
  const fn specified_stable(&self) -> Stable {
    let Kind::Struct(fields, _) = self.kind else { panic!("not a struct") };
    let stable = Stable::of_parts(fields);
    if self.rules_read_bytes() && !stable.deep {
      // Rust still specifies where the fields are.
      return Stable { specified: true, ..Stable::opaque(stable.size, false) };
    }
    stable
  }

  /// Returns whether every field's size is a multiple of the greatest field alignment, as lowered
  /// by `packed(N)`.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a struct.
  pub(crate) const fn tiled(&self) -> bool {
    let Kind::Struct(fields, _) = self.kind else { panic!("not a struct") };
    let (mut align, mut i) = (1, 0);
    while i < fields.len() {
      // A field counts with at most the alignment of the struct, which `packed(N)` lowers to `N`.
      let field = fields[i].layout.align;
      let field = if field < self.align { field } else { self.align };
      if field > align {
        align = field;
      }
      i += 1;
    }
    let mut i = 0;
    while i < fields.len() {
      if !fields[i].layout.size.is_multiple_of(align) {
        return false;
      }
      i += 1;
    }
    true
  }

  /// Returns the same layout, as that of a struct or tuple of the `Rust` representation packed to
  /// `pack`, or `usize::MAX` if it is not packed.
  ///
  /// The layout is kept whole if every order of the fields makes the same bytes: no rule reads the
  /// bytes by offset, no field of size 0 beside one with a size has a rule, which is checked where
  /// the field is, the size is the sum of the fields' sizes rounded up to the alignment, and either
  /// one field has a size, or the struct has no rule, is [`Layout::tiled`], and its fields with a
  /// size are all of any value without rules, as in `(u8, [u8; 3])`, or all the same layout fixed
  /// at any depth, without an eager aim, as in `(bool, bool)`. A rule names fields, and `a < b`
  /// holds for other bytes in another order. Otherwise, it keeps the size if every order gives the
  /// one that `rustc` chose, and whether every order initializes every byte, within [Bounds of the
  /// analysis](crate::reference::how_puns_decides#bounds-of-the-analysis).
  ///
  /// # Panics
  ///
  /// Panics if `self` is not the layout of a struct, if the struct is unsized, or if the sum of the
  /// sizes of the fields overflows a `usize`.
  #[doc(hidden)]
  #[must_use]
  pub const fn rust(self, pack: usize) -> Self {
    let Kind::Struct(fields, rules) = self.kind else { panic!("not a struct") };
    assert!(!self.unsized_, "a struct of the `Rust` representation is sized");
    let parts = Stable::of_parts(fields);
    if !parts.size {
      // If the size of a field is not the same in every layout, neither is the size of the struct.
      return Self { stable: Stable::opaque(false, false), ..self };
    }
    // The fields that matter to the order are those with a size, or with an alignment greater than
    // 1.
    let (mut sized, mut sum, mut init, mut i) = (0, 0, true, 0);
    let (mut all_any, mut all_same, mut empty_rules) = (true, true, false);
    let mut first: Option<&Layout> = None;
    while i < fields.len() {
      let field = fields[i].layout;
      if field.size > 0 {
        sized += 1;
        sum += field.size;
        init &= field.always_init();
        // A field with rules does not count either, because its rules are checked where the field
        // is, and that depends on the order.
        all_any &= matches!(field.uniform, Uniform::Any) && !field.has_rules;
        match first {
          None => {
            // A check claims the pointees of the fields in the order of their declaration.
            all_same &= field.stable.deep && !field.holds_eager_aims();
            first = Some(field);
          }
          // Every field has the same layout, fixed at any depth, so no other build can arrange it
          // otherwise.
          Some(first) => all_same &= first.stable.deep && field.stable.deep && first.equals(field),
        }
      } else {
        empty_rules |= field.has_rules;
      }
      i += 1;
    }
    let tiled = self.tiled();
    let Some(tiled_size) = round_up(sum, self.align) else { panic!("struct is too large") };
    let same_bytes = !self.rules_read_bytes()
      && match sized {
        0 => true,
        _ if empty_rules => false,
        // The one field with a size is at 0 in every layout, since nothing with a size can come
        // before it.
        1 => {
          let mut i = 0;
          while fields[i].layout.size == 0 {
            i += 1;
          }
          fields[i].offset == 0 && tiled_size == self.size
        }
        // A rule names fields, and which bytes a field holds depends on the order.
        _ => rules.is_empty() && tiled && (all_any || all_same) && tiled_size == self.size,
      };
    if same_bytes {
      return Self {
        // One field with a size is at 0 in every layout. More are in an order that the compiler
        // chooses.
        stable: Stable {
          fixed: true,
          ordered: sized <= 1,
          size: true,
          deep: parts.deep,
          init: false,
          specified: false,
        },
        ..self
      };
    }
    let (size, padded) =
      if tiled { (tiled_size == self.size, tiled_size != sum) } else { self.orders(fields, pack) };
    Self { stable: Stable::opaque(size, init && !padded), ..self }
  }

  /// Returns whether every order of `fields`, packed to `pack`, gives the struct its size, and
  /// whether one of these orders leaves padding.
  const fn orders(&self, fields: &[Field], pack: usize) -> (bool, bool) {
    // (size, alignment) of the fields that matter, at most 6.
    let mut items = [(0usize, 1usize); 6];
    let (mut n, mut i) = (0, 0);
    while i < fields.len() {
      let field = fields[i].layout;
      let field_align = if field.align < pack { field.align } else { pack };
      if field.size > 0 || field_align > 1 {
        if n == items.len() {
          return (false, true);
        }
        items[n] = (field.size, field_align);
        n += 1;
      }
      i += 1;
    }
    // Every order, by Heap's algorithm.
    let mut order = [0, 1, 2, 3, 4, 5];
    let mut counters = [0usize; 6];
    let (mut same, mut padded) = self.place(&items, &order, n);
    let mut i = 1;
    while i < n {
      if counters[i] < i {
        let j = if i % 2 == 0 { 0 } else { counters[i] };
        (order[j], order[i]) = (order[i], order[j]);
        let (size, pad) = self.place(&items, &order, n);
        same &= size;
        padded |= pad;
        counters[i] += 1;
        i = 1;
      } else {
        counters[i] = 0;
        i += 1;
      }
    }
    (same, padded)
  }

  const fn place(&self, items: &[(usize, usize); 6], order: &[usize; 6], n: usize) -> (bool, bool) {
    let (mut end, mut padded, mut i) = (0usize, false, 0);
    while i < n {
      let (size, align) = items[order[i]];
      let Some(offset) = round_up(end, align) else { return (false, true) };
      padded |= offset != end;
      end = offset + size;
      i += 1;
    }
    match round_up(end, self.align) {
      Some(size) => (size == self.size, padded || size != end),
      None => (false, true),
    }
  }

  pub(crate) const fn is_opaque(&self) -> bool {
    let same_bytes =
      self.stable.size && !self.has_rules && matches!(self.uniform, Uniform::Any | Uniform::Pad);
    !UNSTABLE && !self.stable.fixed && !same_bytes
  }

  pub(crate) const fn always_init(&self) -> bool {
    if !self.stable.fixed {
      return self.stable.init;
    }
    match self.kind {
      Kind::Scalar(spec) => !spec.may_be_uninit(),
      Kind::Array(elem, _) => elem.always_init(),
      Kind::Struct(fields, _) => {
        let (mut i, mut covered) = (0, 0);
        while i < fields.len() {
          if fields[i].layout.size > 0 {
            if fields[i].offset != covered || !fields[i].layout.always_init() {
              return false;
            }
            covered += fields[i].layout.size;
          }
          i += 1;
        }
        !self.unsized_ && covered == self.size
      }
      Kind::Slice(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
    }
  }

  /// Returns whether no part of the layout, at any depth, has an unspecified layout that `puns`
  /// does not assume.
  ///
  /// A struct whose field orders all make the same bytes, such as `(u8, u8)`, is specified. So is
  /// an enum whose layout `puns` assumes, only without the `unstable` feature.
  #[must_use]
  pub const fn is_specified(&self) -> bool {
    self.stable.deep
  }

  /// Returns whether a part, at any depth, requires what a value of its type may not hold: a rule,
  /// or a scalar that accepts fewer values than it is known to hold. Safe code may break it.
  pub(crate) const fn holds_requirement(&self) -> bool {
    // Every requirement is a leaf.
    if self.leaves == 0 {
      return false;
    }
    match self.kind {
      Kind::Scalar(spec) => !same_valid(spec.valid, spec.known, spec.endian, spec.endian),
      Kind::Pattern(_) => false,
      Kind::Array(elem, _) | Kind::Slice(elem) => elem.holds_requirement(),
      Kind::Struct(fields, rules) => {
        let mut i = 0;
        while i < fields.len() {
          if fields[i].layout.holds_requirement() {
            return true;
          }
          i += 1;
        }
        !rules.is_empty()
      }
      Kind::Enum(layout) => {
        if !layout.union && layout.tag.layout.holds_requirement() {
          return true;
        }
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].layout.holds_requirement() {
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns whether the `unstable` feature is enabled, or no part that is not `fixed` has
  /// something to check, so that a check of every part does the same in every layout.
  pub(crate) const fn checks_kept(&self) -> bool {
    if UNSTABLE {
      return true;
    }
    if self.stable.deep {
      return true;
    }
    if !self.stable.fixed {
      return self.leaves == 0;
    }
    match self.kind {
      Kind::Array(elem, _) | Kind::Slice(elem) => elem.checks_kept(),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          if !fields[i].layout.checks_kept() {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if !layout.variants[i].layout.checks_kept() {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Scalar(_) | Kind::Pattern(_) => true,
    }
  }

  pub(crate) const fn rule_ops(&self, rule: usize, which: usize) -> &'static [Op] {
    let rules = self.rules();
    if rule >= rules.len() {
      return &[];
    }
    match rules[rule].expression(which) {
      Some(ops) => ops,
      None => &[],
    }
  }

  pub(crate) const fn rule(&self, index: usize) -> Option<Rule> {
    let rules = self.rules();
    if index < rules.len() { Some(rules[index]) } else { None }
  }

  /// Returns the tag of the `variant`th variant of an enum, or its index if the enum is of the
  /// `Rust` representation (`Variant::discovered`).
  ///
  /// # Panics
  ///
  /// Panics if `self` is not an enum, or has no `variant`th variant.
  #[doc(hidden)]
  #[must_use]
  pub const fn variant_tag(&self, variant: usize) -> u128 {
    let Kind::Enum(layout) = self.kind else { panic!("not an enum") };
    layout.variants[variant].tag
  }

  /// Returns the values of the tag for the `variant`th variant of an enum, if they are not
  /// `Layout::variant_tag` alone.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not an enum, or has no `variant`th variant.
  #[doc(hidden)]
  #[must_use]
  pub const fn variant_ranges(&self, variant: usize) -> Option<&'static [(u128, u128)]> {
    let Kind::Enum(layout) = self.kind else { panic!("not an enum") };
    layout.variants[variant].ranges
  }

  /// Returns the layout of `T`, an enum without variants such as `Infallible`: uninhabited, of size
  /// 0, with a tag of size 0.
  ///
  /// # Panics
  ///
  /// Panics if `T` does not have size 0, which Rust guarantees of an enum without variants only
  /// from Rust 1.100 ([The size of an enum without
  /// variants](crate::reference::soundness#the-size-of-an-enum-without-variants)).
  #[must_use]
  pub const fn uninhabited<T>() -> Self {
    assert!(size_of::<T>() == 0, "an enum without variants must have size 0");
    Self {
      kind: Kind::Enum(&Enum::NEVER),
      size: size_of::<T>(),
      align: align_of::<T>(),
      tail: 0,
      unsized_: false,
      leaves: 1,
      uniform: Uniform::No,
      has_rules: false,
      stable: Stable::FIXED,
      id: Id::NONE,
    }
  }

  /// Returns whether a value of the layout can be made, valid under every proposal for the validity
  /// of unions.
  #[must_use]
  pub const fn is_inhabited(&self) -> bool {
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) | Kind::Slice(_) => true,
      Kind::Array(elem, len) => len == 0 || elem.is_inhabited(),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          if !fields[i].layout.is_inhabited() {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].is_present() {
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns whether a value of the layout may exist, under some proposal for the validity of
  /// unions that the language may adopt.
  #[must_use]
  pub(crate) const fn may_exist(&self) -> bool {
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) | Kind::Slice(_) => true,
      Kind::Array(elem, len) => len == 0 || elem.may_exist(),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          if !fields[i].layout.may_exist() {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Enum(layout) if layout.union => true,
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].may_exist() {
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns the layout of the `repr(C)` union `T`, whose fields are the variants of `layout`.
  ///
  /// # Panics
  ///
  /// Panics if `layout` is not the layout of a union as `#[derive(Pun)]` makes it, if the layout of
  /// a variant does not have the size of `T` or has more than one field, or if a field is not at
  /// offset 0, is larger than `T`, is unsized, or holds an eager aim.
  ///
  /// # Examples
  ///
  /// As a source, nothing is known of a union, not even that its byte is initialized:
  ///
  /// ```compile_fail,E0080
  /// # use puns::{Pun, num::u8in};
  /// # #[derive(Pun, Clone, Copy)]
  /// # #[repr(C)]
  /// # union Choice { flag: bool, small: u8in<0, 3> }
  /// let _: u8 = puns::pun(Choice { flag: true });
  /// ```
  #[doc(hidden)]
  #[must_use]
  pub const fn union<T>(layout: &'static Enum) -> Self {
    assert!(layout.union, "not a union");
    let (size, mut i) = (size_of::<T>(), 0);
    while i < layout.variants.len() {
      let variant = &layout.variants[i];
      let fields = variant.fields();
      assert!(variant.layout.size == size, "not a field of this union");
      assert!(fields.len() <= 1, "a field of a union is one field");
      if fields.len() == 1 {
        let field = &fields[0];
        assert!(field.offset == 0 && field.layout.size <= size, "the fields of a union are at 0");
        assert!(!field.layout.unsized_, "the fields of a union are sized");
        // A check of a union checks its fields until one is valid, and would have to check the
        // pointees of a field to tell, where a pointee that waits for a loop is checked later.
        assert!(
          !field.layout.holds_eager(false),
          "a field of a union holds an eager aim, whose pointee is checked after the value that \
           holds it, too late to choose the field"
        );
      }
      i += 1;
    }
    Self {
      kind: Kind::Enum(layout),
      size,
      align: align_of::<T>(),
      tail: 0,
      unsized_: false,
      leaves: 1,
      uniform: Uniform::No,
      has_rules: false,
      stable: Stable::of_variants(layout.variants),
      id: Id::NONE,
    }
  }

  /// Returns the `index`th declared field of the `variant`th variant of an enum.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not an enum, has no `variant`th variant, or if that variant has no
  /// `index`th declared field. A field of a variant without values of an enum of the `Rust`
  /// representation is not in the layout.
  #[doc(hidden)]
  #[must_use]
  pub const fn variant_field(&self, variant: usize, index: usize) -> &Field {
    let Kind::Enum(layout) = self.kind else { panic!("not an enum") };
    let (fields, mut i) = (layout.variants[variant].fields(), 0);
    while i < fields.len() {
      if fields[i].index == index {
        return &fields[i];
      }
      i += 1;
    }
    panic!("no such field")
  }

  /// Returns whether the bytes from `offset` are initialized, and the offset where this may stop
  /// being so. With `always`, they are initialized in every value, as a source guarantees, and
  /// without it in some value, as a target may require. An array whose bytes are mixed is not
  /// looked into: with `always`, its bytes are not known to be initialized, and without it, all are
  /// required. With `checked` and without `always`, the padding of a struct whose rules read its
  /// bytes counts as required.
  ///
  /// # Panics
  ///
  /// Panics if it must look into a slice or a pattern at `offset`, whose bytes it does not know.
  pub(crate) const fn segment(&self, offset: usize, always: bool, checked: bool) -> (bool, usize) {
    if checked && !always && self.rules_read_bytes() {
      return (true, self.size);
    }
    match self.uniform {
      Uniform::Any => return (true, self.size),
      Uniform::Pad => return (false, self.size),
      Uniform::No => {}
    }
    match self.kind {
      // With `always`, the answer is what a scalar is known to hold, and otherwise what it
      // requires.
      Kind::Scalar(spec) => {
        (!matches!(if always { spec.known } else { spec.valid }, Valid::Uninit), self.size)
      }
      Kind::Pattern(_) | Kind::Slice(_) => panic!("not sized"),
      Kind::Array(..) => (!always, self.size),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          let field = &fields[i];
          if offset < field.offset {
            // Padding before the field.
            return (false, field.offset);
          }
          if offset < field.offset + field.layout.size {
            let (init, end) = field.layout.segment(offset - field.offset, always, checked);
            return (init, field.offset + end);
          }
          i += 1;
        }
        (false, self.size)
      }
      // Nothing is known of what a union holds. As a target, it may need what any of its fields
      // needs.
      Kind::Enum(layout) if layout.union && always => (false, self.size),
      Kind::Enum(layout) => {
        let (start, end) = (layout.tag.offset, layout.tag.offset + layout.tag.layout.size);
        if offset >= start && offset < end {
          return (true, end);
        }
        // The same in every variant up to `stop`.
        let (mut i, mut every, mut some) = (0, true, false);
        let mut stop = if offset < start { start } else { self.size };
        while i < layout.variants.len() {
          // A variant that no value can be has nothing to tell. As a source, a variant that holds a
          // union may be one, whatever the fields of the union.
          let variant = &layout.variants[i];
          if !(if always { variant.may_exist() } else { variant.is_present() }) {
            i += 1;
            continue;
          }
          let (init, end) = variant.layout.segment(offset, always, checked);
          (every, some) = (every && init, some || init);
          if end < stop {
            stop = end;
          }
          i += 1;
        }
        (if always { every } else { some }, stop)
      }
    }
  }

  /// Returns the fields of a struct, given in declaration order, numbered and sorted by offset.
  #[must_use]
  pub const fn sort_fields<const N: usize>(mut fields: [Field; N]) -> [Field; N] {
    let (mut i, mut leaf) = (0, 0);
    while i < N {
      (fields[i].index, fields[i].leaf) = (i, leaf);
      leaf += fields[i].layout.leaves;
      i += 1;
    }
    // Stable insertion sort.
    let mut i = 1;
    while i < N {
      let mut j = i;
      while j > 0 && fields[j - 1].offset > fields[j].offset {
        fields.swap(j - 1, j);
        j -= 1;
      }
      i += 1;
    }
    fields
  }

  /// Returns the fields of `T`, a struct, a tuple or a variant of an enum of the `Rust`
  /// representation, as [`sort_fields`](Self::sort_fields) does, with each field of size 0 at the
  /// end of `T`. `rustc` may put such a field at any offset, and it has no byte to find there. So
  /// two layouts do not differ by the offset that it chose. A field that has rules stays where it
  /// is, since they are checked there.
  #[must_use]
  pub const fn sort_rust_fields<T, const N: usize>(mut fields: [Field; N]) -> [Field; N] {
    let mut i = 0;
    while i < N {
      if fields[i].layout.size == 0 && !fields[i].layout.has_rules {
        fields[i].offset = size_of::<T>();
      }
      i += 1;
    }
    Self::sort_fields(fields)
  }

  /// Returns the alignment of the type.
  #[inline]
  #[must_use]
  pub const fn align(&self) -> usize {
    self.align
  }

  /// Returns the size of the type if it is `Sized`, and otherwise the offset of its tail.
  #[inline]
  #[must_use]
  pub const fn size(&self) -> usize {
    self.size
  }

  #[inline]
  pub(crate) const fn is_unsized(&self) -> bool {
    self.unsized_
  }

  #[inline]
  pub(crate) const fn is_dynamic(&self) -> bool {
    self.unsized_ && self.tail > 0
  }

  #[inline]
  pub(crate) const fn stride(&self) -> usize {
    if self.unsized_ { self.tail } else { 0 }
  }

  /// Returns the size of a value whose tail has `len` elements, trailing padding included, or
  /// `None` if it overflows a `usize`.
  #[inline]
  pub(crate) const fn size_of_val(&self, len: usize) -> Option<usize> {
    if !self.unsized_ {
      return Some(self.size);
    }
    match self.tail.checked_mul(len) {
      Some(tail) => match self.size.checked_add(tail) {
        Some(extent) => round_up(extent, self.align),
        None => None,
      },
      None => None,
    }
  }

  /// Returns the `index`th declared field of a struct.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a struct, or has no `index`th declared field.
  #[doc(hidden)]
  #[must_use]
  pub const fn field(&self, index: usize) -> &Field {
    let Kind::Struct(fields, _) = self.kind else { panic!("not a struct") };
    let mut i = 0;
    while i < fields.len() {
      if fields[i].index == index {
        return &fields[i];
      }
      i += 1;
    }
    panic!("no such field")
  }

  /// Returns the offset of the `index`th declared field of a struct.
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a struct, or has no `index`th declared field.
  #[doc(hidden)]
  #[must_use]
  pub const fn field_offset(&self, index: usize) -> usize {
    self.field(index).offset
  }

  /// Returns the number of leaves in the fields of a struct that are declared before its `index`th
  /// field (`Field::leaf`).
  ///
  /// # Panics
  ///
  /// Panics if `self` is not a struct, or has no `index`th declared field.
  #[doc(hidden)]
  #[must_use]
  pub const fn field_leaf(&self, index: usize) -> usize {
    self.field(index).leaf
  }

  #[inline]
  pub(crate) const fn shape(&self) -> Shape {
    match self.kind {
      Kind::Scalar(spec) => Shape::Scalar(spec),
      Kind::Array(_, len) => Shape::Array(len),
      Kind::Slice(_) => Shape::Slice,
      Kind::Struct(..) => Shape::Struct,
      Kind::Pattern(dfa) => Shape::Pattern(dfa),
      Kind::Enum(layout) => Shape::Enum(layout),
    }
  }

  pub(crate) const fn rules_read_bytes(&self) -> bool {
    let (rules, mut i) = (self.rules(), 0);
    while i < rules.len() {
      if rules[i].reads_bytes() {
        return true;
      }
      i += 1;
    }
    false
  }

  pub(crate) const fn key(&self) -> Option<(usize, Spec)> {
    match self.kind {
      Kind::Scalar(spec) if spec.is_constrained() => Some((0, spec)),
      Kind::Struct(fields, _) => {
        let (mut best, mut i): (Option<(usize, Spec)>, usize) = (None, 0);
        while i < fields.len() {
          if let Some((offset, spec)) = fields[i].layout.key() {
            let offset = fields[i].offset + offset;
            if !matches!(best, Some((first, _)) if first <= offset) {
              best = Some((offset, spec));
            }
          }
          i += 1;
        }
        best
      }
      Kind::Array(elem, len) if len > 0 => elem.key(),
      _ => None,
    }
  }

  /// Returns how many elements of this layout the check of a slice takes at a time: as many as fit
  /// in 64 bytes if an element is 1 to 16 bytes and cheap ([`Layout::is_cheap`]), and otherwise 1.
  /// An element with an eager aim is checked alone, since its pointee is claimed once, and a block
  /// that is not valid is checked again an element at a time, to find where.
  pub(crate) const fn block(&self) -> usize {
    if self.size == 0
      || self.size > 16
      || self.unsized_
      || !self.is_cheap()
      || self.holds_eager_aims()
    {
      return 1;
    }
    64 / self.size
  }

  /// Returns whether checking a value takes a few comparisons: a scalar, an array of at most 16
  /// such elements, or a struct of such fields whose rules compute on its fields alone.
  const fn is_cheap(&self) -> bool {
    match self.kind {
      Kind::Scalar(_) => true,
      Kind::Array(elem, len) => len <= 16 && elem.is_cheap(),
      Kind::Struct(fields, rules) => {
        let mut i = 0;
        while i < fields.len() {
          if !fields[i].layout.is_cheap() {
            return false;
          }
          i += 1;
        }
        let mut i = 0;
        while i < 2 * rules.len() {
          if let Some(ops) = rules[i / 2].expression(i % 2)
            && !cheap_ops(ops)
          {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Slice(_) | Kind::Pattern(_) | Kind::Enum(_) => false,
    }
  }

  #[inline]
  pub(crate) const fn rules(&self) -> &'static [Rule] {
    match self.kind {
      Kind::Struct(_, rules) => rules,
      _ => &[],
    }
  }

  pub(crate) const fn rule_leaf(&self, r: usize) -> usize {
    self.leaves - self.rules().len() + r
  }

  pub(crate) const fn struct_fields(&self) -> &'static [Field] {
    match self.kind {
      Kind::Struct(fields, _) => fields,
      _ => &[],
    }
  }

  /// Returns whether a value of the layout holds an eager aim (`Check::Eager`).
  #[must_use]
  pub const fn holds_eager_aims(&self) -> bool {
    self.holds_eager(false)
  }

  pub(crate) const fn most_eager_aims(&self) -> usize {
    // An aim is a rule, which is a leaf.
    if self.leaves == 0 {
      return 0;
    }
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) => 0,
      Kind::Array(elem, len) => elem.most_eager_aims().saturating_mul(len),
      Kind::Slice(elem) => {
        if elem.most_eager_aims() == 0 {
          0
        } else {
          usize::MAX
        }
      }
      Kind::Struct(fields, rules) => {
        let mut aims = 0usize;
        let mut i = 0;
        while i < rules.len() {
          if let Some(aim) = rules[i].aim()
            && matches!(aim.check(), Check::Eager)
          {
            aims = aims.saturating_add(1);
          }
          i += 1;
        }
        let mut i = 0;
        while i < fields.len() {
          aims = aims.saturating_add(fields[i].layout.most_eager_aims());
          i += 1;
        }
        aims
      }
      Kind::Enum(layout) => {
        let (mut most, mut i) = (0, 0);
        while i < layout.variants.len() {
          let aims = layout.variants[i].layout.most_eager_aims();
          if aims > most {
            most = aims;
          }
          i += 1;
        }
        most
      }
    }
  }

  pub(crate) const fn holds_eager(&self, unidentified: bool) -> bool {
    // An aim is a rule, which is a leaf.
    if self.leaves == 0 {
      return false;
    }
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) => false,
      Kind::Array(elem, _) | Kind::Slice(elem) => elem.holds_eager(unidentified),
      Kind::Struct(fields, rules) => {
        let mut i = 0;
        while i < rules.len() {
          if let Some(aim) = rules[i].aim()
            && matches!(aim.check(), Check::Eager)
            && (!unidentified || !aim.id.known())
          {
            return true;
          }
          i += 1;
        }
        let mut i = 0;
        while i < fields.len() {
          if fields[i].layout.holds_eager(unidentified) {
            return true;
          }
          i += 1;
        }
        false
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].layout.holds_eager(unidentified) {
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns the number of parts of the layout: itself, and the parts of its fields, rules, element
  /// and variants. The stack of a check grows with the parts ([`AIM_PARTS`](crate::AIM_PARTS)).
  pub(crate) const fn parts(&self) -> usize {
    let mut parts = 1;
    match self.kind {
      Kind::Scalar(_) | Kind::Pattern(_) => {}
      Kind::Array(elem, _) | Kind::Slice(elem) => parts += elem.parts(),
      Kind::Struct(fields, rules) => {
        parts += rules.len();
        let mut i = 0;
        while i < fields.len() {
          parts = parts.saturating_add(fields[i].layout.parts());
          i += 1;
        }
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          parts = parts.saturating_add(layout.variants[i].layout.parts());
          i += 1;
        }
      }
    }
    parts
  }

  /// Returns the `size` or `len` rule that gives the length of a value from its first bytes: the
  /// struct's first one, or, if it is unsized, that of its last field, and so on.
  pub(crate) const fn length_rule(&self) -> Option<LengthRule> {
    let (mut layout, mut base) = (self, 0);
    loop {
      let Kind::Struct(fields, rules) = layout.kind else { return None };
      let mut i = 0;
      while i < rules.len() {
        match rules[i] {
          Rule::Size(ops) => return Some(LengthRule { base, elements: false, ops }),
          Rule::Len(ops) => return Some(LengthRule { base, elements: true, ops }),
          _ => {}
        }
        i += 1;
      }
      if fields.is_empty() || !layout.unsized_ {
        return None;
      }
      let last = &fields[fields.len() - 1];
      (layout, base) = (last.layout, base + last.offset);
    }
  }

  /// Returns whether a value of the layout tells the length of its tail from its sized fields: it
  /// is sized, or its `size` or `len` rule reads only its sized fields. The check of an aim and the
  /// read of its pointee both evaluate that rule, so they agree.
  pub(crate) const fn stores_length(&self) -> bool {
    match self.length_rule() {
      _ if !self.unsized_ => true,
      Some(rule) => rule.in_head(),
      None => false,
    }
  }

  /// Returns the scalar of the unsigned integer that the layout is, if it is one: a scalar for
  /// which `Spec::is_integer` is `true`, or a sized struct whose only field with a size is one, at
  /// offset 0 and as large as the struct.
  #[doc(hidden)]
  #[must_use]
  pub const fn as_integer(&self) -> Option<Spec> {
    match self.as_number() {
      Some(spec) if matches!(spec.number, Number::Unsigned) => Some(spec),
      _ => None,
    }
  }

  /// Returns the scalar that ends a sized layout, if it is an integer of 1 to 8 bytes with no
  /// padding after it: the length that a [`Thin`](crate::Thin) stores at the end of its `M`. A field
  /// of no byte after it, such as a `PhantomData`, changes nothing. Its valid values may be fewer
  /// than its type's, since what is stored before a value is checked before its length is read.
  pub(crate) const fn last_integer(&self) -> Option<Spec> {
    match self.kind {
      Kind::Scalar(spec)
        if spec.size >= 1
          && spec.size <= 8
          && spec.is_integer()
          && !matches!(spec.number, Number::Not) =>
      {
        Some(spec)
      }
      Kind::Struct(fields, _) if !self.unsized_ => {
        let mut i = fields.len();
        while i > 0 {
          i -= 1;
          let Field { offset, layout, .. } = fields[i];
          if layout.size > 0 {
            return if offset + layout.size == self.size { layout.last_integer() } else { None };
          }
        }
        None
      }
      _ => None,
    }
  }

  pub(crate) const fn as_number(&self) -> Option<Spec> {
    match self.kind {
      Kind::Scalar(spec)
        if spec.is_integer() && !matches!(spec.number, Number::Not) && spec.size >= 1 =>
      {
        Some(spec)
      }
      Kind::Struct(fields, _) if !self.unsized_ => {
        let (mut inner, mut i): (Option<&Layout>, usize) = (None, 0);
        while i < fields.len() {
          let field = &fields[i];
          if field.layout.size > 0 {
            if inner.is_some() || field.offset != 0 || field.layout.size != self.size {
              return None;
            }
            inner = Some(field.layout);
          }
          i += 1;
        }
        match inner {
          Some(inner) => inner.as_number(),
          None => None,
        }
      }
      _ => None,
    }
  }

  const fn number_field(&self) -> Option<&'static Layout> {
    let Kind::Struct(fields, _) = self.kind else { return None };
    if self.unsized_ || !self.is_free() || !(self.is_specified() || UNSTABLE) {
      return None;
    }
    let (mut inner, mut i): (Option<&'static Layout>, usize) = (None, 0);
    while i < fields.len() {
      let field = &fields[i];
      if field.layout.size > 0 {
        if inner.is_some() || field.offset != 0 || field.layout.size != self.size {
          return None;
        }
        inner = Some(field.layout);
      }
      i += 1;
    }
    match inner {
      Some(layout) if matches!(layout.kind, Kind::Scalar(_)) && layout.as_number().is_some() => {
        Some(layout)
      }
      Some(layout) => layout.number_field(),
      None => None,
    }
  }

  /// Returns whether every byte of every value, up to the end of its tail, is initialized. An enum
  /// is not taken to be, even if all its variants are.
  pub(crate) const fn initialized(&self) -> bool {
    match self.kind {
      Kind::Scalar(spec) => !spec.may_be_uninit(),
      Kind::Array(elem, _) | Kind::Slice(elem) => elem.initialized(),
      Kind::Pattern(_) => true,
      Kind::Struct(fields, _) => {
        let (mut i, mut covered) = (0, 0);
        while i < fields.len() {
          if fields[i].offset != covered || !fields[i].layout.initialized() {
            return false;
          }
          covered += fields[i].layout.size;
          i += 1;
        }
        covered == self.size
      }
      Kind::Enum(_) => false,
    }
  }

  /// Returns the tail of a struct as rules see it: its slice if it is unsized, else its last
  /// declared field. Another layout, or a struct without fields, has an empty tail that starts at
  /// its size.
  pub(crate) const fn tail_shape(&self) -> TailShape {
    let mut shape = TailShape { start: self.size, bytes: 0, len: 0, array: false };
    let Kind::Struct(fields, _) = self.kind else { return shape };
    if self.unsized_ || fields.is_empty() {
      return shape;
    }
    let last = last_declared(fields);
    (shape.start, shape.bytes) = (last.offset, last.layout.size);
    // The array it ends with, if any.
    let mut layout = last.layout;
    loop {
      match layout.kind {
        Kind::Array(_, len) => {
          (shape.len, shape.array) = (len, true);
          return shape;
        }
        Kind::Struct(fields, _) if !fields.is_empty() => layout = last_declared(fields).layout,
        _ => return shape,
      }
    }
  }

  #[inline]
  pub(crate) const fn head(&self) -> usize {
    self.size
  }

  /// Returns whether all-zero bytes are a valid value of the layout that meets its `valid(..)`
  /// ranges. With `strict`, it is also `false` where zero bytes make a part, other than a struct,
  /// whose layout Rust leaves to the compiler and `puns` does not assume. The fields of a struct
  /// are zeros in every order.
  pub(crate) const fn zeroable(&self, strict: bool) -> bool {
    if strict && !self.stable.specified && !matches!(self.kind, Kind::Struct(..)) {
      return false;
    }
    match self.kind {
      Kind::Scalar(spec) => spec.contains(0),
      Kind::Array(elem, len) => len == 0 || elem.zeroable(strict),
      Kind::Slice(elem) => elem.zeroable(strict),
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          if !fields[i].layout.zeroable(strict) {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Pattern(dfa) => dfa.states[0].accept,
      // A field of a union that zeros are.
      Kind::Enum(layout) if layout.union => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].is_present() && layout.variants[i].layout.zeroable(strict) {
            return true;
          }
          i += 1;
        }
        false
      }
      // The variant whose tag is 0, if any.
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if layout.variants[i].tags().has(0) && layout.variants[i].is_present() {
            let (fields, mut j) = (layout.variants[i].fields(), 0);
            while j < fields.len() {
              if !fields[j].layout.zeroable(strict) {
                return false;
              }
              j += 1;
            }
            return true;
          }
          i += 1;
        }
        false
      }
    }
  }

  /// Returns whether the values of the layout are any initialized bytes, as many in every layout
  /// that Rust allows, whatever its parts and their order.
  pub(crate) const fn is_any_bytes(&self) -> bool {
    self.leaves == 0 && self.stable.size && matches!(self.uniform, Uniform::Any)
  }

  /// Returns whether two structs compute their rules over the same extent, so that a rule of one is
  /// the same function of the bytes of each as the same rule of the other (`Layout::has_rule`).
  pub(crate) const fn same_extent(&self, other: &Layout) -> bool {
    let (Kind::Struct(..), Kind::Struct(..)) = (self.kind, other.kind) else {
      return false;
    };
    let (tail, other_tail) = (self.tail_shape(), other.tail_shape());
    self.size == other.size
      && self.tail == other.tail
      && self.unsized_ == other.unsized_
      && tail.start == other_tail.start
      && tail.bytes == other_tail.bytes
      && tail.len == other_tail.len
      && tail.array == other_tail.array
  }

  /// Returns whether the struct `self` has the rule `r` of the struct `other`, of the same extent
  /// ([`Layout::same_extent`]), as the same function of its bytes: the same rule
  /// ([`Rule::equals`]).
  ///
  /// An aim that is not shared depends on those before it: they place an aim at the cursor, and the
  /// pointees of a value are in the order of its aims and share no byte. So all of them up to `r`
  /// are found in `self`, each as another aim, in the same order, and no aim at the cursor of `self`
  /// comes before one that `other` has without it. A field with the extent of `other` may hold aims
  /// that the same ones prove, so there `other` is proven only by its own type.
  pub(crate) const fn has_rule(&self, other: &Layout, r: usize) -> bool {
    let (mine, theirs) = (self.rules(), other.rules());
    let ordered = theirs[r].is_ordered();
    if ordered && other.wraps_eager_aims() {
      return false;
    }
    let (mut i, mut j, mut moved) = (0, if ordered { 0 } else { r }, false);
    while j <= r {
      if !ordered || theirs[j].is_ordered() {
        while i < mine.len() && !mine[i].equals(&theirs[j]) {
          moved |= mine[i].at_cursor();
          i += 1;
        }
        if i == mine.len() || moved && theirs[j].at_cursor() {
          return false;
        }
        i += 1;
      }
      j += 1;
    }
    true
  }

  /// Returns whether the aims that claim pointees are, at any depth, at offsets in the order of the
  /// claims, which is that of the declaration. A struct of the `Rust` representation may have its
  /// fields in another one.
  pub(crate) const fn claims_in_place(&self) -> bool {
    match self.kind {
      Kind::Struct(fields, _) => {
        let (mut i, mut last) = (0, 0);
        while i < fields.len() {
          if fields[i].layout.holds_eager_aims() {
            if fields[i].index < last || !fields[i].layout.claims_in_place() {
              return false;
            }
            last = fields[i].index;
          }
          i += 1;
        }
        true
      }
      Kind::Array(elem, _) | Kind::Slice(elem) => elem.claims_in_place(),
      Kind::Enum(layout) => {
        let mut i = 0;
        while i < layout.variants.len() {
          if !layout.variants[i].layout.claims_in_place() {
            return false;
          }
          i += 1;
        }
        true
      }
      Kind::Scalar(_) | Kind::Pattern(_) => true,
    }
  }

  /// Returns whether a field of the struct has as many bytes as the struct and holds an eager aim.
  const fn wraps_eager_aims(&self) -> bool {
    let Kind::Struct(fields, _) = self.kind else {
      return false;
    };
    let mut i = 0;
    while i < fields.len() {
      let field = fields[i].layout;
      if field.size == self.size && field.unsized_ == self.unsized_ && field.holds_eager_aims() {
        return true;
      }
      i += 1;
    }
    false
  }

  /// Returns whether two layouts require and guarantee the same values at the same places. Their
  /// identities are not compared.
  #[expect(
    clippy::many_single_char_names,
    reason = "`a` and `x` are parts of `self`, `b` and `y` the same parts of `other`"
  )]
  pub(crate) const fn equals(&self, other: &Layout) -> bool {
    if self.size != other.size
      || self.align != other.align
      || self.tail != other.tail
      || self.unsized_ != other.unsized_
    {
      return false;
    }
    if self.is_any_bytes() && other.is_any_bytes() {
      return true;
    }
    match (self.kind, other.kind) {
      // Both what a scalar requires and what it is known to hold are compared, so a layout that
      // only requires what another guarantees (`valid(..)` on a `u8`, and a `bool`) is not the
      // same.
      //
      // A scalar that may be uninitialized is equal to none. Two such scalars can require the same
      // values and be known to hold the same values while one is padding where the other is not.
      (Kind::Scalar(a), Kind::Scalar(b)) => {
        !a.may_be_uninit()
          && a.size == b.size
          && same_valid(a.valid, b.valid, a.endian, b.endian)
          && same_valid(a.known, b.known, a.endian, b.endian)
      }
      (Kind::Array(a, n), Kind::Array(b, m)) => n == m && a.equals(b),
      (Kind::Slice(a), Kind::Slice(b)) => a.equals(b),
      (Kind::Struct(a, ra), Kind::Struct(b, rb)) => {
        // A rule may read where the tail starts and how long it is, which the fields alone do not
        // tell: which one is the last is a matter of their declaration.
        if a.len() != b.len() || ra.len() != rb.len() || !(ra.is_empty() || self.same_extent(other))
        {
          return false;
        }
        let mut i = 0;
        while i < a.len() {
          if a[i].offset != b[i].offset || !a[i].layout.equals(b[i].layout) {
            return false;
          }
          i += 1;
        }
        let mut i = 0;
        while i < ra.len() {
          if !ra[i].equals(&rb[i]) {
            return false;
          }
          i += 1;
        }
        true
      }
      // The same automaton, state by state: an `id` only tells two apart (it is a field that
      // safe code writes, and proves nothing).
      (Kind::Pattern(a), Kind::Pattern(b)) => a.id == b.id && a.same(b),
      (Kind::Enum(a), Kind::Enum(b)) => {
        if a.tag.offset != b.tag.offset
          || a.union != b.union
          || !a.tag.layout.equals(b.tag.layout)
          || a.variants.len() != b.variants.len()
        {
          return false;
        }
        let mut i = 0;
        while i < a.variants.len() {
          let (x, y) = (&a.variants[i], &b.variants[i]);
          if !x.tags().equals(&y.tags()) || x.holds_tag != y.holds_tag || !x.layout.equals(y.layout)
          {
            return false;
          }
          i += 1;
        }
        true
      }
      _ => false,
    }
  }
}

/// The offsets of the `C` fields of a struct, measured on the struct as compiled in `N` bytes of
/// uninitialized memory (`Layout::measure_base`).
///
/// # Safety
///
/// `OFFSETS` must hold the offset, in the type as compiled, of each field that the implementation
/// of [`Pun`] derived for the type lists, in that order. That implementation relies on them.
#[doc(hidden)]
pub unsafe trait Offsets<const N: usize, const C: usize> {
  /// The offset of each field, in order.
  const OFFSETS: [usize; C];
}

/// Returns 2 to the power `k`, or `isize::MAX` if that is less: the bytes of memory of class `k`
/// for `Layout::offsets`.
const fn class(k: u32) -> usize {
  if k < usize::BITS - 1 { 1 << k } else { usize::MAX >> 1 }
}

/// Returns the offsets of `T` measured in `N` bytes, in a function of its own so that const
/// evaluation for one `N` evaluates no constant of another.
const fn offsets_in<T: ?Sized + Offsets<N, C>, const N: usize, const C: usize>() -> [usize; C] {
  T::OFFSETS
}

/// Declares `Layout::offsets` for the classes `$k` of [`class`], then the class `$last`, which
/// holds every type.
///
/// The memory is that of the smallest class that holds a `T` with an empty tail, a local of the
/// evaluation of `Offsets::OFFSETS`, freed when it ends: a constant would be kept until the end of
/// the compilation, and hashed byte by byte by an incremental build. If const evaluation cannot
/// allocate it, the build fails.
macro_rules! offsets {
  ($($k:literal)*; $last:literal) => {
    impl Layout {
      /// Returns the offsets of the `C` fields of `T`, measured on `T` as compiled, in memory that
      /// holds a `T` with an empty tail, whatever its size.
      ///
      /// # Safety
      ///
      /// The caller must ensure the requirements of [`Layout::measure_base`].
      #[doc(hidden)]
      #[must_use]
      pub const unsafe fn offsets<T, const C: usize>(probe: *const T) -> [usize; C]
      where
        T: ?Sized $(+ Offsets<{ class($k) }, C>)* + Offsets<{ class($last) }, C>,
      {
        // SAFETY: The caller ensures the requirements of `measure_base`, which are those of
        // `head_size`.
        let size = unsafe { ptr::head_size(probe) };
        $(if size <= class($k) {
          return offsets_in::<T, { class($k) }, C>();
        })*
        offsets_in::<T, { class($last) }, C>()
      }
    }
  };
}

offsets!(12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41
  42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62; 63);

/// Returns whether two sets of values, of scalars of the same size, are the same.
///
/// Two sets of ranges are the same only if the scalars have the same byte order.
#[expect(
  clippy::many_single_char_names,
  reason = "`a` and `x` are of one scalar, `b` and `y` the same of the other"
)]
const fn same_valid(a: Valid, b: Valid, endian_a: Endian, endian_b: Endian) -> bool {
  match (a, b) {
    (Valid::Uninit, Valid::Uninit) | (Valid::Any, Valid::Any) => true,
    (Valid::In(x), Valid::In(y)) => {
      let mut i = 0;
      while i < x.len() && i < y.len() && x[i].0 == y[i].0 && x[i].1 == y[i].1 {
        i += 1;
      }
      endian_a.equals(endian_b) && x.len() == y.len() && i == x.len()
    }
    _ => false,
  }
}

// -------------------------------------------------------------------------------------------------
// `Dfa`

/// A deterministic finite automaton over bytes, for the values of an unsized type such as `str`.
///
/// It has 1 to 64 states, since the analysis holds a set of states in a `u64`. It accepts bytes
/// that lead edge by edge, from the first state, to a state that accepts. A rule runs one with
/// `matches(DFA, start, end)` ([Functions](crate::reference::rules#functions)).
///
/// The `id` only tells automata apart early: two patterns are the same layout only if their
/// automata have the same `id`, states and edges, so give one automaton one `id`. Bytes are checked
/// with `str::from_utf8` only for an automaton with the `id`, states and edges of [`Dfa::UTF8`].
///
/// # Examples
///
/// ```
/// use puns::{
///   Pun,
///   layout::{Dfa, DfaState},
/// };
///
/// /// Binary digits, at least one.
/// const BINARY: &Dfa = &Dfa {
///   id: u32::from_be_bytes(*b"bits"),
///   states: &[
///     // Nothing yet.
///     DfaState { accept: false, edges: &[(b'0', b'1', 1)] },
///     // A digit or more.
///     DfaState { accept: true, edges: &[(b'0', b'1', 1)] },
///   ],
/// };
///
/// #[derive(Pun, Clone, Copy)]
/// #[repr(C)]
/// #[pun(assert(matches(BINARY, 0, 4)))]
/// struct Nibble([u8; 4]);
///
/// assert!(puns::try_pun::<_, Nibble>(*b"0110").is_ok());
/// assert!(puns::try_pun::<_, Nibble>(*b"0120").is_err());
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Dfa {
  /// A number that tells automata apart. Those of this crate are 1 to 6.
  pub id: u32,
  /// The states, the first of which is the initial one. An edge leads to the index of a state in
  /// this slice.
  pub states: &'static [DfaState],
}

/// A state of a [`Dfa`]: whether bytes may end in it, and where each byte leads from it.
///
/// # Examples
///
/// ```
/// use puns::layout::Dfa;
///
/// let start = &Dfa::HEX.states[0];
/// let leads = |byte: u8| start.edges.iter().any(|edge| (edge.0..=edge.1).contains(&byte));
/// assert!(start.accept && leads(b'c') && leads(b'C') && !leads(b'g'));
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct DfaState {
  /// Whether bytes that end in this state are accepted.
  pub accept: bool,
  /// The edges, sorted and disjoint, each `(first byte, last byte, next state)`: a byte from the
  /// first to the last, inclusive, leads to the next state. A byte that no edge covers is not
  /// accepted.
  pub edges: &'static [(u8, u8, u8)],
}

impl Dfa {
  /// UTF-8, as the Unicode Standard defines it (table 3-7, "Well-Formed UTF-8 Byte Sequences"), the
  /// values of `str`, in 8 states.
  pub const UTF8: &'static Dfa = &Dfa {
    id: 1,
    states: &[
      // 0: between two characters.
      DfaState {
        accept: true,
        edges: &[
          (0x00, 0x7f, 0),
          (0xc2, 0xdf, 1),
          (0xe0, 0xe0, 4),
          (0xe1, 0xec, 2),
          (0xed, 0xed, 5),
          (0xee, 0xef, 2),
          (0xf0, 0xf0, 6),
          (0xf1, 0xf3, 3),
          (0xf4, 0xf4, 7),
        ],
      },
      // 1, 2, 3: that many continuation bytes to go.
      DfaState { accept: false, edges: &[(0x80, 0xbf, 0)] },
      DfaState { accept: false, edges: &[(0x80, 0xbf, 1)] },
      DfaState { accept: false, edges: &[(0x80, 0xbf, 2)] },
      // 4: after `E0`, no overlong encoding.
      DfaState { accept: false, edges: &[(0xa0, 0xbf, 1)] },
      // 5: after `ED`, no surrogate.
      DfaState { accept: false, edges: &[(0x80, 0x9f, 1)] },
      // 6: after `F0`, no overlong encoding.
      DfaState { accept: false, edges: &[(0x90, 0xbf, 2)] },
      // 7: after `F4`, nothing above `U+10FFFF`.
      DfaState { accept: false, edges: &[(0x80, 0x8f, 2)] },
    ],
  };

  /// ASCII: any number of bytes below `0x80`, none included.
  pub const ASCII: &'static Dfa =
    &Dfa { id: 2, states: &[DfaState { accept: true, edges: &[(0x00, 0x7f, 0)] }] };

  /// Any number of decimal digits, `0` to `9`, none included.
  pub const DIGITS: &'static Dfa =
    &Dfa { id: 3, states: &[DfaState { accept: true, edges: &[(b'0', b'9', 0)] }] };

  /// Any number of octal digits, `0` to `7`, none included.
  pub const OCTAL: &'static Dfa =
    &Dfa { id: 4, states: &[DfaState { accept: true, edges: &[(b'0', b'7', 0)] }] };

  /// Any number of hexadecimal digits, of either case, none included.
  pub const HEX: &'static Dfa = &Dfa {
    id: 5,
    states: &[DfaState {
      accept: true,
      edges: &[(b'0', b'9', 0), (b'A', b'F', 0), (b'a', b'f', 0)],
    }],
  };

  /// UTF-8 without `U+0000` (the strings of MQTT).
  pub const UTF8_NO_NUL: &'static Dfa = &Dfa {
    id: 6,
    states: &[
      DfaState {
        accept: true,
        edges: &[
          (0x01, 0x7f, 0),
          (0xc2, 0xdf, 1),
          (0xe0, 0xe0, 4),
          (0xe1, 0xec, 2),
          (0xed, 0xed, 5),
          (0xee, 0xef, 2),
          (0xf0, 0xf0, 6),
          (0xf1, 0xf3, 3),
          (0xf4, 0xf4, 7),
        ],
      },
      DfaState { accept: false, edges: &[(0x80, 0xbf, 0)] },
      DfaState { accept: false, edges: &[(0x80, 0xbf, 1)] },
      DfaState { accept: false, edges: &[(0x80, 0xbf, 2)] },
      DfaState { accept: false, edges: &[(0xa0, 0xbf, 1)] },
      DfaState { accept: false, edges: &[(0x80, 0x9f, 1)] },
      DfaState { accept: false, edges: &[(0x90, 0xbf, 2)] },
      DfaState { accept: false, edges: &[(0x80, 0x8f, 2)] },
    ],
  };

  /// Returns whether two automata have the same states and edges, which their `id`s do not prove.
  pub(crate) const fn same(&self, other: &Dfa) -> bool {
    if self.states.len() != other.states.len() {
      return false;
    }
    let mut state = 0;
    while state < self.states.len() {
      let (ours, theirs) = (&self.states[state], &other.states[state]);
      if ours.accept != theirs.accept || ours.edges.len() != theirs.edges.len() {
        return false;
      }
      let mut edge = 0;
      while edge < ours.edges.len() {
        let (first, second) = (ours.edges[edge], theirs.edges[edge]);
        if first.0 != second.0 || first.1 != second.1 || first.2 != second.2 {
          return false;
        }
        edge += 1;
      }
      state += 1;
    }
    true
  }

  pub(crate) const fn accepts_bytes(&self, bytes: &[u8]) -> bool {
    let (mut state, mut i) = (0, 0);
    'bytes: while i < bytes.len() {
      let (edges, mut j) = (self.states[state].edges, 0);
      while j < edges.len() {
        if edges[j].0 <= bytes[i] && bytes[i] <= edges[j].1 {
          state = edges[j].2 as usize;
          i += 1;
          continue 'bytes;
        }
        j += 1;
      }
      return false;
    }
    self.states[state].accept
  }

  /// Asserts that the automaton is well formed.
  ///
  /// # Panics
  ///
  /// Panics if the automaton has no state or more than 64, or if an edge of a state is empty, leads
  /// to no state, or does not follow the edge before it.
  const fn check(&self) {
    assert!(!self.states.is_empty() && self.states.len() <= 64, "a DFA has 1 to 64 states");
    let mut i = 0;
    while i < self.states.len() {
      let (edges, mut j) = (self.states[i].edges, 0);
      while j < edges.len() {
        assert!(
          edges[j].0 <= edges[j].1 && (edges[j].2 as usize) < self.states.len(),
          "a DFA edge is empty or leads to no state"
        );
        assert!(j == 0 || edges[j - 1].1 < edges[j].0, "DFA edges must be sorted and disjoint");
        j += 1;
      }
      i += 1;
    }
  }

  /// Returns the states reached from the states of `set` by a byte of `lo..=hi`, and whether every
  /// such byte leads somewhere from every state of `set`.
  ///
  /// A set of states has one bit per state, the bit `1 << i` for the state `i`.
  pub(crate) const fn step(&self, set: u64, lo: u8, hi: u8) -> (u64, bool) {
    let (mut next, mut total, mut state) = (0, true, 0);
    while state < self.states.len() {
      if set & (1 << state) != 0 {
        // `need` is the first byte of `lo..=hi` that no edge covers so far.
        let (edges, mut need, mut i) = (self.states[state].edges, lo as u16, 0);
        while i < edges.len() && need <= hi as u16 {
          let (first, last, to) = edges[i];
          if last as u16 >= need && first <= hi {
            total &= first as u16 <= need;
            next |= 1 << to;
            need = last as u16 + 1;
          }
          i += 1;
        }
        total &= need > hi as u16;
      }
      state += 1;
    }
    (next, total)
  }

  pub(crate) const fn accepts(&self, set: u64) -> bool {
    let mut state = 0;
    while state < self.states.len() {
      if set & (1 << state) != 0 && !self.states[state].accept {
        return false;
      }
      state += 1;
    }
    true
  }

  pub(crate) const fn reachable(&self) -> u64 {
    let mut set = 1;
    loop {
      let next = set | self.step(set, 0, 0xff).0;
      if next == set {
        return set;
      }
      set = next;
    }
  }

  /// Returns whether the automaton is [`Dfa::UTF8`], by its `id`, states and edges, so that
  /// [`Dfa::matches_utf8`] checks it. It is meant for a `const`, where it costs nothing at run
  /// time.
  pub(crate) const fn is_utf8(&self) -> bool {
    self.id == Self::UTF8.id && self.same(Self::UTF8)
  }

  /// Returns whether the automaton accepts the `len` bytes at `ptr`, by its states and edges.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `ptr` is valid for reads of `len` bytes, which are initialized.
  #[inline]
  pub(crate) const unsafe fn matches(&self, ptr: *const u8, len: usize) -> bool {
    // SAFETY: This satisfies the safety contract of `slice::from_raw_parts` [1]. `ptr` is valid for
    // reads of `len` initialized bytes, by contract on the caller, so it is non-null [2], and the
    // bytes are in one allocation, whose size fits in an `isize`. A `u8` is aligned at any
    // address. The slice lives only during this call, which writes no memory.
    //
    // [1] Per https://doc.rust-lang.org/1.99.0/core/slice/fn.from_raw_parts.html:
    //
    //     Behavior is undefined if any of the following conditions are violated:
    //
    //     - `data` must be non-null, valid for reads for `len * size_of::<T>()` many bytes, and
    //       it must be properly aligned. [...]
    //     - `data` must point to `len` consecutive properly initialized values of type `T`.
    //     - The memory referenced by the returned slice must not be mutated for the duration of
    //       lifetime `'a`, except inside an `UnsafeCell`.
    //     - The total size `len * size_of::<T>()` of the slice must be no larger than
    //       `isize::MAX`, and adding that size to `data` must not “wrap around” the address
    //       space.
    //
    // [2] Per https://doc.rust-lang.org/1.99.0/core/ptr/index.html#safety:
    //
    //     A null pointer is never valid for reads/writes.
    self.accepts_bytes(unsafe { core::slice::from_raw_parts(ptr, len) })
  }

  /// Returns whether the `len` bytes at `ptr` are UTF-8, using `str::from_utf8`. This is what
  /// [`Dfa::UTF8`] accepts, faster than by its states.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `ptr` is valid for reads of `len` bytes, which are initialized.
  #[inline]
  pub(crate) const unsafe fn matches_utf8(ptr: *const u8, len: usize) -> bool {
    // SAFETY: As in `Dfa::matches`, the requirements of `slice::from_raw_parts` hold by contract
    // on the caller, and the slice lives only during this call.
    core::str::from_utf8(unsafe { core::slice::from_raw_parts(ptr, len) }).is_ok()
  }
}

// -------------------------------------------------------------------------------------------------
// `Rule`

/// An operation of the expression of a [`Rule`], in postfix order.
///
/// The operations work on a stack and variables, with the meaning of [The language of
/// rules](crate::reference::rules). A binary operation replaces the two values on top with its
/// result, the value pushed first being its left side. A comparison gives 1 or 0.
///
/// # Examples
///
/// [`Layout::structure`] refuses operations that do not make one value, such as a `Shortcut` that
/// skips less than its right side and `Both`:
///
/// ```compile_fail,E0080
/// use puns::layout::{Field, Layout, Op, Rule, Spec};
///
/// #[repr(C)]
/// struct Count(u8);
///
/// const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
/// const FIELDS: [Field; 1] = [Field::new(0, &BYTE)];
/// const COUNT: Op = Op::load::<u8>(0);
/// const RULES: [Rule; 1] = [Rule::Assert(&[
///   COUNT,
///   Op::Lit(0),
///   Op::Ne,
///   Op::Shortcut { either: false, len: 3 },
///   COUNT,
///   Op::Lit(8),
///   Op::Lt,
///   Op::Both,
/// ])];
/// // SAFETY: `Count` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
/// const COUNTED: Layout =
///   unsafe { Layout::structure::<Count>(core::ptr::null(), &FIELDS, &RULES) };
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Op {
  /// Pushes a constant.
  Lit(u128),
  /// Pushes the integer of `size` bytes at `offset` in the struct, a field.
  Load {
    /// In bytes from the start of the struct.
    offset: usize,
    /// In bytes.
    size: u8,
    /// Whether the integer is big-endian.
    big: bool,
    /// `true` if it is a signed integer in two's complement, which is pushed sign-extended to 128
    /// bits, as `as u128` converts it in Rust, so that `-1` is `u128::MAX`.
    signed: bool,
  },
  /// Pushes the extent of the value in bytes, `size_of_val(self)` in a rule.
  Size,
  /// Replaces an offset with the integer of `size` bytes at that offset in the value.
  At {
    /// In bytes.
    size: u8,
    /// Whether the integer is big-endian.
    big: bool,
  },
  /// Replaces an offset with the variable-length integer of the form `form` at that offset in the
  /// value, or, with `length`, with its length in bytes.
  Varint {
    /// The form of the integer.
    form: Varint,
    /// Whether the result is its length in bytes rather than its value.
    length: bool,
  },
  /// Replaces two offsets, a start and an end, with the [`crc32`] of the bytes between them.
  Crc32,
  /// Replaces a start and an end with the `sum16` of the bytes between them, the IP checksum before
  /// it is complemented.
  Sum16,
  /// Replaces a start and an end with this CRC of the bytes between them.
  Crc(&'static Crc),
  /// Replaces four offsets with this CRC of the bytes between the first two, with the bytes between
  /// the last two read as zeros, for a CRC that covers the field that holds it.
  CrcZeros(&'static Crc),
  /// Replaces a start and an end with this checksum of the bytes between them.
  Checksum(Checksum),
  /// Replaces a start and an end with 1 if the automaton accepts the bytes between them, and 0
  /// otherwise.
  Matches(&'static Dfa),
  /// `+`.
  Add,
  /// `-`.
  Sub,
  /// `*`.
  Mul,
  /// `/`, rounded down.
  Div,
  /// `%`.
  Rem,
  /// `&`, bitwise.
  And,
  /// `|`, bitwise.
  Or,
  /// `^`, bitwise.
  Xor,
  /// `<<`, which drops the bits it shifts out.
  Shl,
  /// `>>`.
  Shr,
  /// `==`.
  Eq,
  /// `!=`.
  Ne,
  /// `<`.
  Lt,
  /// `<=`.
  Le,
  /// `>`.
  Gt,
  /// `>=`.
  Ge,
  /// `&&`, after its [`Op::Shortcut`] and its right side. Replaces both sides with the right side,
  /// as 1 or 0.
  Both,
  /// `||`, as [`Op::Both`].
  Either,
  /// Follows the left side of a `&&` (`either` is `false`) or a `||` (`either` is `true`). If the
  /// left side is `either`, it becomes the value, as 1 or 0, and the `len` operations that follow
  /// are not computed.
  Shortcut {
    /// The value of the left side that decides.
    either: bool,
    /// The operations not computed if it decides.
    len: u16,
  },
  /// `!` on a `bool`, which replaces 0 with 1, and any other value with 0.
  Not,
  /// Follows the condition of an `if`. If it is false, the `u16` operations that follow, the
  /// branch and its [`Op::Else`], are not computed, and a placeholder is the branch's value.
  Then(u16),
  /// Follows the branch of an `if` that is taken when its condition is true. The `u16` operations
  /// that follow, the `else` branch, are not computed, and a placeholder is their value.
  Else(u16),
  /// Follows the branches of an `if`. Replaces a condition and two values with the one that was
  /// computed: the first if the condition is true, and the second otherwise.
  Select,
  /// Takes a value off the stack into the variable of this index.
  Set(u8),
  /// Pushes the variable of this index.
  Get(u8),
  /// Replaces a value with what it becomes when it is replaced by `next` for as long as `cond`
  /// holds for it.
  Walk {
    /// The variable of the value.
    var: u8,
    /// What must hold for a step.
    cond: &'static [Op],
    /// What the value becomes at a step.
    next: &'static [Op],
  },
}

/// The unsigned integer types, of the constants of rules. The trait is sealed.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
  message = "a constant of `#[pun(..)]` is an unsigned integer: `{Self}` is not one",
  label = "`#[pun(..)]` computes on unsigned integers",
  note = "an expression of `#[pun(..)]` means what it means in Rust, where every integer is a `u128`"
)]
pub trait Unsigned: Copy + seal::Unsigned {}

mod seal {
  /// The supertrait of `Unsigned`, which no other crate can name.
  pub trait Unsigned {}
}

impl seal::Unsigned for u8 {}
impl seal::Unsigned for u16 {}
impl seal::Unsigned for u32 {}
impl seal::Unsigned for u64 {}
impl seal::Unsigned for u128 {}
impl seal::Unsigned for usize {}
impl Unsigned for u8 {}
impl Unsigned for u16 {}
impl Unsigned for u32 {}
impl Unsigned for u64 {}
impl Unsigned for u128 {}
impl Unsigned for usize {}

#[doc(hidden)]
impl Op {
  /// Returns `Op::Matches` of `dfa`, after checking that `dfa` is well formed.
  ///
  /// # Panics
  ///
  /// Panics if `dfa` has no state or more than 64, or if an edge of a state is empty, leads to no
  /// state, or does not follow the edge before it.
  #[doc(hidden)]
  #[must_use]
  pub const fn matches(dfa: &'static Dfa) -> Self {
    dfa.check();
    Op::Matches(dfa)
  }

  /// The greatest value of a `usize`, as a `u128`.
  #[doc(hidden)]
  pub const USIZE_MAX: u128 = usize::MAX as u128;

  /// Returns the value of a constant of a rule.
  #[doc(hidden)]
  #[must_use]
  pub const fn constant<T: Unsigned>(value: &T) -> u128 {
    // SAFETY: `Unsigned` is sealed, and implemented only for `u8`, `u16`, `u32`, `u64`, `u128` and
    // `usize`, which are at most 16 bytes. `value` is a reference, so valid for reads of
    // `size_of::<T>()` bytes. An integer is initialized and has no padding, so these bytes are
    // initialized. These are the requirements of `load`.
    unsafe { load(core::ptr::from_ref::<T>(value).cast(), size_of::<T>(), Endian::NATIVE) }
  }

  /// Returns the operation that pushes the field of type `T` at `offset`, read in its byte order.
  ///
  /// # Panics
  ///
  /// Panics if `T` is neither an unsigned integer nor a sized struct whose only field with a size
  /// is one and is as large as the struct.
  #[must_use]
  pub const fn load<T: crate::Pun>(offset: usize) -> Self {
    let Some(spec) = T::LAYOUT.as_integer() else {
      panic!(
        "a rule reads the unsigned integer fields of its struct, and this field is not one: read a \
         signed integer under a cast (`field as u128`), which sign-extends it, and the bytes of a \
         floating-point number, a `bool`, a `char` or an enum with `le(offset, size)` or \
         `be(offset, size)`"
      )
    };
    Op::Load { offset, size: spec.size as u8, big: !spec.endian.is_little(), signed: false }
  }

  /// Returns the operation that pushes the value of the field of type `T` at `offset`, as a cast
  /// converts it.
  ///
  /// # Panics
  ///
  /// Panics if `T` is neither an integer, signed or not, nor a sized struct whose only field with a
  /// size is one and is as large as the struct.
  #[doc(hidden)]
  #[must_use]
  pub const fn load_as<T: crate::Pun>(offset: usize) -> Self {
    let Some(spec) = T::LAYOUT.as_number() else {
      panic!(
        "a rule casts the integer fields of its struct, and this field is not one (a \
         floating-point number, a `bool`, a `char` or an enum is not): read its bytes with \
         `le(offset, size)` or `be(offset, size)`"
      )
    };
    let signed = matches!(spec.number, Number::Signed);
    Op::Load { offset, size: spec.size as u8, big: !spec.endian.is_little(), signed }
  }

  /// Returns `Op::At` of an unsigned integer of `size` bytes in the byte order `endian`.
  ///
  /// # Panics
  ///
  /// Panics if `size` is not 1 to 16.
  #[doc(hidden)]
  #[must_use]
  pub const fn at(size: usize, endian: Endian) -> Self {
    assert!(
      size >= 1 && size <= 16,
      "`le` and `be` read 1 to 16 bytes, an unsigned integer of at most 128 bits"
    );
    Op::At { size: size as u8, big: !endian.is_little() }
  }

  #[expect(
    clippy::many_single_char_names,
    reason = "`a`, `b`, `c` of one side are compared with `x`, `y`, `z` of the other"
  )]
  const fn equals(&self, other: &Op) -> bool {
    match (*self, *other) {
      (Op::Lit(a), Op::Lit(b)) => a == b,
      (
        Op::Load { offset: a, size: b, big: c, signed: d },
        Op::Load { offset: w, size: x, big: y, signed: z },
      ) => a == w && b == x && c == y && d == z,
      (Op::At { size: a, big: b }, Op::At { size: x, big: y }) => a == x && b == y,
      (Op::Varint { form: a, length: b }, Op::Varint { form: x, length: y }) => {
        a as u8 == x as u8 && b == y
      }
      (Op::Crc(a), Op::Crc(b)) | (Op::CrcZeros(a), Op::CrcZeros(b)) => a.equals(b),
      (Op::Checksum(a), Op::Checksum(b)) => a as u8 == b as u8,
      (Op::Matches(a), Op::Matches(b)) => a.same(b),
      (Op::Set(a), Op::Set(b)) | (Op::Get(a), Op::Get(b)) => a == b,
      (Op::Shortcut { either: a, len: b }, Op::Shortcut { either: x, len: y }) => a == x && b == y,
      (Op::Then(a), Op::Then(b)) | (Op::Else(a), Op::Else(b)) => a == b,
      (Op::Walk { var: a, cond: b, next: c }, Op::Walk { var: x, cond: y, next: z }) => {
        a == x && same_ops(b, y) && same_ops(c, z)
      }
      (
        Op::Lit(_)
        | Op::Load { .. }
        | Op::At { .. }
        | Op::Varint { .. }
        | Op::Crc(_)
        | Op::CrcZeros(_)
        | Op::Checksum(_)
        | Op::Matches(_)
        | Op::Set(_)
        | Op::Get(_)
        | Op::Shortcut { .. }
        | Op::Then(_)
        | Op::Else(_)
        | Op::Walk { .. },
        _,
      )
      | (
        _,
        Op::Lit(_)
        | Op::Load { .. }
        | Op::At { .. }
        | Op::Varint { .. }
        | Op::Crc(_)
        | Op::CrcZeros(_)
        | Op::Checksum(_)
        | Op::Matches(_)
        | Op::Set(_)
        | Op::Get(_)
        | Op::Shortcut { .. }
        | Op::Then(_)
        | Op::Else(_)
        | Op::Walk { .. },
      ) => false,
      // Other operations hold no data.
      (a, b) => a.code() == b.code(),
    }
  }

  const fn code(self) -> u8 {
    // A number for each variant, by an exhaustive `match`, so that a new variant needs one.
    match self {
      Op::Lit(_) => 0,
      Op::Load { .. } => 1,
      Op::Add => 2,
      Op::Sub => 3,
      Op::Mul => 4,
      Op::Div => 5,
      Op::Rem => 6,
      Op::And => 7,
      Op::Or => 8,
      Op::Xor => 9,
      Op::Shl => 10,
      Op::Shr => 11,
      Op::Eq => 12,
      Op::Ne => 13,
      Op::Lt => 14,
      Op::Le => 15,
      Op::Gt => 16,
      Op::Ge => 17,
      Op::Both => 18,
      Op::Either => 19,
      Op::Not => 20,
      Op::Size => 21,
      Op::At { .. } => 22,
      Op::Crc32 => 23,
      Op::Sum16 => 24,
      Op::Select => 25,
      Op::Set(_) => 26,
      Op::Get(_) => 27,
      Op::Walk { .. } => 28,
      Op::Shortcut { .. } => 29,
      Op::Varint { .. } => 30,
      Op::Crc(_) => 31,
      Op::CrcZeros(_) => 32,
      Op::Checksum(_) => 33,
      Op::Matches(_) => 34,
      Op::Then(_) => 35,
      Op::Else(_) => 36,
    }
  }
}

/// A CRC of 1 to 64 bits, given by its parameters in the [Catalogue of parametrised CRC
/// algorithms][catalogue].
///
/// The parameters are the `width` in bits, the polynomial `poly` without its high bit, the initial
/// register `init`, whether bits are `reflect`ed (least significant first, in each byte and in the
/// result), and `xorout`, combined with the result by XOR. A rule computes it with
/// `crc::<WIDTH, POLY, INIT, REFLECT, XOROUT>(start, end)`. A `Crc` holds 32 KiB of tables (2 KiB
/// on a 16-bit target), made in const evaluation, so it is meant to be a constant.
///
/// [catalogue]: https://reveng.sourceforge.io/crc-catalogue/all.htm
///
/// # Examples
///
/// ```
/// use puns::layout::Crc;
///
/// // CRC-32C (Castagnoli, iSCSI, SCTP).
/// static CASTAGNOLI: Crc = Crc::new(32, 0x1edc_6f41, 0xffff_ffff, true, 0xffff_ffff);
/// assert_eq!(CASTAGNOLI.check(b"123456789"), 0xe306_9283);
/// ```
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Crc {
  width: u32,
  poly: u64,
  init: u64,
  reflect: bool,
  xorout: u64,
  /// `tables[k][b]` is the register after the byte `b` then `k` zero bytes, from zero, in its low
  /// bits if reflected and its high bits otherwise, so that sixteen bytes take sixteen lookups that
  /// do not wait for each other.
  tables: Tables,
}

/// The tables of a [`Crc`], [`CRC_TABLES`] of them, of `u32`s for a CRC of at most 32 bits, which
/// take half the cache of `u64`s, and of `u64`s otherwise.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[expect(
  clippy::large_enum_variant,
  reason = "a `Crc` is a constant of 32 KiB, as it was with tables of `u64`s only: nothing to box"
)]
enum Tables {
  Narrow([[u32; 256]; CRC_TABLES]),
  Wide([[u64; 256]; CRC_TABLES]),
}

/// The number of tables of a [`Crc`]: 16, or 1 on a 16-bit target, where a value of at most 32 KiB
/// minus 1 cannot hold sixteen tables of `u64`s.
pub(crate) const CRC_TABLES: usize = if cfg!(target_pointer_width = "16") { 1 } else { 16 };

// The tables of a `Crc` are a value, which is at most `isize::MAX` bytes.
const _: () = assert!(size_of::<[[u64; 256]; CRC_TABLES]>() <= isize::MAX as usize);

impl Crc {
  /// The CRC-32 of Ethernet, zlib and PNG, which [`crc32`] computes, and `crc32(start, end)` in a
  /// rule.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::Crc;
  ///
  /// // Its check value.
  /// assert_eq!(Crc::CRC32.check(b"123456789"), 0xcbf4_3926);
  /// ```
  pub const CRC32: Self = Self::new(32, 0x04c1_1db7, 0xffff_ffff, true, 0xffff_ffff);

  /// Returns the CRC of these parameters ([`Crc`]).
  ///
  /// # Panics
  ///
  /// Panics if `width` is not 1 to 64, or if `poly`, `init` or `xorout` has more than `width` bits.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::Crc;
  ///
  /// // CRC-16/MODBUS, of its check value.
  /// const MODBUS: Crc = Crc::new(16, 0x8005, 0xffff, true, 0);
  /// assert_eq!(MODBUS.check(b"123456789"), 0x4b37);
  /// ```
  #[must_use]
  #[expect(clippy::large_stack_arrays, reason = "made in const evaluation, as a constant")]
  pub const fn new(width: u32, poly: u64, init: u64, reflect: bool, xorout: u64) -> Self {
    assert!(width >= 1 && width <= 64, "a CRC has 1 to 64 bits");
    let mask = u64::MAX >> (64 - width);
    assert!(
      poly <= mask && init <= mask && xorout <= mask,
      "a parameter has more bits than the CRC"
    );
    let (mut tables, mut i) = ([[0; 256]; CRC_TABLES], 0);
    while i < 256 {
      let mut register = if reflect { i as u64 } else { (i as u64) << 56 };
      let mut bit = 0;
      while bit < 8 {
        register = match (reflect, register & 1, register >> 63) {
          (true, 1, _) => (register >> 1) ^ (poly.reverse_bits() >> (64 - width)),
          (true, ..) => register >> 1,
          (false, _, 1) => (register << 1) ^ (poly << (64 - width)),
          (false, ..) => register << 1,
        };
        bit += 1;
      }
      tables[0][i] = register;
      i += 1;
    }
    // A zero byte more.
    let mut k = 1;
    while k < CRC_TABLES {
      let mut i = 0;
      while i < 256 {
        let register = tables[k - 1][i];
        tables[k][i] = if reflect {
          tables[0][(register & 0xff) as usize] ^ (register >> 8)
        } else {
          tables[0][(register >> 56) as usize] ^ (register << 8)
        };
        i += 1;
      }
      k += 1;
    }
    let tables = if width > 32 {
      Tables::Wide(tables)
    } else {
      // The register of the `u64`s, in a `u32`: its other bits are zeros.
      let (mut narrow, mut k) = ([[0; 256]; CRC_TABLES], 0);
      while k < CRC_TABLES {
        let mut i = 0;
        while i < 256 {
          narrow[k][i] = if reflect { tables[k][i] as u32 } else { (tables[k][i] >> 32) as u32 };
          i += 1;
        }
        k += 1;
      }
      Tables::Narrow(narrow)
    };
    Self { width, poly, init, reflect, xorout, tables }
  }

  /// Returns the CRC of `bytes`.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::layout::Crc;
  ///
  /// let bytes = b"The quick brown fox jumps over the lazy dog";
  /// assert_eq!(Crc::CRC32.check(bytes), u64::from(puns::crc32(bytes)));
  /// assert_eq!(Crc::CRC32.check(&[]), 0);
  /// ```
  #[must_use]
  pub const fn check(&self, bytes: &[u8]) -> u64 {
    self.compute(bytes, (0, 0))
  }

  /// Returns the CRC of `bytes`, with the bytes from `zeros.0` to `zeros.1` read as zeros.
  ///
  /// The range of zeros is clipped to the bytes, and is empty if `zeros.0` is not less than
  /// `zeros.1`.
  #[inline]
  pub(crate) const fn compute(&self, bytes: &[u8], zeros: (usize, usize)) -> u64 {
    let mut register = if self.reflect {
      self.init.reverse_bits() >> (64 - self.width)
    } else {
      self.init << (64 - self.width)
    };
    let to = if zeros.1 < bytes.len() { zeros.1 } else { bytes.len() };
    let from = if zeros.0 < to { zeros.0 } else { to };
    let (before, rest) = bytes.split_at(from);
    let (zeros, after) = rest.split_at(to - from);
    register = self.update(register, before);
    // As many zeros, a block at a time.
    let mut zeros = zeros.len();
    while zeros > 0 {
      let count = if zeros < 64 { zeros } else { 64 };
      register = self.update(register, [0; 64].split_at(count).0);
      zeros -= count;
    }
    register = self.update(register, after);
    if !self.reflect {
      register >>= 64 - self.width;
    }
    register ^ self.xorout
  }

  #[inline]
  const fn update(&self, register: u64, bytes: &[u8]) -> u64 {
    match &self.tables {
      // In a `u32`: the low bits of the register if reflected, else its high bits.
      Tables::Narrow(t) => {
        let narrow = if self.reflect { register as u32 } else { (register >> 32) as u32 };
        let narrow = Self::update_narrow(t, self.reflect, narrow, bytes);
        if self.reflect { narrow as u64 } else { (narrow as u64) << 32 }
      }
      Tables::Wide(t) => Self::update_wide(t, self.reflect, register, bytes),
    }
  }

  #[inline]
  const fn update_narrow(
    t: &[[u32; 256]; CRC_TABLES],
    reflect: bool,
    mut register: u32,
    bytes: &[u8],
  ) -> u32 {
    // With one table, every byte goes through the loop below.
    let (blocks, rest): (&[[u8; 16]], &[u8]) =
      if CRC_TABLES == 16 { bytes.as_chunks::<16>() } else { (&[], bytes) };
    // A slice: with one table, the indices of the sixteen are never reached (no block), which
    // the compiler cannot tell of an array.
    #[cfg(target_pointer_width = "16")]
    let t: &[[u32; 256]] = t;
    let mut i = 0;
    while i < blocks.len() {
      let b = &blocks[i];
      // The register is the first 4 bytes of a block: what it holds after them, and after the 12
      // that follow, is a lookup for each byte.
      let head = [b[0], b[1], b[2], b[3]];
      let x = register ^ if reflect { u32::from_le_bytes(head) } else { u32::from_be_bytes(head) };
      let x = if reflect { x.to_le_bytes() } else { x.to_be_bytes() };
      register = t[15][x[0] as usize]
        ^ t[14][x[1] as usize]
        ^ t[13][x[2] as usize]
        ^ t[12][x[3] as usize]
        ^ t[11][b[4] as usize]
        ^ t[10][b[5] as usize]
        ^ t[9][b[6] as usize]
        ^ t[8][b[7] as usize]
        ^ t[7][b[8] as usize]
        ^ t[6][b[9] as usize]
        ^ t[5][b[10] as usize]
        ^ t[4][b[11] as usize]
        ^ t[3][b[12] as usize]
        ^ t[2][b[13] as usize]
        ^ t[1][b[14] as usize]
        ^ t[0][b[15] as usize];
      i += 1;
    }
    let mut i = 0;
    while i < rest.len() {
      register = if reflect {
        t[0][((register ^ rest[i] as u32) & 0xff) as usize] ^ (register >> 8)
      } else {
        t[0][((register >> 24) ^ rest[i] as u32) as usize] ^ (register << 8)
      };
      i += 1;
    }
    register
  }

  #[inline]
  const fn update_wide(
    t: &[[u64; 256]; CRC_TABLES],
    reflect: bool,
    mut register: u64,
    bytes: &[u8],
  ) -> u64 {
    // With one table, every byte goes through the loop below.
    let (blocks, rest): (&[[u8; 16]], &[u8]) =
      if CRC_TABLES == 16 { bytes.as_chunks::<16>() } else { (&[], bytes) };
    // As above.
    #[cfg(target_pointer_width = "16")]
    let t: &[[u64; 256]] = t;
    let mut i = 0;
    while i < blocks.len() {
      let b = &blocks[i];
      // The register is the first 8 bytes of a block, as many as a `u64` holds (its bits that
      // are not those of the CRC are zeros): what it holds after them, and after the 8 bytes
      // that follow, is a lookup for each byte.
      let head = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
      let x = register ^ if reflect { u64::from_le_bytes(head) } else { u64::from_be_bytes(head) };
      let x = if reflect { x.to_le_bytes() } else { x.to_be_bytes() };
      register = t[15][x[0] as usize]
        ^ t[14][x[1] as usize]
        ^ t[13][x[2] as usize]
        ^ t[12][x[3] as usize]
        ^ t[11][x[4] as usize]
        ^ t[10][x[5] as usize]
        ^ t[9][x[6] as usize]
        ^ t[8][x[7] as usize]
        ^ t[7][b[8] as usize]
        ^ t[6][b[9] as usize]
        ^ t[5][b[10] as usize]
        ^ t[4][b[11] as usize]
        ^ t[3][b[12] as usize]
        ^ t[2][b[13] as usize]
        ^ t[1][b[14] as usize]
        ^ t[0][b[15] as usize];
      i += 1;
    }
    let mut i = 0;
    while i < rest.len() {
      register = if reflect {
        t[0][((register ^ rest[i] as u64) & 0xff) as usize] ^ (register >> 8)
      } else {
        t[0][((register >> 56) ^ rest[i] as u64) as usize] ^ (register << 8)
      };
      i += 1;
    }
    register
  }

  /// Returns the CRC of `bytes` with the first table only, as a target with one table computes it.
  #[cfg(test)]
  pub(crate) fn bytewise(&self, bytes: &[u8]) -> u64 {
    let mut register = if self.reflect {
      self.init.reverse_bits() >> (64 - self.width)
    } else {
      self.init << (64 - self.width)
    };
    // The first table, as the register of a `u64`.
    let t = |i: u64| match &self.tables {
      Tables::Narrow(t) if self.reflect => u64::from(t[0][i as usize]),
      Tables::Narrow(t) => u64::from(t[0][i as usize]) << 32,
      Tables::Wide(t) => t[0][i as usize],
    };
    for &byte in bytes {
      register = if self.reflect {
        t((register ^ u64::from(byte)) & 0xff) ^ (register >> 8)
      } else {
        t((register >> 56) ^ u64::from(byte)) ^ (register << 8)
      };
    }
    if !self.reflect {
      register >>= 64 - self.width;
    }
    register ^ self.xorout
  }

  const fn equals(&self, other: &Crc) -> bool {
    self.width == other.width
      && self.poly == other.poly
      && self.init == other.init
      && self.reflect == other.reflect
      && self.xorout == other.xorout
  }
}

/// A checksum of bytes, which `Op::Checksum` computes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Checksum {
  /// The sum of the bytes, not reduced, as the tar header holds it.
  Sum,
  /// Fletcher-16, two sums modulo 255, the first of the bytes and the second of the successive
  /// values of the first, as `second << 8 | first`.
  Fletcher16,
  /// Adler-32, of zlib, two sums modulo 65521, the first starting at 1, as `second << 16 | first`.
  Adler32,
}

#[doc(hidden)]
impl Checksum {
  const fn compute(self, bytes: &[u8]) -> u128 {
    let (modulo, mut first, mut second, mut i) = match self {
      Checksum::Sum => (0, 0u128, 0u128, 0),
      Checksum::Fletcher16 => (255, 0, 0, 0),
      Checksum::Adler32 => (65521, 1, 0, 0),
    };
    while i < bytes.len() {
      first += bytes[i] as u128;
      if modulo > 0 {
        first %= modulo;
        second = (second + first) % modulo;
      }
      i += 1;
    }
    match self {
      Checksum::Sum => first,
      Checksum::Fletcher16 => second << 8 | first,
      Checksum::Adler32 => second << 16 | first,
    }
  }
}

/// A form of variable-length integer, which `Op::Varint` reads.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Varint {
  /// Unsigned LEB128, of Protocol Buffers, WebAssembly, MQTT and DWARF, which has 7 bits per byte,
  /// least significant first, with the high bit set on every byte but the last.
  Leb128,
  /// The variable-length integer of QUIC (RFC 9000), in which the two high bits of the first byte
  /// give its length, 1, 2, 4 or 8 bytes, and the other bits are the value, big-endian.
  Quic,
  /// 7 bits per byte, most significant first, with the high bit set on every byte but the last, as
  /// ASN.1 writes tag numbers and the arcs of object identifiers, and as MIDI does.
  Vlq,
}

#[doc(hidden)]
impl Varint {
  /// Returns the value of the integer at `ptr`, of at most `size` bytes, and its length in bytes.
  ///
  /// # Errors
  ///
  /// Returns `None` if the integer does not end within `size` bytes, does not fit in a `u128`, or
  /// is in LEB128 and longer than 19 bytes.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `ptr` is valid for reads of `size` bytes, which are initialized.
  #[inline]
  const unsafe fn read(self, ptr: *const u8, size: usize) -> Option<(u128, usize)> {
    // SAFETY: As in `Dfa::matches`: `ptr` is valid for reads of `size` initialized bytes, by
    // contract on the caller, which meets the requirements of `slice::from_raw_parts`. The slice
    // lives only during this call, which writes no memory.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, size) };
    if matches!(self, Varint::Quic) {
      if bytes.is_empty() {
        return None;
      }
      let length = 1 << (bytes[0] >> 6);
      if bytes.len() < length {
        return None;
      }
      let (mut value, mut i) = ((bytes[0] & 0x3f) as u128, 1);
      while i < length {
        value = value << 8 | bytes[i] as u128;
        i += 1;
      }
      return Some((value, length));
    }
    let (mut value, mut i) = (0u128, 0);
    while i < bytes.len() {
      let bits = (bytes[i] & 0x7f) as u128;
      match self {
        // 18 bytes are 126 bits: the 19th can only add 2, and there is no 20th.
        Varint::Leb128 if i < 18 || (i == 18 && bits < 4) => value |= bits << (7 * i),
        Varint::Vlq if value >> 121 == 0 => value = value << 7 | bits,
        _ => return None,
      }
      i += 1;
      if bytes[i - 1] & 0x80 == 0 {
        return Some((value, i));
      }
    }
    None
  }
}

const fn cheap_ops(ops: &[Op]) -> bool {
  let mut i = 0;
  while i < ops.len() {
    if matches!(
      ops[i],
      Op::At { .. }
        | Op::Varint { .. }
        | Op::Crc32
        | Op::Sum16
        | Op::Crc(_)
        | Op::CrcZeros(_)
        | Op::Checksum(_)
        | Op::Matches(_)
        | Op::Walk { .. }
        | Op::Div
        | Op::Rem
    ) {
      return false;
    }
    i += 1;
  }
  true
}

pub(crate) const fn same_ops(a: &[Op], b: &[Op]) -> bool {
  let mut i = 0;
  while i < a.len() && i < b.len() && a[i].equals(&b[i]) {
    i += 1;
  }
  a.len() == b.len() && i == a.len()
}

/// A rule of a struct, what a value requires beyond the validity of its fields.
///
/// # Examples
///
/// [`Layout::structure`] refuses a `len` rule on a struct that does not end with an array, a slice
/// or a `str`:
///
/// ```compile_fail,E0080
/// use puns::layout::{Field, Layout, Op, Rule, Spec};
///
/// #[repr(C)]
/// struct Count(u8);
///
/// const BYTE: Layout = Layout::scalar::<u8>(Spec::any::<u8>());
/// const FIELDS: [Field; 1] = [Field::new(0, &BYTE)];
/// const RULES: [Rule; 1] = [Rule::Len(&[Op::load::<u8>(0)])];
/// // SAFETY: `Count` is `Sized`, and `Layout::structure` requires nothing of a `Sized` type.
/// const COUNTED: Layout =
///   unsafe { Layout::structure::<Count>(core::ptr::null(), &FIELDS, &RULES) };
/// ```
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub enum Rule {
  /// The extent of the value is the value of the expression.
  Size(&'static [Op]),
  /// The length of the tail of the value, an array, a slice or a `str`, is the value of the
  /// expression.
  Len(&'static [Op]),
  /// The value of the expression is not 0.
  Assert(&'static [Op]),
  /// A value at a place of the checked bytes that the struct points at (`Aim`), whose type is the
  /// `Pointee` of the item of this rule in the list `Pun::Rules`.
  Aim(Aim),
}

/// A value at a place of the checked bytes, which a struct points at.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub struct Aim {
  /// Where the pointee is.
  pub(crate) start: Start,
  /// How large the pointee is.
  pub(crate) extent: Extent,
  /// The size of the value of the pointee, without the elements of its tail if it is unsized.
  pub(crate) size: usize,
  /// The alignment of the pointee.
  pub(crate) align: usize,
  /// The identity of the type of the pointee.
  pub(crate) id: Id,
  /// Whether the pointee may be shared (`Aim::shared`).
  pub(crate) shared: bool,
}

/// Where the pointee of an [`Aim`] is.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub enum Start {
  /// At the address of the struct that holds the aim, plus the value of the expression, read as an
  /// `i128` in two's complement, so that a pointee may be before the struct.
  Stored(&'static [Op]),
  /// At the cursor of the struct.
  Next(Check),
}

/// How large the pointee of an `Aim` is.
#[derive(Copy, Clone, Debug)]
#[doc(hidden)]
pub enum Extent {
  /// What the pointee stores.
  Pointee,
  /// The value of the expression.
  Length(&'static [Op]),
  /// The value of the expression, in bytes.
  Bytes(&'static [Op]),
  /// To the end of the tail of the struct that holds the aim.
  Rest,
}

/// When the pointee of an `Aim` at the cursor (`Start::Next`) is checked.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[doc(hidden)]
pub enum Check {
  /// With the struct that holds it.
  Eager,
  /// When it is read.
  Lazy,
}

#[doc(hidden)]
impl Aim {
  /// Returns an aim at a `T`, the `Pointee` of the item of its rule in the list `Pun::Rules`.
  ///
  /// # Panics
  ///
  /// Panics if the extent does not apply to `T`: [`Extent::Length`] for a sized `T`, and an extent
  /// other than [`Extent::Pointee`] for a [`Thin`](crate::Thin), which stores its own. Panics too
  /// for [`Extent::Bytes`] and [`Extent::Rest`] at a stored place, which a region gives. A call in
  /// a constant does not compile then. That an unsized `T` whose extent is what it stores stores
  /// its length is asserted where the aim is checked or read, since the layout of `T` may hold this
  /// aim.
  #[must_use]
  pub const fn new<T: ?Sized + crate::Pointee>(start: Start, extent: Extent) -> Self {
    // The type of the pointee, not its layout, which may hold this aim.
    let sized = size_of::<<T::Value as crate::Pun>::Metadata>() == 0;
    assert!(!sized || !matches!(extent, Extent::Length(_)), "a sized pointee has no length");
    assert!(
      T::LENGTH.is_none() || matches!(extent, Extent::Pointee),
      "a `Thin` stores the length of its value, which no expression gives"
    );
    assert!(
      matches!(start, Start::Next(_)) || matches!(extent, Extent::Pointee | Extent::Length(_)),
      "a pointee at a stored place is as large as what it stores or a length says, not a size in \
       bytes"
    );
    Self {
      start,
      extent,
      size: T::POINTEE_SIZE,
      align: T::POINTEE_ALIGN,
      id: T::POINTEE_ID,
      shared: false,
    }
  }

  /// Returns the aim, whose pointee may be shared.
  ///
  /// # Panics
  ///
  /// Panics if the aim is not at a stored place: the pointee of an aim at the cursor is within the
  /// struct that holds it, and claims nothing. A call in a constant does not compile then.
  #[must_use]
  pub const fn shared(self) -> Self {
    assert!(matches!(self.start, Start::Stored(_)), "only a pointer may be shared");
    Self { shared: true, ..self }
  }

  /// Returns when the pointee is checked.
  #[must_use]
  pub const fn check(&self) -> Check {
    match self.start {
      Start::Stored(_) => Check::Eager,
      Start::Next(check) => check,
    }
  }

  pub(crate) const fn equals(&self, other: &Aim) -> bool {
    let same_start = match (self.start, other.start) {
      (Start::Stored(a), Start::Stored(b)) => same_ops(a, b),
      (Start::Next(a), Start::Next(b)) => a as u8 == b as u8,
      _ => false,
    };
    let same_extent = match (self.extent, other.extent) {
      (Extent::Pointee, Extent::Pointee) | (Extent::Rest, Extent::Rest) => true,
      (Extent::Length(a), Extent::Length(b)) | (Extent::Bytes(a), Extent::Bytes(b)) => {
        same_ops(a, b)
      }
      _ => false,
    };
    let typed = matches!(self.check(), Check::Eager) || matches!(self.extent, Extent::Pointee);
    let same_pointee =
      self.align == other.align && (!typed || self.size == other.size && self.id.equals(&other.id));
    same_start && same_extent && same_pointee && self.shared == other.shared
  }
}

const fn ops_read_bytes(ops: &[Op]) -> bool {
  let mut i = 0;
  while i < ops.len() {
    match ops[i] {
      Op::At { .. }
      | Op::Varint { .. }
      | Op::Crc32
      | Op::Sum16
      | Op::Crc(_)
      | Op::CrcZeros(_)
      | Op::Checksum(_)
      | Op::Matches(_) => return true,
      Op::Walk { cond, next, .. } if ops_read_bytes(cond) || ops_read_bytes(next) => return true,
      _ => {}
    }
    i += 1;
  }
  false
}

#[doc(hidden)]
impl Rule {
  pub(crate) const fn ops(&self) -> Option<&'static [Op]> {
    match *self {
      Rule::Size(ops)
      | Rule::Len(ops)
      | Rule::Assert(ops)
      | Rule::Aim(Aim { start: Start::Stored(ops), .. }) => Some(ops),
      Rule::Aim(_) => None,
    }
  }

  pub(crate) const fn extent_ops(&self) -> Option<&'static [Op]> {
    match *self {
      Rule::Aim(Aim { extent: Extent::Length(ops) | Extent::Bytes(ops), .. }) => Some(ops),
      _ => None,
    }
  }

  pub(crate) const fn expression(&self, which: usize) -> Option<&'static [Op]> {
    if which == 0 { self.ops() } else { self.extent_ops() }
  }

  pub(crate) const fn aim(&self) -> Option<Aim> {
    match *self {
      Rule::Aim(aim) => Some(aim),
      _ => None,
    }
  }

  pub(crate) const fn listed(&self) -> bool {
    matches!(self, Rule::Aim(_)) || self.ops().is_some()
  }

  pub(crate) const fn at_cursor(&self) -> bool {
    matches!(self, Rule::Aim(Aim { start: Start::Next(_), .. }))
  }

  /// Returns whether the rule is an aim whose pointee a check claims, or holds what it claims: an
  /// eager one that is not shared.
  pub(crate) const fn claims(&self) -> bool {
    match self.aim() {
      Some(aim) => matches!(aim.check(), Check::Eager) && !aim.shared,
      None => false,
    }
  }

  /// Returns whether the rule is an aim whose place among the others counts: one at the cursor,
  /// which places the next one, or one that claims ([`Rule::claims`]).
  const fn is_ordered(&self) -> bool {
    self.at_cursor() || self.claims()
  }

  pub(crate) const fn reads_bytes(&self) -> bool {
    let mut i = 0;
    while i < 2 {
      if let Some(ops) = self.expression(i)
        && ops_read_bytes(ops)
      {
        return true;
      }
      i += 1;
    }
    false
  }

  pub(crate) const fn equals(&self, other: &Rule) -> bool {
    match (self, other) {
      (Rule::Size(a), Rule::Size(b))
      | (Rule::Len(a), Rule::Len(b))
      | (Rule::Assert(a), Rule::Assert(b)) => same_ops(a, b),
      (Rule::Aim(a), Rule::Aim(b)) => a.equals(b),
      _ => false,
    }
  }
}

#[derive(Copy, Clone)]
pub(crate) struct TailShape {
  pub(crate) start: usize,
  pub(crate) bytes: usize,
  pub(crate) len: usize,
  pub(crate) array: bool,
}

#[derive(Copy, Clone)]
pub(crate) struct LengthRule {
  pub(crate) base: usize,
  /// Whether the expression is a number of elements of the tail (`len`), not a size in bytes
  /// (`size`).
  pub(crate) elements: bool,
  pub(crate) ops: &'static [Op],
}

impl LengthRule {
  /// Returns whether the rule reads only the sized fields, so that its value is known from them.
  /// Its walks are bounded by the sized fields wherever it is evaluated.
  pub(crate) const fn in_head(&self) -> bool {
    !ops_read_bytes(self.ops)
  }
}

/// The depth of the stack of the evaluator ([`Machine`]).
pub(crate) const STACK: usize = 16;
/// The number of variables of an expression.
pub(crate) const VARIABLES: usize = 8;
/// The greatest number of operations of an expression. With [`MAX_WALKS`], it keeps shallow the
/// recursion over the tree of operations that applies each one in a function of its own
/// (`validate::steps`). `#[derive(Pun)]` reports an expression past these limits.
pub(crate) const MAX_OPS: usize = 256;
/// The greatest depth of walks in an expression ([`MAX_OPS`]).
pub(crate) const MAX_WALKS: usize = 4;

/// Asserts that the expressions of `rules` are well formed, and read the fields of the struct only
/// within its first `head` bytes.
///
/// # Panics
///
/// Panics as [`check_ops`] does.
const fn check_rules(rules: &[Rule], head: usize) {
  let mut i = 0;
  while i < 2 * rules.len() {
    if let Some(ops) = rules[i / 2].expression(i % 2) {
      let sizes = matches!(rules[i / 2], Rule::Size(_) | Rule::Len(_));
      check_ops(ops, head, sizes, 0, 0);
    }
    i += 1;
  }
}

pub(crate) const fn op_at(ops: &[Op], index: usize) -> Option<Op> {
  if index < ops.len() { Some(ops[index]) } else { None }
}

/// Asserts that an expression is well formed.
///
/// The variables of `defined`, one bit each, are defined before the expression, which is inside
/// `walks` walks. With `sizes`, the expression is a size or a length, which cannot read the size of
/// the value. A load must be within the first `head` bytes.
///
/// A *branch* is what an [`Op::Shortcut`], [`Op::Then`] or [`Op::Else`] may leave out. It ends with
/// what it is a branch of, lies within the branch that holds it, and pushes one value without
/// taking any from below. The stack is then as deep whether or not it was computed, since the
/// evaluator pushes a placeholder for it, and what it defines is not defined after it. So what is
/// computed is what Rust computes, and no failure is left out.
///
/// # Panics
///
/// Panics in any of the following cases.
///
/// - The expression has more than [`MAX_OPS`] operations, nests walks deeper than [`MAX_WALKS`],
///   needs a stack deeper than [`STACK`], or uses a variable past [`VARIABLES`] or before it is
///   defined.
/// - A load is not within the first `head` bytes, a read of the value is not of 1 to 16 bytes, or a
///   size or a length reads the size of the value.
/// - The branches are not as above, or the expression does not leave exactly one value.
pub(crate) const fn check_ops(ops: &[Op], head: usize, sizes: bool, mut defined: u8, walks: usize) {
  assert!(ops.len() <= MAX_OPS, "an expression is too long");
  let (mut depth, mut i) = (0usize, 0);
  // The branches that are open, innermost last: the index of the operation that ends each, the
  // depth of the stack before it, the variables defined before it, and the operation that opened
  // it.
  let (mut branches, mut open) = ([(0usize, 0usize, 0u8, Op::Size); STACK], 0);
  while i < ops.len() {
    let op = ops[i];
    // An automaton written without `Op::matches` is checked here, before a validation runs it.
    if let Op::Matches(dfa) = op {
      dfa.check();
    }
    assert!(
      !(sizes && matches!(op, Op::Size)),
      "a size or a length cannot be computed from `size_of_val(self)`, which it defines"
    );
    // The branch that this operation ends, if any, and what it must be.
    let ends = open > 0 && branches[open - 1].0 == i;
    if ends {
      let (_, floor, before, opener) = branches[open - 1];
      assert!(depth == floor + 1, "malformed expression");
      let fits = match (opener, op) {
        (Op::Shortcut { either, .. }, Op::Both) => !either,
        (Op::Shortcut { either, .. }, Op::Either) => either,
        (Op::Then(_), Op::Else(_)) | (Op::Else(_), Op::Select) => true,
        _ => false,
      };
      assert!(fits, "malformed expression");
      (open, defined) = (open - 1, before);
    } else {
      assert!(
        !matches!(op, Op::Both | Op::Either | Op::Else(_) | Op::Select),
        "malformed expression"
      );
    }
    let (pops, pushes) = effect(op);
    assert!(depth >= pops, "malformed expression");
    assert!(open == 0 || depth - pops >= branches[open - 1].1, "malformed expression");
    // A branch that starts after this operation, and the operation that ends it: the one after
    // it, except for the branch of an `Else`, which is followed by the `Select` (which it does not
    // skip).
    if let Op::Shortcut { len, .. } | Op::Then(len) | Op::Else(len) = op {
      let end = i + len as usize + matches!(op, Op::Else(_)) as usize;
      assert!(depth >= 1 && len >= 1 && end < ops.len(), "malformed expression");
      assert!(open == 0 || end < branches[open - 1].0, "malformed expression");
      assert!(open < STACK, "expression is too deep");
      branches[open] = (end, depth, defined, op);
      open += 1;
    }
    match op {
      Op::At { size, .. } => assert!(
        size >= 1 && size <= 16,
        "`le` and `be` read 1 to 16 bytes, an unsigned integer of at most 128 bits"
      ),
      Op::Load { offset, size, .. } => {
        assert!(size >= 1 && size <= 16 && offset + size as usize <= head, "field out of bounds");
      }
      Op::Set(index) => {
        assert!((index as usize) < VARIABLES, "too many variables in an expression");
        defined |= 1 << index;
      }
      Op::Get(index) => {
        assert!((index as usize) < VARIABLES && defined & (1 << index) != 0, "no such variable");
      }
      Op::Walk { var, cond, next } => {
        assert!(walks < MAX_WALKS, "walks are nested too deeply");
        assert!((var as usize) < VARIABLES, "too many variables in an expression");
        check_ops(cond, head, sizes, defined | 1 << var, walks + 1);
        check_ops(next, head, sizes, defined | 1 << var, walks + 1);
      }
      _ => {}
    }
    depth = depth - pops + pushes;
    assert!(depth <= STACK, "expression is too deep");
    i += 1;
  }
  assert!(depth == 1 && open == 0, "malformed expression");
}

/// Returns how many values a computed operation takes off the stack and puts on it.
const fn effect(op: Op) -> (usize, usize) {
  match op {
    Op::Lit(_) | Op::Load { .. } | Op::Size | Op::Get(_) => (0, 1),
    Op::At { .. }
    | Op::Varint { .. }
    | Op::Not
    | Op::Walk { .. }
    | Op::Shortcut { .. }
    | Op::Then(_) => (1, 1),
    // After the branch that is taken when the condition is true, which it does not take off.
    Op::Else(_) => (0, 0),
    Op::Set(_) => (1, 0),
    Op::Select => (3, 1),
    Op::CrcZeros(_) => (4, 1),
    Op::Crc32
    | Op::Sum16
    | Op::Crc(_)
    | Op::Checksum(_)
    | Op::Matches(_)
    | Op::Add
    | Op::Sub
    | Op::Mul
    | Op::Div
    | Op::Rem
    | Op::And
    | Op::Or
    | Op::Xor
    | Op::Shl
    | Op::Shr
    | Op::Eq
    | Op::Ne
    | Op::Lt
    | Op::Le
    | Op::Gt
    | Op::Ge
    | Op::Both
    | Op::Either => (2, 1),
  }
}

/// The evaluator of the expressions of rules: a stack of values, and variables.
///
/// Each operation is a constant of the instance of the function that applies it
/// (`validate::steps`), so once inlined only the arithmetic of the expression remains. The stack is
/// one field per slot, reached by a `match` whose last case is the default, since one more case
/// costs instructions. What is not computed is marked by an index (`skip`), a constant on each
/// path. A failure ends the expression, so what follows is compiled knowing that nothing failed,
/// where a flag on each value would compute the side of a `||` that is not needed.
///
/// The operations of an expression must be applied in order, each once, to a machine that starts as
/// [`Machine::NEW`] or as [`Machine::enter`] makes it. [`check_ops`] ensures that the stack then
/// never holds more than [`STACK`] values, nor fewer than an operation takes.
#[derive(Copy, Clone)]
pub(crate) struct Machine {
  stack: Stack,
  variables: Variables,
  depth: usize,
  /// The operations before this index are not computed. They are the branch that an
  /// [`Op::Shortcut`], an [`Op::Then`] or an [`Op::Else`] leaves out.
  skip: usize,
}

/// Declares a type that holds `u128`s in one field per index, which the optimizer makes variables
/// of. An index past `last` reaches `last`, so that a `match` on it has no other case.
macro_rules! slots {
  ($($name:ident: [$($index:tt)+] $last:tt)+) => {$(
    #[derive(Copy, Clone)]
    struct $name($(slots!(@u128 $index),)+ u128);

    impl $name {
      const NEW: Self = Self($(slots!(@zero $index),)+ 0);

      // The last one is that of any other index, which is not asked for: no other case.
      #[inline(always)]
      const fn get(&self, index: usize) -> u128 {
        match index {
          $($index => self.$index,)+
          _ => self.$last,
        }
      }

      #[inline(always)]
      const fn set(&mut self, index: usize, value: u128) {
        match index {
          $($index => self.$index = value,)+
          _ => self.$last = value,
        }
      }
    }
  )+};
  (@u128 $index:tt) => { u128 };
  (@zero $index:tt) => { 0 };
}

slots! {
  Stack: [0 1 2 3 4 5 6 7 8 9 10 11 12 13 14] 15
  Variables: [0 1 2 3 4 5 6] 7
}

impl Machine {
  pub(crate) const NEW: Self =
    Self { stack: Stack::NEW, variables: Variables::NEW, depth: 0, skip: 0 };

  #[inline(always)]
  const fn get(&self, slot: usize) -> u128 {
    self.stack.get(slot)
  }

  #[inline(always)]
  const fn set(&mut self, slot: usize, value: u128) {
    self.stack.set(slot, value);
  }

  #[inline(always)]
  const fn push(&mut self, value: u128) {
    self.stack.set(self.depth, value);
    self.depth += 1;
  }

  #[inline(always)]
  pub(crate) const fn computes(&self, at: usize) -> bool {
    at >= self.skip
  }

  #[inline(always)]
  pub(crate) const fn result(&self) -> u128 {
    self.get(0)
  }

  /// Returns the value at the top of the stack.
  ///
  /// # Panics
  ///
  /// Panics if the stack is empty, where overflow checks are enabled.
  #[inline(always)]
  pub(crate) const fn top(&self) -> u128 {
    self.get(self.depth - 1)
  }

  /// Replaces the top of the stack by `value`, and returns `false`, the failure of the expression,
  /// if it is `None`.
  #[must_use]
  #[inline(always)]
  pub(crate) const fn replace(&mut self, value: Option<u128>) -> bool {
    match value {
      Some(value) => {
        self.set(self.depth - 1, value);
        true
      }
      None => false,
    }
  }

  /// Returns a machine with an empty stack, for an expression of a walk, whose variable `index` is
  /// `value` and whose other variables are those of `self`.
  #[inline(always)]
  pub(crate) const fn enter(&self, index: u8, value: u128) -> Self {
    let mut inner = Self { depth: 0, skip: 0, ..*self };
    inner.variables.set(index as usize, value);
    inner
  }

  /// Applies the operation `op`, at the index `at` of an expression, computed as `how` says
  /// (`narrow.rs`), over the value at `base`.
  ///
  /// `size` is the size of the value or, for a `size` or `len` rule, the number of bytes that can
  /// be read. Returns `false` if the operation fails, and `true` without doing anything if it is
  /// not computed. An [`Op::Walk`] is applied by `validate::walk`, and returns `false` here.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `op` is the operation at the index `at` of an expression of a rule in the layout of a
  ///   struct, which [`check_rules`] accepted, so that a [`Op::Load`] reads within the sized fields
  ///   of the struct.
  /// - `base` is valid for reads of the bytes of the sized fields of the struct, and of `size`
  ///   bytes.
  /// - The bytes that `op` reads are initialized: those of the field of an [`Op::Load`] and, for an
  ///   operation that reads bytes by offset ([`Layout::rules_read_bytes`]), all `size` bytes.
  // Not in debug builds, where this would only make every struct that has rules slow to build.
  #[must_use]
  #[cfg_attr(not(debug_assertions), inline(always))]
  pub(crate) const unsafe fn apply(
    &mut self,
    op: Op,
    at: usize,
    how: How,
    base: *const u8,
    size: usize,
  ) -> bool {
    if !self.computes(at) {
      return true;
    }
    let depth = self.depth;
    match op {
      Op::Lit(value) => self.push(value),
      Op::Load { offset, size, big, signed } => {
        let endian = if big { Endian::Big } else { Endian::Little };
        // SAFETY: `op` is an operation of a rule that `Layout::structure` accepted, by contract on
        // the caller. `check_ops` asserted that a load reads 1 to 16 bytes within the sized
        // fields of the struct. `base` is valid for reads of these bytes, which are initialized,
        // by contract on the caller. So `add(offset)` stays within them, and they meet the
        // requirements of `load`.
        let value = unsafe { load(base.add(offset), size as usize, endian) };
        self.push(if signed { sign_extend(value, size as usize) } else { value });
      }
      Op::Size => self.push(size as u128),
      Op::Get(index) => self.push(fit(self.variables.get(index as usize), how.result)),
      Op::Set(index) => {
        self.variables.set(index as usize, self.get(depth - 1));
        self.depth -= 1;
      }
      Op::Not => self.set(depth - 1, (self.get(depth - 1) == 0) as u128),
      Op::Varint { form, length } => {
        let offset = self.get(depth - 1);
        let value = if offset <= size as u128 {
          // SAFETY: `offset <= size`, which is checked above, and `base` is valid for reads of
          // `size` bytes, initialized since `op` reads bytes by offset, by contract on the caller.
          // So `add(offset)` stays within them, and the `size - offset` bytes from there meet the
          // requirements of `Varint::read`.
          match unsafe { form.read(base.add(offset as usize), size - offset as usize) } {
            Some((value, bytes)) => Some(if length { bytes as u128 } else { value }),
            None => None,
          }
        } else {
          None
        };
        return self.replace(value);
      }
      Op::At { size: width, big } => {
        let (offset, endian) =
          (self.get(depth - 1), if big { Endian::Big } else { Endian::Little });
        // In the value: one comparison of the offset, with what does not change in a walk.
        if size >= width as usize && offset <= (size - width as usize) as u128 {
          // SAFETY: `offset + width <= size`, which is checked above, and `base` is valid for reads
          // of `size` bytes, initialized since `op` reads bytes by offset, by contract on the
          // caller. `check_ops` asserted that `width` is 1 to 16. These are the requirements of
          // `add` and of `load`.
          self.set(depth - 1, unsafe { load(base.add(offset as usize), width as usize, endian) });
        } else {
          return false;
        }
      }
      op @ (Op::Crc32
      | Op::Sum16
      | Op::Crc(_)
      | Op::CrcZeros(_)
      | Op::Checksum(_)
      | Op::Matches(_)) => {
        // The range, and the one taken as zeros (none except for `CrcZeros`).
        let operands = if matches!(op, Op::CrcZeros(_)) { 4 } else { 2 };
        let (start, end) = (self.get(depth - operands), self.get(depth - operands + 1));
        let (zeros, to) =
          if operands == 4 { (self.get(depth - 2), self.get(depth - 1)) } else { (0, 0) };
        self.depth -= operands - 1;
        if start <= end && end <= size as u128 && zeros <= to && to <= size as u128 {
          // SAFETY: `start <= end <= size`, which is checked above, and `base` is valid for reads
          // of `size` bytes, initialized since `op` reads bytes by offset, by contract on the
          // caller. So `add(start)` stays within them, and the `end - start` bytes from there meet
          // the requirements of `slice::from_raw_parts`, as in `Dfa::matches`. The slice lives only
          // during this call, which writes no memory but `self`.
          let bytes = unsafe {
            core::slice::from_raw_parts(base.add(start as usize), (end - start) as usize)
          };
          // Where the zeros are in `bytes` (in the value: they fit a `usize`).
          let zeros = (zeros.saturating_sub(start) as usize, to.saturating_sub(start) as usize);
          let value = match op {
            Op::Crc32 => crc32_inline(bytes) as u128,
            Op::Sum16 => sum16_inline(bytes) as u128,
            Op::Crc(crc) | Op::CrcZeros(crc) => crc.compute(bytes, zeros) as u128,
            Op::Checksum(checksum) => checksum.compute(bytes),
            Op::Matches(dfa) => dfa.accepts_bytes(bytes) as u128,
            _ => 0,
          };
          self.set(depth - operands, value);
        } else {
          return false;
        }
      }
      // The left side decides: it is the value, and the right side is not computed.
      Op::Shortcut { either, len } => {
        if (self.get(depth - 1) != 0) == either {
          self.set(depth - 1, either as u128);
          self.skip = at + 1 + len as usize;
        }
      }
      // The condition is false: the branch is not computed, a placeholder is its value.
      Op::Then(len) => {
        if self.get(depth - 1) == 0 {
          self.push(0);
          self.skip = at + 1 + len as usize;
        }
      }
      // The branch was computed: the `else` branch is not, a placeholder is its value.
      Op::Else(len) => {
        self.push(0);
        self.skip = at + 1 + len as usize;
      }
      // The left side did not decide (see `Op::Shortcut`): the right side is the value.
      Op::Both | Op::Either => {
        self.set(depth - 2, (self.get(depth - 1) != 0) as u128);
        self.depth -= 1;
      }
      // One of the values is a placeholder, and not the one that the condition selects.
      Op::Select => {
        let value =
          if self.get(depth - 3) != 0 { self.get(depth - 2) } else { self.get(depth - 1) };
        self.set(depth - 3, fit(value, how.result));
        self.depth -= 2;
      }
      // `validate::walk` applies a walk, with the instances of the functions that apply its
      // expressions: the validation never gives one to this function (`validate::covers`).
      Op::Walk { .. } => return false,
      op => {
        match narrow::binary(op, how, self.get(depth - 2), self.get(depth - 1)) {
          Some(value) => self.set(depth - 2, fit(value, how.result)),
          None => return false,
        }
        self.depth -= 1;
      }
    }
    true
  }
}

// `walk_limit` adds 16 to the size of a value, at most `isize::MAX`: it does not overflow.
const _: () = assert!(isize::MAX as usize <= usize::MAX - 16);

/// Returns the greatest number of steps of a walk that may read `size` bytes, a step for each bit
/// of these bytes and for each bit of a `u128`, so that a walk ends.
///
/// `size` is at most `isize::MAX`, so adding 16 does not overflow.
#[inline(always)]
pub(crate) const fn walk_limit(size: usize) -> usize {
  (size + 16).saturating_mul(8)
}

/// Returns the binary operation `op` of `a` and `b` on `u128`, as an expression means it.
///
/// Returns `None` where Rust would panic, and for an operation that is not binary.
#[inline(always)]
pub(crate) const fn binary(op: Op, a: u128, b: u128) -> Option<u128> {
  match op {
    Op::Add => a.checked_add(b),
    Op::Sub => a.checked_sub(b),
    Op::Mul => a.checked_mul(b),
    Op::Div => a.checked_div(b),
    Op::Rem => a.checked_rem(b),
    Op::And => Some(a & b),
    Op::Or => Some(a | b),
    Op::Xor => Some(a ^ b),
    Op::Shl => {
      if b < 128 {
        Some(a << b)
      } else {
        None
      }
    }
    Op::Shr => {
      if b < 128 {
        Some(a >> b)
      } else {
        None
      }
    }
    Op::Eq => Some((a == b) as u128),
    Op::Ne => Some((a != b) as u128),
    Op::Lt => Some((a < b) as u128),
    Op::Le => Some((a <= b) as u128),
    Op::Gt => Some((a > b) as u128),
    Op::Ge => Some((a >= b) as u128),
    Op::Lit(_)
    | Op::Load { .. }
    | Op::Size
    | Op::Not
    | Op::At { .. }
    | Op::Varint { .. }
    | Op::Crc32
    | Op::Sum16
    | Op::Crc(_)
    | Op::CrcZeros(_)
    | Op::Checksum(_)
    | Op::Matches(_)
    | Op::Both
    | Op::Either
    | Op::Select
    | Op::Set(_)
    | Op::Get(_)
    | Op::Shortcut { .. }
    | Op::Then(_)
    | Op::Else(_)
    | Op::Walk { .. } => None,
  }
}

/// Returns the CRC-32 of `bytes`, [`Crc::CRC32`], computed sixteen bytes at a time.
///
/// The frame check sequence of an Ethernet frame is the CRC-32 of what is before it, least
/// significant byte first.
///
/// # Examples
///
/// ```
/// assert_eq!(puns::crc32(b"123456789"), 0xcbf43926);
/// ```
#[must_use]
pub const fn crc32(bytes: &[u8]) -> u32 {
  crc32_inline(bytes)
}

#[inline(always)]
const fn crc32_inline(bytes: &[u8]) -> u32 {
  // Slicing by 16, as `Crc`, with tables of `u32`s (16 KiB, built at compile time). Without
  // carry-less multiplication, which a `const fn` cannot reach on stable Rust, it is the fastest.
  const TABLES: [[u32; 256]; 16] = {
    let mut tables = [[0u32; 256]; 16];
    let mut i = 0;
    while i < 256 {
      let (mut value, mut bit) = (i as u32, 0);
      while bit < 8 {
        value = if value & 1 != 0 { (value >> 1) ^ 0xedb8_8320 } else { value >> 1 };
        bit += 1;
      }
      tables[0][i] = value;
      i += 1;
    }
    let mut k = 1;
    while k < 16 {
      let mut i = 0;
      while i < 256 {
        let value = tables[k - 1][i];
        tables[k][i] = tables[0][(value & 0xff) as usize] ^ (value >> 8);
        i += 1;
      }
      k += 1;
    }
    tables
  };
  let (blocks, rest) = bytes.as_chunks::<16>();
  let (t, mut crc, mut i) = (&TABLES, !0u32, 0);
  while i < blocks.len() {
    let b = &blocks[i];
    let x = (crc ^ u32::from_le_bytes([b[0], b[1], b[2], b[3]])).to_le_bytes();
    crc = t[15][x[0] as usize]
      ^ t[14][x[1] as usize]
      ^ t[13][x[2] as usize]
      ^ t[12][x[3] as usize]
      ^ t[11][b[4] as usize]
      ^ t[10][b[5] as usize]
      ^ t[9][b[6] as usize]
      ^ t[8][b[7] as usize]
      ^ t[7][b[8] as usize]
      ^ t[6][b[9] as usize]
      ^ t[5][b[10] as usize]
      ^ t[4][b[11] as usize]
      ^ t[3][b[12] as usize]
      ^ t[2][b[13] as usize]
      ^ t[1][b[14] as usize]
      ^ t[0][b[15] as usize];
    i += 1;
  }
  let mut i = 0;
  while i < rest.len() {
    crc = t[0][((crc ^ rest[i] as u32) & 0xff) as usize] ^ (crc >> 8);
    i += 1;
  }
  !crc
}

/// Returns the ones' complement sum of the big-endian 16-bit words of `bytes`.
///
/// A last byte alone is a high byte. The sum is 0 only if every byte is 0, and is otherwise the
/// value of `1..=0xffff` congruent to the sum of the words modulo `0xffff`. It is `0xffff` over
/// data that holds its own IP, UDP or TCP checksum. A rule computes it with `sum16(start, end)`.
///
/// # Examples
///
/// ```
/// assert_eq!(puns::sum16(&[0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7]), 0xddf2);
/// ```
#[must_use]
pub const fn sum16(bytes: &[u8]) -> u16 {
  sum16_inline(bytes)
}

/// The number of blocks of 8 bytes that [`sum16`] adds before it folds the sum: 2^20, or
/// `usize::MAX` where that does not fit. On a 16-bit target, a value has at most 2^12 blocks.
const SUM16_FOLD: usize = if usize::BITS > 20 { 1 << (20 % usize::BITS) } else { usize::MAX };

// A block adds less than 2^33 to the sum: `SUM16_FOLD` of them never carry out of a `u64`.
const _: () = assert!((SUM16_FOLD as u128) << 33 < 1 << 64);

#[inline(always)]
const fn sum16_inline(bytes: &[u8]) -> u16 {
  // Eight bytes at a time, in the byte order of the target, as two halves of 32 bits added into a
  // `u64` (RFC 1071): words of the other byte order sum to the sum with its bytes swapped, which
  // is swapped back. Folded every 2^20 blocks, long before a carry could be lost (2^31). As the
  // sum word by word folded at each step: `0` for no or only zero bytes, else the value of
  // `1..=0xffff` that is congruent to the sum modulo `0xffff`.
  let (mut blocks, rest) = bytes.as_chunks::<8>();
  let mut sum = 0u64;
  while !blocks.is_empty() {
    let (now, later) =
      blocks.split_at(if blocks.len() > SUM16_FOLD { SUM16_FOLD } else { blocks.len() });
    let (mut wide, mut i) = (0u64, 0);
    while i < now.len() {
      let block = u64::from_ne_bytes(now[i]);
      wide += (block & 0xffff_ffff) + (block >> 32);
      i += 1;
    }
    sum = fold(sum + fold(wide) as u64) as u64;
    blocks = later;
  }
  if cfg!(target_endian = "little") {
    sum = (sum as u16).swap_bytes() as u64;
  }
  // What remains, big-endian: fewer than 8 bytes, from an even offset.
  let mut i = 0;
  while i < rest.len() {
    let low = if i + 1 < rest.len() { rest[i + 1] } else { 0 };
    sum += ((rest[i] as u64) << 8) | low as u64;
    i += 2;
  }
  fold(sum)
}

#[inline(always)]
const fn fold(mut sum: u64) -> u16 {
  while sum > 0xffff {
    sum = (sum & 0xffff) + (sum >> 16);
  }
  sum as u16
}

/// Returns the inclusive bounds of a range of `#[pun(valid(..))]`, of a field of type `T`. Without
/// `start`, it starts at 0, and without `end`, it ends at the greatest value of the size of `T`.
///
/// # Panics
///
/// Panics if the range is empty.
#[doc(hidden)]
#[must_use]
pub const fn range<T>(start: Option<u128>, end: Option<u128>, inclusive: bool) -> (u128, u128) {
  let start = match start {
    Some(start) => start,
    None => 0,
  };
  let end = match end {
    Some(end) if inclusive => end,
    Some(end) => {
      assert!(end > start, "empty range");
      end - 1
    }
    None => max_value(size_of::<T>()),
  };
  assert!(start <= end, "empty range");
  (start, end)
}

/// Returns inclusive `ranges` sorted, with the ranges that overlap or are adjacent merged, and
/// their count, as [`sorted_ranges`] does. Each range must have its low bound at most its high
/// bound.
#[doc(hidden)]
#[must_use]
pub const fn merge_ranges<const N: usize>(
  mut ranges: [(u128, u128); N],
) -> ([(u128, u128); N], usize) {
  let mut i = 1;
  while i < N {
    let mut j = i;
    while j > 0 && ranges[j - 1].0 > ranges[j].0 {
      ranges.swap(j - 1, j);
      j -= 1;
    }
    i += 1;
  }
  let (mut merged, mut len, mut i) = ([(0, 0); N], 0, 0);
  while i < N {
    if len > 0 && (ranges[i].0 <= merged[len - 1].1 || ranges[i].0 - merged[len - 1].1 == 1) {
      if ranges[i].1 > merged[len - 1].1 {
        merged[len - 1].1 = ranges[i].1;
      }
    } else {
      merged[len] = ranges[i];
      len += 1;
    }
    i += 1;
  }
  (merged, len)
}

/// Returns the bytes of `value`, of at most 16 bytes, as an unsigned integer in the target's byte
/// order.
///
/// # Panics
///
/// Panics if `T` is larger than 16 bytes.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - Every byte of `value` is initialized.
#[doc(hidden)]
pub const unsafe fn bits_of<T>(value: T) -> u128 {
  assert!(size_of::<T>() <= 16, "an enum without fields cannot be larger than 16 bytes");
  // Not dropped: a `const fn` cannot drop a value of a generic type.
  let value = core::mem::ManuallyDrop::new(value);
  // SAFETY: `size_of::<T>() <= 16`, which is asserted above. `value` is a local of this function,
  // a `ManuallyDrop<T>`, which has the layout of a `T` [1]. So it is valid for reads of
  // `size_of::<T>()` bytes, and no other code writes it. These bytes are initialized, by contract
  // on the caller. These are the requirements of `load`.
  //
  // [1] Per https://doc.rust-lang.org/1.99.0/core/mem/struct.ManuallyDrop.html:
  //
  //     `ManuallyDrop<T>` is guaranteed to have the same layout and bit validity as `T`, and is
  //     subject to the same layout optimizations as `T`.
  unsafe { load((&raw const value).cast(), size_of::<T>(), Endian::NATIVE) }
}

/// A value of each of the `N` variants of an enum `E` whose fields have samples, on which the
/// derive reads tags and offsets.
#[doc(hidden)]
pub type Samples<E, const N: usize> = [Option<mem::MaybeUninit<E>>; N];
