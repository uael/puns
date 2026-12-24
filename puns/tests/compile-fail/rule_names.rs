//! What a rule cannot name is said to be so, not "not found".
use puns::num::u16be;

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(crc16(0, 4) == check))]
struct UnknownFunction {
  check: u16be,
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(magic[0] == 0x7f))]
struct Element {
  magic: [u8; 4],
}

#[derive(puns::Pun, Clone, Copy)]
#[repr(C)]
struct Header {
  length: u8,
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(size = header.length)]
struct FieldOfField {
  header: Header,
  data: [u8],
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(a.min(b) == 1))]
struct Method {
  a: u8,
  b: u8,
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(be(0) == 1))]
struct Arity {
  a: u8,
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(size = 2 + length.get())]
struct Get {
  length: u16be,
  data: [u8],
}

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(matches!(kind, 1..=3)))]
struct Macro {
  kind: u8,
}

const STRICT: bool = true;

#[derive(puns::Pun)]
#[repr(C)]
#[pun(assert(kind == 1 || STRICT))]
struct Constant {
  kind: u8,
}

fn main() {}
