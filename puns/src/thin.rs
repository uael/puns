//! What an aim leads to ([`Pointee`]): a [`Pun`] type, or a [`Thin`], whose length is stored just
//! before its value, since a pointer in bytes holds no length.
//!
//! The hidden constants of [`Pointee`] are the only description of where the value and its length
//! are. The checks ([`validate`](crate::validate)) and [`Thin::get`] both read them, so a pointee is
//! read where it was checked. Proofs compare [`Pointee::POINTEE_ID`], so two pointees of one
//! identity are laid out the same.

use core::marker::PhantomData;

use crate::{
  Pun,
  layout::{Id, Spec, UNSTABLE},
  ptr,
};

/// The seals of [`Metadata`] and [`Pointee`].
mod seal {
  pub trait Metadata {}

  impl Metadata for () {}
  impl Metadata for usize {}

  pub trait Pointee {}

  impl<T: ?Sized + crate::Pun> Pointee for T {}
  impl<T: ?Sized, M> Pointee for super::Thin<T, M> {}
}

/// The metadata of a pointer to a [`Pun`] type: `()` exactly when it is sized, else `usize`, the
/// tail length. The trait is sealed to these two, and the derive asserts this of every struct.
pub trait Metadata: Copy + seal::Metadata {
  /// What a [`Thin<T, M>`] stores before a `T` of this metadata.
  #[doc(hidden)]
  type Stored<M: Pun>: Pun;
}

impl Metadata for () {
  type Stored<M: Pun> = ();
}

impl Metadata for usize {
  type Stored<M: Pun> = M;
}

/// The pointee of an aim: a [`Pun`] type, or a [`Thin<T, M>`]. Its read returns a `&Self::Value`.
///
/// The trait is sealed to these, and `Thin` is not a `Pun` type.
///
/// # Examples
///
/// ```
/// use puns::{Pointee, Thin};
///
/// // A `Thin` of a slice stores its length before its elements, and one of a sized type nothing.
/// fn stored<P: ?Sized + Pointee>() -> usize {
///   size_of::<P::Prefix>()
/// }
///
/// let sizes = (stored::<Thin<[u8], u16>>(), stored::<Thin<u32, u16>>(), stored::<u32>());
/// assert_eq!(sizes, (2, 0, 0));
/// ```
pub trait Pointee: seal::Pointee {
  /// What a check checks and a read returns.
  type Value: ?Sized + Pun;
  /// What is stored before the value and checked with it: the `M` of a `Thin<T, M>` of an unsized
  /// `T`, and `()` otherwise.
  type Prefix: Pun;
  /// The identity that proofs compare.
  #[doc(hidden)]
  const POINTEE_ID: Id;
  /// The size of the value, without its tail.
  #[doc(hidden)]
  const POINTEE_SIZE: usize;
  /// The alignment of the value and of its prefix.
  #[doc(hidden)]
  const POINTEE_ALIGN: usize;
  /// The offset of the value from where a pointer to it points.
  #[doc(hidden)]
  const VALUE_AT: usize;
  /// The length of the value, at the end of the prefix, if any.
  #[doc(hidden)]
  const LENGTH: Option<Spec>;
}

impl<T: ?Sized + Pun> Pointee for T {
  type Value = T;
  type Prefix = ();
  const POINTEE_ID: Id = T::ID;
  // SAFETY: `T::PROBE` is a probe of `T` (`Pun`, section Safety), as `head_size` requires.
  const POINTEE_SIZE: usize = unsafe { ptr::head_size(T::PROBE) };
  // SAFETY: As above, for `with_empty_tail`. `align_of_val_raw` is always safe to call if `T` is
  // `Sized`. Otherwise the tail of the pointer has no element, for which it is safe to call too [1].
  //
  // [1] Per https://doc.rust-lang.org/1.99.0/core/mem/fn.align_of_val_raw.html:
  //
  //     For the special case where the dynamic tail length is 0, this function
  //     is safe to call.
  const POINTEE_ALIGN: usize =
    unsafe { core::mem::align_of_val_raw(ptr::with_empty_tail(core::ptr::null(), T::PROBE)) };
  const VALUE_AT: usize = 0;
  const LENGTH: Option<Spec> = None;
}

/// The pointee of a thin pointer to a `T`: the metadata of the pointer, stored before the `T`.
///
/// For an unsized `T`, the metadata is its tail length. The pointer points at that length, an
/// integer that is read with the sign and the byte order of its type. `M` is the length or a struct
/// that ends with it, such as a capacity then a length, and is checked with the value before the
/// length is read. The value follows the length with no padding. It is aligned for `T`, for `M` and
/// to the length's size rounded up to a power of two, so that its place does not depend on the
/// length's byte order (an [`i32le`](crate::num::i32le) has an alignment of 1). Any padding is
/// before `M`. For a sized `T`, nothing is stored.
///
/// No value of type `Thin` is made: [`Thin::get`] reads its value.
///
/// # Examples
///
/// ```
/// use core::num::NonZero;
///
/// use puns::{InPlace, Pun, Thin};
///
/// /// A pointer to a text: an `i16` from its own address to an `i16` length, then the bytes.
/// #[derive(Pun)]
/// #[repr(transparent)]
/// struct Text {
///   #[pun(pointer(text: Thin<str, i16> = off as u128))]
///   off: InPlace<NonZero<i16>>,
/// }
///
/// // The pointer at 0, the length at 2, then the text.
/// let mut words = [2i16, 2, 0];
/// words[2] = i16::from_ne_bytes(*b"hi");
/// let text = puns::from_head::<Text>(puns::as_bytes(&words)).unwrap().0;
/// assert_eq!(text.text(), "hi");
/// // A negative length is not one.
/// assert!(puns::from_head::<Text>(puns::as_bytes(&[2i16, -1, 0])).is_err());
/// ```
pub struct Thin<T: ?Sized, M>(PhantomData<M>, PhantomData<T>);

impl<T: ?Sized + Pun, M: Pun> Thin<T, M> {
  /// Returns the value of the `Thin` at `at`.
  ///
  /// # Safety
  ///
  /// The caller must ensure that:
  ///
  /// - `at` points, with the provenance of its bytes, to a `Thin<T, M>`.
  /// - Its value, aligned, is valid as the referent of a `&T`, and the length stored before it, if
  ///   `T` is unsized, is its tail length.
  /// - These bytes are not written for `'a`.
  /// - If the value holds eager aims, each leads to a valid pointee, which is not written for `'a`
  ///   either ([`InPlace`](crate::InPlace#values-made-by-unsafe-code)).
  ///
  /// A pointee of an eager aim that `puns` checked meets them.
  ///
  /// # Examples
  ///
  /// ```
  /// use puns::Thin;
  ///
  /// // A length of 2, then two bytes.
  /// let words = [2u16, u16::from_ne_bytes(*b"ok")];
  /// let bytes = puns::as_bytes(&words);
  /// // SAFETY: `bytes` holds a length of 2 then two bytes of UTF-8, which are not written.
  /// let text = unsafe { Thin::<str, u16>::get(bytes.as_ptr()) };
  /// assert_eq!(text, "ok");
  /// ```
  #[inline(always)]
  #[must_use]
  pub const unsafe fn get<'a>(at: *const u8) -> &'a T {
    let value = at.wrapping_add(<Self as Pointee>::VALUE_AT);
    // SAFETY: The value of a `Thin`, aligned, is at `value`, after its length, by contract on the
    // caller, which is the length of its tail, as `own_length` requires. The pointer has the
    // provenance of its bytes, which are valid and not written for `'a`, so it can be borrowed for
    // `'a`.
    unsafe { &*ptr::from_raw_parts::<T>(value, crate::validate::own_length::<Self>(value)) }
  }
}

impl<T: ?Sized + Pun, M: Pun> Pointee for Thin<T, M> {
  type Value = T;
  type Prefix = <T::Metadata as Metadata>::Stored<M>;
  const POINTEE_ID: Id = match Self::LENGTH {
    None => T::ID,
    Some(_) => Id::new("Thin", &[T::ID, M::ID]),
  };
  const POINTEE_SIZE: usize = <T as Pointee>::POINTEE_SIZE;
  const POINTEE_ALIGN: usize = {
    let (value, prefix) = (<T as Pointee>::POINTEE_ALIGN, align_of::<Self::Prefix>());
    let length = match Self::LENGTH {
      Some(spec) => spec.size.next_power_of_two(),
      None => 1,
    };
    let align = if value > prefix { value } else { prefix };
    if align > length { align } else { length }
  };
  const VALUE_AT: usize = match Self::LENGTH {
    Some(spec) => spec.size,
    None => 0,
  };
  // What is stored is a function of the metadata of `T`, which is `()` exactly when `T` is sized,
  // as the `# Safety` of `Pun` requires: a pointer to `T` is then thin. Where the length is in `M`
  // must not depend on a layout that Rust leaves to the compiler. A sized `T` has none.
  const LENGTH: Option<Spec> = match <Self::Prefix as Pun>::LAYOUT.last_integer() {
    _ if (size_of::<T::Metadata>() == 0) != (size_of::<*const T>() == size_of::<*const u8>()) => {
      panic!("the metadata of a type (`Pun::Metadata`) is `()` exactly when the type is sized")
    }
    _ if size_of::<Self::Prefix>() == 0 => None,
    Some(spec) if UNSTABLE || M::LAYOUT.is_specified() => Some(spec),
    Some(_) => panic!(
      "the `M` of a `Thin<T, M>` ends with the length of the `T` that follows in a layout that \
       Rust leaves to the compiler.\nAdd `#[repr(C)]` to `M`, or enable the `unstable` feature of \
       `puns`"
    ),
    None => panic!(
      "the `M` of a `Thin<T, M>` is an integer, or a sized struct that ends with one, with no \
       padding after it: the length of the `T` that follows"
    ),
  };
}
