//! The layout of an enum of the `Rust` representation, found by experiments in const evaluation on
//! a sample of each variant.
//!
//! Stable Rust names neither where the tag of such an enum is nor its values: `offset_of!` on
//! variants, `mem::variant_count` and `discriminant_value` are unstable, and nothing tells a niche.
//! `#[derive(Pun)]` makes a *sample* of each variant ([`sample`]), and finds the offsets of the
//! fields by matching on it. [`discover`] finds the rest by experiments, most of which change bytes
//! of a copy of a sample and read its variant with `mem::discriminant`. Every conclusion is
//! observed or verified, and a wrong one refuses the enum or fails the build. Their number grows
//! with the variants and the scalars that may hold a niche, not with the size of the fields.
//!
//! # Cases
//!
//! - **No variant has values.** The enum has no tag.
//! - **One variant has values**, and either no other variant is laid out or its fields start at 0.
//!   The enum is a struct of its fields, as `Result<u32, Infallible>` is of its `u32`. `rustc`
//!   lays out a variant without values only if one of its fields has a size, and fields at 0 mean
//!   that the niche, if any, is in its own fields.
//! - **A direct tag**, where no fields start at 0: an integer of native byte order at offset 0,
//!   which `rustc` widens to every byte before the first field of any variant where an integer has
//!   that size and that alignment ([`tag_width`]). `enum { A(u16), B(u32) }` has a tag of 2 bytes
//!   whose high byte is 0, and an `Option` of a type without niche that is aligned to 32 has a tag
//!   of 1 byte, then 31 bytes of padding. The tag is read in every sample, so it is exact on either
//!   byte order.
//! - **A niche**, where some field starts at 0: a scalar of one variant, the *dataful* one, that its
//!   type restricts and that no field of another variant covers ([`try_niches`]). The scalars of
//!   every variant are tried, those of the largest first.
//!
//! Any other layout is refused, and the result is checked against the size and the alignment of
//! the enum (`Layout::enumeration`). A variant that holds a union none of whose fields has values
//! may have values with a tag that no experiment finds, so the enum is refused. The fields of a
//! variant without values are not in the layout (`FIELD` is `None`). Without the `unstable`
//! feature, the layout must equal the one that [`assume`](crate::assume) gives, where it applies.
//!
//! # What the experiments rely on
//!
//! The experiments rely on the facts below, each a section of [What no documentation
//! states](crate::reference::soundness#what-no-documentation-states), and on the valid values of a
//! layout being valid for `rustc`, as `Pun` promises, so that the tags of the other variants of a
//! niche are not values of its field.
//!
//! ## The layout is the same at run time
//!
//! [The layout in const evaluation](crate::reference::soundness#the-layout-in-const-evaluation).
//!
//! ## One scalar tells the variant
//!
//! [The tag of an enum of the `Rust`
//! representation](crate::reference::soundness#the-tag-of-an-enum-of-the-rust-representation):
//! a direct tag or a niche, and nothing outside it. The bytes of the tag, moved from the sample of
//! each variant to that of another, make it that variant ([`try_tag`]), while a wrong candidate
//! changes nothing. The gaps of each variant outside the tag, filled with zeros and then with ones,
//! leave it that variant ([`decided_by`]). The tags differ, and are not values of the niche scalar.
//!
//! ## The variant is read from the tag
//!
//! [The variant read from the tag](crate::reference::soundness#the-variant-read-from-the-tag).
//! [`try_tag`] relies on it, and a byte that it moves and is padding stays padding.
//!
//! ## Const evaluation fails on what is not a value
//!
//! [Errors of const evaluation](crate::reference::soundness#errors-of-const-evaluation). With the
//! next fact, the build fails if the tag of a variant but the dataful one, read in its sample, is
//! padding.
//!
//! ## A fresh value has uninitialized padding
//!
//! [The padding of a new value](crate::reference::soundness#the-padding-of-a-new-value).
//!
//! ## The discriminant is the index
//!
//! [The discriminant of an enum of the `Rust`
//! representation](crate::reference::soundness#the-discriminant-of-an-enum-of-the-rust-representation).
//! [`variant`] reads it, and every sample is checked to be its own variant.

use core::mem::{self, MaybeUninit};

use crate::layout::{Endian, Field, Kind, Layout, Spec, Valid, load, max_value};

/// Returns a `T` that is valid for the Rust Reference, though its rules may not hold, with each
/// scalar at its least value and padding uninitialized: of an enum, its first variant with values.
///
/// # Panics
///
/// Panics if `T` has no value.
pub const fn sample<T: crate::Pun>() -> MaybeUninit<T> {
  assert!(T::LAYOUT.is_inhabited(), "a type without values has no sample");
  let mut value = MaybeUninit::<T>::uninit();
  // SAFETY: `value` is a local `MaybeUninit<T>`, valid for writes of `size_of::<T>()` bytes,
  // which is the size of `T::LAYOUT` (`Pun`, section Safety). This is what `write` requires.
  unsafe { write(&T::LAYOUT, value.as_mut_ptr().cast()) };
  value
}

/// Writes the least value of `layout` at `ptr`, and leaves its padding as it is.
///
/// # Panics
///
/// Panics if the value holds a slice or a pattern.
///
/// # Safety
///
/// `ptr` must be valid for writes of the size of `layout`.
const unsafe fn write(layout: &Layout, ptr: *mut u8) {
  // SAFETY: `ptr` is valid for writes of `layout.size` bytes, by contract on the caller. Every
  // write is within them, as the layout tells:
  // - A scalar is `spec.size` bytes, the size of the layout, as `store` requires.
  // - An array is `len` elements of `elem.size` bytes. `write` of the first is within it. Each
  //   copy reads `count * elem.size` bytes from `ptr`, within the `done` elements written, since
  //   `count <= done`, and writes as many from element `done`, within the `len` elements, since
  //   `count <= len - done`. The two regions do not overlap, since the first ends before element
  //   `done` and the second starts there. Both are of `u8`s, aligned at any address. These are
  //   the requirements of `copy_nonoverlapping`, which copies bytes whether they are initialized
  //   or not.
  // - A field of a struct is within the size of the struct, which `Layout::structure` asserts,
  //   so `add` stays within the value, and `write` of the field is within it.
  // - The tag and the variants of an enum, or the fields of a union, are within its size:
  //   `Layout::enumeration` asserts it of an enum, and `Layout::union` of a union, each of whose
  //   variants has the size of the union and holds one field at 0 within it. The layout of a type
  //   without values (`Layout::uninhabited`) has a tag of size 0 and no variant. So `store` of the
  //   tag and `write` of the variant are within the value.
  unsafe {
    match layout.kind {
      Kind::Scalar(spec) => match spec.valid {
        Valid::Uninit => {}
        Valid::Any => store(ptr, spec.size, spec.endian, 0),
        Valid::In(ranges) => store(ptr, spec.size, spec.endian, ranges[0].0),
      },
      Kind::Array(elem, len) => {
        if len == 0 || elem.size == 0 {
          return;
        }
        write(elem, ptr);
        // Each copy doubles the elements written, so there is no step per element.
        let mut done = 1;
        while done < len {
          let count = if done < len - done { done } else { len - done };
          core::ptr::copy_nonoverlapping(ptr, ptr.add(done * elem.size), count * elem.size);
          done += count;
        }
      }
      Kind::Struct(fields, _) => {
        let mut i = 0;
        while i < fields.len() {
          write(fields[i].layout, ptr.add(fields[i].offset));
          i += 1;
        }
      }
      Kind::Enum(layout) => {
        let mut i = 0;
        while !layout.variants[i].is_present() {
          i += 1;
        }
        let (variant, tag) = (&layout.variants[i], &layout.tag);
        if !variant.holds_tag
          && let Kind::Scalar(spec) = tag.layout.kind
        {
          store(ptr.add(tag.offset), spec.size, spec.endian, variant.tags().get(0).0);
        }
        // The variant that holds a niche: its fields are a value of it.
        write(variant.layout, ptr);
      }
      Kind::Slice(_) | Kind::Pattern(_) => panic!("a field of an enum is sized"),
    }
  }
}

/// Writes `value` as `size` bytes at `ptr`, in `endian` byte order, with 0 in the bytes past the 16
/// of a `u128`.
///
/// # Safety
///
/// `ptr` must be valid for writes of `size` bytes.
const unsafe fn store(ptr: *mut u8, size: usize, endian: Endian, value: u128) {
  let mut i = 0;
  while i < size {
    let digit = if endian.is_little() { i } else { size - 1 - i };
    // SAFETY: `i < size`, and `ptr` is valid for writes of `size` bytes, by contract on the
    // caller. So `add(i)` stays within them [1], and the byte there is valid for writes. A `u8` is
    // aligned at any address [2].
    //
    // [1] Per https://doc.rust-lang.org/1.99.0/core/primitive.pointer.html#method.add:
    //
    //     If the computed offset is non-zero, then `self` must be derived from a pointer to some
    //     allocation, and the entire memory range between `self` and `result` (i.e.,
    //     `self.addr()..result`) must be in bounds of that allocation.
    //
    // [2] Per https://doc.rust-lang.org/1.99.0/core/ptr/fn.write.html#safety:
    //
    //     - `dst` must be valid for writes or `T` must be a ZST.
    //     - `dst` must be properly aligned.
    unsafe { ptr.add(i).write(if digit < 16 { (value >> (8 * digit)) as u8 } else { 0 }) };
    i += 1;
  }
}

/// Returns the index of the variant of the `E` at `ptr`, which const evaluation reads from the tag
/// alone, or fails the build if the tag is not that of a variant with values.
///
/// # Panics
///
/// Panics if `mem::Discriminant<E>` is not the size of an `isize`.
///
/// # Safety
///
/// The caller must ensure that:
///
/// - `ptr` is not null, is aligned for `E`, and is valid for reads of `size_of::<E>()` bytes.
/// - Unless the call is evaluated at compile time, `ptr` points to a valid `E`.
const unsafe fn variant<E>(ptr: *const E) -> usize {
  // SAFETY: The reference made from `ptr` must meet the requirements of a reference [1]:
  // - It is not null and aligned for `E`, by contract on the caller.
  // - It is not dangling, because `ptr` is valid for reads of an `E`, by contract on the caller.
  // - It points to a valid `E` at run time, by contract on the caller. At compile time, this is not
  //   established: the bytes at `ptr` may be no `E`, which is valid only if its tag is the tag of a
  //   variant and the fields of that variant are valid [2]. The call then relies on two behaviors
  //   of `rustc` that the Rust Reference does not promise, and that `docs/soundness.md`
  //   discloses ("Errors of const evaluation" and "The variant read from the tag"). `rustc` reports
  //   an error if the tag is uninitialized or not the tag of a variant that has values, and
  //   otherwise reads the variant from the tag alone, without reading the fields.
  //
  // [1] Per https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.reference-box:
  //
  //     A reference or `Box<T>` must be aligned and non-null, it cannot be dangling, and it must
  //     point to a valid value
  //
  // [2] Per https://doc.rust-lang.org/1.99.0/reference/behavior-considered-undefined.html#r-undefined.validity.enum:
  //
  //     An enum must have a valid discriminant, and all fields of the variant indicated by that
  //     discriminant must be valid at their respective type.
  let discriminant = mem::discriminant(unsafe { &*ptr });
  // "The discriminant is the index", above: an `isize` that is the index of the variant. Its size
  // is asserted here, and its value is checked on every sample.
  assert!(
    size_of::<mem::Discriminant<E>>() == size_of::<isize>(),
    "the discriminant of an enum of the `Rust` representation is not an `isize`"
  );
  // SAFETY: `read_unaligned` requires the pointer to be valid for reads, and to point to an
  // initialized `isize`, at any alignment. `discriminant` is a local of the size of an `isize`,
  // which is asserted above, so it is valid for reads. The initialization of its bytes is what
  // `rustc` makes of a `Discriminant<E>`, which holds an `isize` (`discover`, module
  // documentation). Rust does not document it, and the assertion checks only the size. In const
  // evaluation, where `discover` runs, `rustc` reports a read of an uninitialized byte as an
  // error.
  let index = unsafe { core::ptr::from_ref(&discriminant).cast::<isize>().read_unaligned() };
  index.cast_unsigned()
}

/// A copy of a sample, to experiment on.
struct Buf<E>(MaybeUninit<E>);

impl<E> Buf<E> {
  /// Returns a copy of the bytes of `sample`, initialized or not.
  const fn of(sample: &MaybeUninit<E>) -> Self {
    let mut copy = MaybeUninit::<E>::uninit();
    // SAFETY: This satisfies the safety contract of `copy_nonoverlapping`. `sample` is a
    // reference to a `MaybeUninit<E>`, valid for reads of an `E` and aligned. `copy` is a local
    // `MaybeUninit<E>`, valid for writes of an `E` and aligned, which `sample` cannot overlap.
    // The copy is of bytes, initialized or not.
    unsafe { core::ptr::copy_nonoverlapping(sample.as_ptr(), copy.as_mut_ptr(), 1) };
    Self(copy)
  }

  /// Copies the `len` bytes at `offset` of `from`, initialized or not, over the same bytes.
  ///
  /// # Panics
  ///
  /// Panics if the bytes are not within an `E`.
  const fn transplant(&mut self, from: &MaybeUninit<E>, offset: usize, len: usize) {
    assert!(offset + len <= size_of::<E>());
    // SAFETY: This satisfies the safety contract of `copy_nonoverlapping`. `offset + len` is at
    // most the size of an `E`, which is asserted above, so both `add(offset)` stay within their
    // `E`, and the `len` bytes from there are valid for reads in `from` and for writes in
    // `self`. A `u8` is aligned at any address. `self` is an exclusive borrow and `from` a shared
    // one, so the two do not overlap.
    unsafe {
      core::ptr::copy_nonoverlapping(
        from.as_ptr().cast::<u8>().add(offset),
        self.0.as_mut_ptr().cast::<u8>().add(offset),
        len,
      );
    }
  }

  /// Writes `byte` over the `len` bytes at `offset`.
  ///
  /// # Panics
  ///
  /// Panics if the bytes are not within an `E`.
  const fn fill(&mut self, offset: usize, len: usize, byte: u8) {
    assert!(offset + len <= size_of::<E>());
    // SAFETY: `offset + len` is at most the size of an `E`, which is asserted above. So
    // `add(offset)` stays within `self` [1], and the `len` bytes from there are valid for writes.
    // A `u8` is aligned at any address [2].
    //
    // [1] Per https://doc.rust-lang.org/1.99.0/core/primitive.pointer.html#method.add:
    //
    //     If the computed offset is non-zero, then `self` must be derived from a pointer to some
    //     allocation, and the entire memory range between `self` and `result` (i.e.,
    //     `self.addr()..result`) must be in bounds of that allocation.
    //
    // [2] Per https://doc.rust-lang.org/1.99.0/core/ptr/fn.write_bytes.html#safety:
    //
    //     - `dst` must be valid for writes of `count * size_of::<T>()` bytes.
    //     - `dst` must be properly aligned.
    unsafe { core::ptr::write_bytes(self.0.as_mut_ptr().cast::<u8>().add(offset), byte, len) };
  }

  /// Returns the index of the variant of the value.
  ///
  /// # Safety
  ///
  /// The call must be evaluated at compile time, in a `const` item or block, since the tag may
  /// be uninitialized or not that of a variant, which is undefined behavior at run time.
  const unsafe fn variant(&self) -> usize {
    // SAFETY: `as_ptr` of the `MaybeUninit<E>` of the buffer is not null, is aligned for `E`, and
    // is valid for reads of one, since it is made from a reference to the buffer. This call is
    // evaluated at compile time, by contract on the caller, so the bytes of the buffer need not
    // be a valid `E`. These are the requirements of `variant`.
    unsafe { variant(self.0.as_ptr()) }
  }
}

/// What the experiments find of the layout of an enum with `V` variants.
#[doc(hidden)]
#[derive(Copy, Clone, Debug)]
pub struct Desc<const V: usize> {
  /// The offset and the size of the tag, or `(0, 0)` if there is none.
  tag: (usize, usize),
  /// The variant that holds the tag in a niche, or `V` if none does.
  dataful: usize,
  /// Whether each variant has values.
  inhabited: [bool; V],
  /// The tag of each variant that has values, but the dataful one, as a range of one value.
  tags: [(u128, u128); V],
  /// The tags of the dataful variant, every value but the tags of the others, and their number.
  dataful_tags: ([(u128, u128); V], usize),
  /// The values of the niche scalar, if known as a tag is read: the tags of the dataful variant,
  /// more exactly than `dataful_tags`.
  dataful_known: Option<&'static [(u128, u128)]>,
  /// The valid values of the tag, sorted, and their number.
  valid: ([(u128, u128); V], usize),
}

impl<const V: usize> Desc<V> {
  /// Returns a description in which no variant has values, from which the experiments start.
  #[must_use]
  pub const fn none() -> Self {
    Self {
      tag: (0, 0),
      dataful: V,
      inhabited: [false; V],
      tags: [(0, 0); V],
      dataful_tags: ([(0, 0); V], 0),
      dataful_known: None,
      valid: ([(0, 0); V], 0),
    }
  }

  /// Returns the offset of the tag.
  #[must_use]
  pub const fn tag_offset(&self) -> usize {
    self.tag.0
  }

  /// Returns the size of the tag, 0 if there is none.
  pub(crate) const fn tag_size(&self) -> usize {
    self.tag.1
  }

  /// Returns the tag of the `variant`th variant, if it has values and does not hold the tag.
  pub(crate) const fn tag_of(&self, variant: usize) -> u128 {
    self.tags[variant].0
  }

  /// Returns whether the `variant`th variant holds the tag in a niche.
  #[must_use]
  pub const fn holds_tag(&self, variant: usize) -> bool {
    variant == self.dataful
  }

  /// Returns whether the `variant`th variant has values.
  ///
  /// # Panics
  ///
  /// Panics if `variant` is not less than `V`.
  #[must_use]
  pub const fn inhabited(&self, variant: usize) -> bool {
    self.inhabited[variant]
  }

  /// Returns the tags of the `variant`th variant, sorted, or none if it has no value.
  ///
  /// # Panics
  ///
  /// Panics if `variant` is not less than `V`.
  #[must_use]
  pub const fn variant_ranges(&'static self, variant: usize) -> &'static [(u128, u128)] {
    if !self.inhabited[variant] {
      &[]
    } else if variant == self.dataful {
      match self.dataful_known {
        Some(ranges) => ranges,
        None => self.dataful_tags.0.split_at(self.dataful_tags.1).0,
      }
    } else {
      self.tags.split_at(variant).1.split_at(1).0
    }
  }

  /// Returns the layout of the tag: a scalar of native byte order whose valid values are the tags.
  #[must_use]
  pub const fn tag(&'static self) -> Layout {
    let (size, ranges) = (self.tag.1, self.valid.0.split_at(self.valid.1).0);
    let full = ranges.len() == 1 && ranges[0].0 == 0 && ranges[0].1 == max_value(size);
    let spec = if size == 0 || ranges.is_empty() || full {
      Spec::of_size(size)
    } else {
      Spec::of_size(size).with_ranges(ranges)
    };
    Layout::tag(spec.not_a_number())
  }
}

/// Returns whether a field of `fields` covers a byte of `offset..offset + len`.
const fn covers(fields: &[Field], offset: usize, len: usize) -> bool {
  let mut i = 0;
  while i < fields.len() {
    let field = &fields[i];
    if field.layout.size > 0
      && field.offset < offset + len
      && offset < field.offset + field.layout.size
    {
      return true;
    }
    i += 1;
  }
  false
}

/// Writes `byte` over the bytes of `buf` that no field of `fields` covers, but `skip..skip + len`,
/// in one write for each gap.
const fn fill_gaps<E>(buf: &mut Buf<E>, fields: &[Field], skip: usize, len: usize, byte: u8) {
  let (size, mut pos) = (size_of::<E>(), 0);
  while pos < size {
    // The field that `pos` is in, else the first one after it.
    let (mut next, mut i, mut inside) = (size, 0, false);
    while i < fields.len() {
      let field = &fields[i];
      let end = field.offset + field.layout.size;
      if field.layout.size > 0 && field.offset <= pos && pos < end {
        (pos, inside) = (end, true);
        break;
      }
      if field.layout.size > 0 && field.offset > pos && field.offset < next {
        next = field.offset;
      }
      i += 1;
    }
    if inside {
      continue;
    }
    // The gap `pos..next`, but the bytes skipped.
    let (stop, resume) = (skip, skip + len);
    if next <= stop || pos >= resume || len == 0 {
      buf.fill(pos, next - pos, byte);
    } else {
      if pos < stop {
        buf.fill(pos, stop - pos, byte);
      }
      if next > resume {
        buf.fill(resume, next - resume, byte);
      }
    }
    pos = next;
  }
}

/// Returns whether nothing but `offset..offset + len` tells the variant `v`: its gaps outside these
/// bytes, filled with zeros and then with ones, leave it `v`. A byte that tells `v` has a single
/// value in `v`, which one of the two fills changes.
///
/// # Safety
///
/// The call must be evaluated at compile time, in a `const` item or block, since a fill may make
/// the tag invalid, which is undefined behavior at run time.
const unsafe fn decided_by<E>(
  sample: &MaybeUninit<E>,
  fields: &[Field],
  v: usize,
  offset: usize,
  len: usize,
) -> bool {
  let (mut zeros, mut ones) = (Buf::of(sample), Buf::of(sample));
  fill_gaps(&mut zeros, fields, offset, len, 0);
  fill_gaps(&mut ones, fields, offset, len, 0xff);
  // SAFETY: `decided_by` is evaluated at compile time, by contract on the caller, so these calls
  // are too.
  unsafe { zeros.variant() == v && ones.variant() == v }
}

/// Returns the integer of `len` bytes at `offset` of `sample`, in native byte order. A byte that
/// is not initialized fails the build, so a byte read outside the fields of the sample's variant is
/// a byte of the tag.
///
/// # Panics
///
/// Panics if the bytes are not within an `E`, or if `len` is more than 16.
///
/// # Safety
///
/// The call must be evaluated at compile time, in a `const` item or block, since the bytes may be
/// uninitialized, which is undefined behavior at run time.
const unsafe fn read<E>(sample: &MaybeUninit<E>, offset: usize, len: usize) -> u128 {
  assert!(offset + len <= size_of::<E>() && len <= 16);
  // SAFETY: `offset + len` is at most the size of an `E`, and `len` at most 16, which is asserted
  // above. So `add(offset)` stays within `sample`, and the `len` bytes from there are valid for
  // reads. `load` also requires them to be initialized, which is not established. By contract on
  // the caller, the call is evaluated at compile time, where `rustc` reports an error instead of
  // reading an uninitialized byte. No documentation promises this behavior, which
  // `docs/soundness.md` discloses ("Errors of const evaluation").
  unsafe { load(sample.as_ptr().cast::<u8>().add(offset), len, Endian::NATIVE) }
}

/// Returns the alignment of the unsigned integer of `size` bytes on the target, or 0 if there is
/// no such integer.
pub const fn int_align(size: usize) -> usize {
  match size {
    1 => align_of::<u8>(),
    2 => align_of::<u16>(),
    4 => align_of::<u32>(),
    8 => align_of::<u64>(),
    16 => align_of::<u128>(),
    _ => 0,
  }
}

/// Returns the size of the direct tag that `rustc` gives an enum whose last variant with values is
/// the `last`th: `start` if an integer of that size has that alignment, and otherwise, or if it is
/// larger, the size of the least integer that holds `last`. `start` is the least alignment of the
/// fields, or the offset of the first one after the tag, which gives the same size.
pub const fn tag_width(start: usize, last: usize) -> usize {
  let narrowest = if last < 0x100 {
    1
  } else if (last as u128) < 0x1_0000 {
    2
  } else {
    4
  };
  if start > narrowest && int_align(start) == start { start } else { narrowest }
}

/// Returns the layout of the enum `E` from `samples[v]`, a sample of its `v`th variant or anything
/// if that variant has no value, and `fields[v]`, its fields as observed on that sample.
///
/// # Panics
///
/// Panics, with the reason, if the layout is not of a shape that `rustc` gives, or if a sample is
/// not its own variant.
///
/// # Safety
///
/// The call must be evaluated at compile time, in a `const` item or block, since the experiments
/// read bytes that may be uninitialized and the variants of values whose tags may be invalid, which
/// is undefined behavior at run time.
pub const unsafe fn discover<E, const V: usize>(
  samples: &[MaybeUninit<E>; V],
  fields: &[&[Field]; V],
) -> Desc<V> {
  let (size, mut desc) = (size_of::<E>(), Desc::none());
  // Find which variants have values and where their fields are, and check that each sample is its
  // own variant ("The discriminant is the index", above).
  let (mut count, mut first, mut last) = (0, V, 0);
  let (mut sized, mut start, mut v) = (false, size, 0);
  while v < V {
    let (these, mut i) = (fields[v], 0);
    let mut inhabited = true;
    while i < these.len() {
      let field = &these[i];
      inhabited &= field.layout.is_inhabited();
      i += 1;
    }
    if inhabited {
      // SAFETY: `as_ptr` of a `MaybeUninit<E>` in a slice is not null, is aligned for `E`, and is
      // valid for reads of one. By contract on the caller of `discover`, this call is evaluated
      // at compile time, so the sample need not be a valid `E`. These are the requirements of
      // `variant`.
      assert!(unsafe { variant(samples[v].as_ptr()) } == v, "the discriminant is not the index");
      let mut i = 0;
      while i < these.len() {
        let field = &these[i];
        assert!(field.offset + field.layout.size <= size, "a field is out of the enum");
        assert!(!covers(these.split_at(i).0, field.offset, field.layout.size), "fields overlap");
        // As `rustc` does, all fields count but those of size 0 and alignment 1.
        if (field.layout.size > 0 || field.layout.align > 1) && field.offset < start {
          start = field.offset;
        }
        i += 1;
      }
      desc.inhabited[v] = true;
      if first == V {
        first = v;
      }
      last = v;
      count += 1;
    } else {
      // A variant without values that `rustc` lays out all the same: one with a field that has
      // a size.
      let (mut i, mut exists) = (0, true);
      while i < these.len() {
        sized |= these[i].layout.size > 0;
        exists &= these[i].layout.may_exist();
        i += 1;
      }
      assert!(
        !exists,
        "a variant holds a union none of whose fields has values: a value of it may exist, but it \
         has no sample to find its tag: unsupported layout"
      );
    }
    v += 1;
  }
  if count == 0 {
    // No value: no tag, no variant.
    return desc;
  }
  if count == 1 && (!sized || start == 0) {
    // One variant has values, and either no other variant is laid out, so the enum is a struct, or
    // its fields start at 0, where a direct tag would be. The enum is then a struct, or a niche in
    // its fields all of whose valid values are this variant. Either way, its fields alone tell it,
    // which is checked.
    let these = fields[first];
    assert!(
      // SAFETY: `discover` is evaluated at compile time, by contract on the caller, so this call
      // is too.
      unsafe { decided_by(&samples[first], these, first, 0, 0) },
      "the only variant that has values is told by bytes that are not its fields"
    );
    desc.tags[first] = (0, 0);
    desc.valid = ([(0, 0); V], 1);
    return desc;
  }
  if start > 0 {
    // A direct tag is before the fields of every variant. If the tag of `rustc` is narrower than
    // `width`, the bytes after it are padding, uninitialized, and fail the build ("Const evaluation
    // fails on what is not a value" and "A fresh value has uninitialized padding", above). If it is
    // wider, its other bytes tell a variant from the others too, which `try_tag` refuses.
    let width = tag_width(start, last);
    // SAFETY: `discover` is evaluated at compile time, by contract on the caller, so this call is
    // too.
    unsafe { try_tag(&mut desc, samples, fields, (0, width, None), V) };
    assert!(desc.tag.1 > 0, "the tag of the enum does not tell its variants: unsupported layout");
    return desc;
  }
  // A niche is in the fields of one variant, and not covered by the fields of any other. `rustc`
  // puts it in the largest variant, so its scalars are tried first. The order only changes the
  // cost.
  let (mut largest, mut most, mut v) = (first, 0, 0);
  while v < V {
    if desc.inhabited[v] {
      let (these, mut bytes, mut i) = (fields[v], 0, 0);
      while i < these.len() {
        bytes += these[i].layout.size;
        i += 1;
      }
      if bytes > most {
        (largest, most) = (v, bytes);
      }
    }
    v += 1;
  }
  let mut round = 0;
  while round <= V {
    let d = if round == 0 { largest } else { round - 1 };
    round += 1;
    if !desc.inhabited[d] || (round > 1 && d == largest) {
      continue;
    }
    let (these, mut i) = (fields[d], 0);
    while i < these.len() {
      let field = (these[i].layout, these[i].offset);
      // SAFETY: `discover` is evaluated at compile time, by contract on the caller, so this call is
      // too.
      if unsafe { try_niches(&mut desc, samples, fields, field, d) } {
        return desc;
      }
      i += 1;
    }
  }
  panic!("no tag found in the enum: unsupported layout")
}

/// Returns whether the bytes `offset..offset + len` of `window` are the tag, and fills `desc` if
/// they are: a niche in the fields of `dataful`, or a direct tag if `dataful` is `V`, with the
/// values of the niche scalar, if known, as the last element of `window`. The bytes are the tag if
/// all of the following hold:
///
/// - Moved from the sample of each variant into that of one other variant, they make it that
///   variant. This does not fail the build, since a byte of a niche moves where it is in no field.
/// - Nothing else tells a variant from the others ([`decided_by`]).
/// - Each variant but `dataful` has one value there, all of whose bytes are initialized ([A fresh
///   value has uninitialized padding](crate::discover#a-fresh-value-has-uninitialized-padding)).
///
/// # Panics
///
/// Panics if no variant with values is not `dataful`, if two variants have the same tag, or if a
/// tag is a valid value of the niche scalar.
///
/// # Safety
///
/// The requirements of [`discover`].
const unsafe fn try_tag<E, const V: usize>(
  desc: &mut Desc<V>,
  samples: &[MaybeUninit<E>; V],
  fields: &[&[Field]; V],
  window: (usize, usize, Option<&'static [(u128, u128)]>),
  dataful: usize,
) -> bool {
  let (offset, len, known) = window;
  // A variant that has values and is not the dataful one. The tag is not one of its fields.
  let mut base = 0;
  while base < V && (!desc.inhabited[base] || base == dataful) {
    base += 1;
  }
  assert!(base < V, "no variant without the tag");
  let mut r = 0;
  while r < V {
    if desc.inhabited[r] && r != base {
      let mut buf = Buf::of(&samples[base]);
      buf.transplant(&samples[r], offset, len);
      // SAFETY: `try_tag` is evaluated at compile time, by contract on the caller, so this call
      // is too.
      if unsafe { buf.variant() } != r {
        return false;
      }
    }
    r += 1;
  }
  // Nothing else tells the variants that have one tag from the others.
  let mut v = 0;
  while v < V {
    if desc.inhabited[v] && v != dataful {
      if covers(fields[v], offset, len) {
        return false;
      }
      // SAFETY: `try_tag` is evaluated at compile time, by contract on the caller, so this call
      // is too.
      if !unsafe { decided_by(&samples[v], fields[v], v, offset, len) } {
        return false;
      }
    }
    v += 1;
  }
  // Nothing outside its fields tells the dataful variant either: its gaps, filled with zeros and
  // then with ones, leave it that variant. "One scalar tells the variant", above, says that a niche
  // is told by its scalar alone, so a layout in which another place takes part, such as an encoding
  // in two levels, is refused here.
  //
  // SAFETY: `try_tag` is evaluated at compile time, by contract on the caller, so this call is
  // too, as `decided_by` requires.
  if dataful < V && !unsafe { decided_by(&samples[dataful], fields[dataful], dataful, 0, 0) } {
    return false;
  }
  // Their tags are initialized, so they are bytes of the tag ("A fresh value has uninitialized
  // padding", above), and they must differ.
  let (mut values, mut single, mut v) = ([0; V], [false; V], 0);
  while v < V {
    if desc.inhabited[v] && v != dataful {
      // SAFETY: `try_tag` is evaluated at compile time, by contract on the caller, so this call
      // is too.
      let value = unsafe { read(&samples[v], offset, len) };
      let mut u = 0;
      while u < v {
        assert!(!single[u] || values[u] != value, "two variants have the same tag");
        u += 1;
      }
      (values[v], single[v], desc.tags[v]) = (value, true, (value, value));
    }
    v += 1;
  }
  // The variants without a single tag take that of `base`, which merges with it.
  let mut v = 0;
  while v < V {
    if !single[v] {
      values[v] = values[base];
    }
    v += 1;
  }
  let (singles, n) = crate::layout::Spec::sorted_ranges(values);
  if dataful == V {
    let mut i = 0;
    while i < n {
      desc.valid.0[i] = singles[i];
      i += 1;
    }
    desc.valid.1 = n;
  } else {
    // The dataful variant takes every other value of the scalar. Its field rejects those that are
    // not valid for it.
    let (max, mut next, mut i, mut out) = (max_value(len), 0u128, 0, 0);
    let mut done = false;
    while i < n && !done {
      let (lo, hi) = singles[i];
      if lo > next {
        desc.dataful_tags.0[out] = (next, lo - 1);
        out += 1;
      }
      if hi == max {
        done = true;
      } else {
        next = hi + 1;
      }
      i += 1;
    }
    if !done {
      desc.dataful_tags.0[out] = (next, max);
      out += 1;
    }
    desc.dataful_tags.1 = out;
    // The tags of the other variants must not be values of the scalar.
    if let Some(ranges) = known {
      let mut v = 0;
      while v < V {
        assert!(
          !single[v] || !crate::layout::contains(ranges, values[v]),
          "the tag of a variant is a value of the scalar that holds it: unsupported layout"
        );
        v += 1;
      }
      desc.dataful_known = Some(ranges);
    }
    desc.valid = ([(0, 0); V], 1);
    desc.valid.0[0] = (0, max);
  }
  (desc.tag, desc.dataful) = ((offset, len), dataful);
  true
}

/// Looks for the tag in the scalars of `layout`, at `base` in the fields of the variant `dataful`,
/// where a niche may be. Returns whether one of them holds it, and fills `desc` if so ([`try_tag`]).
///
/// A niche is in a scalar that its type restricts, or in the tag of an enum. `valid(..)` makes none,
/// since safe code can break it: a field that it restricts counts with the values that its type
/// guarantees ([`Spec::known`](crate::layout::Spec)). A scalar that shares a byte with a field of
/// another variant that has values holds no niche.
///
/// # Safety
///
/// The requirements of [`discover`].
const unsafe fn try_niches<E, const V: usize>(
  desc: &mut Desc<V>,
  samples: &[MaybeUninit<E>; V],
  fields: &[&[Field]; V],
  (layout, base): (&'static Layout, usize),
  dataful: usize,
) -> bool {
  let (offset, spec) = match layout.kind {
    Kind::Scalar(spec) => match spec.known {
      Valid::In(_) => (base, spec),
      _ => return false,
    },
    // `rustc` takes the niche of the first element.
    Kind::Array(elem, len) => {
      // SAFETY: `try_niches` is evaluated at compile time, by contract on the caller, so this call
      // is too.
      return len > 0 && unsafe { try_niches(desc, samples, fields, (elem, base), dataful) };
    }
    Kind::Struct(these, _) => {
      let mut i = 0;
      while i < these.len() {
        let field = (these[i].layout, base + these[i].offset);
        // SAFETY: `try_niches` is evaluated at compile time, by contract on the caller, so this
        // call is too.
        if unsafe { try_niches(desc, samples, fields, field, dataful) } {
          return true;
        }
        i += 1;
      }
      return false;
    }
    Kind::Enum(inner) => {
      let Kind::Scalar(tag) = inner.tag.layout.kind else { return false };
      if tag.size == 0 && !inner.union {
        // No tag: the one variant that has values, if there is one, is the enum.
        let mut v = 0;
        while v < inner.variants.len() {
          if inner.variants[v].is_present() {
            let variant = (inner.variants[v].layout, base);
            // SAFETY: `try_niches` is evaluated at compile time, by contract on the caller, so this
            // call is too.
            return unsafe { try_niches(desc, samples, fields, variant, dataful) };
          }
          v += 1;
        }
      }
      (base + inner.tag.offset, tag)
    }
    Kind::Slice(_) | Kind::Pattern(_) => return false,
  };
  if spec.size == 0 || spec.size > 16 {
    return false;
  }
  let mut v = 0;
  while v < V {
    if v != dataful && desc.inhabited[v] && covers(fields[v], offset, spec.size) {
      return false;
    }
    v += 1;
  }
  // The values are known as the tag is read, in the byte order of the target.
  let known = match spec.known {
    Valid::In(ranges) if spec.size == 1 || spec.endian.equals(Endian::NATIVE) => Some(ranges),
    _ => None,
  };
  // SAFETY: `try_niches` is evaluated at compile time, by contract on the caller, so this call is
  // too.
  unsafe { try_tag(desc, samples, fields, (offset, spec.size, known), dataful) }
}
