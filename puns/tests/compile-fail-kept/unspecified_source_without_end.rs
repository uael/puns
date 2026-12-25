//! A source with an unspecified layout is refused, although its tail has no end and the target
//! requires something of each element: the rule reads bytes by their offsets, so what it holds
//! depends on the order of the fields of the tuple.
use puns::Pun;

#[derive(Pun)]
#[repr(C)]
#[pun(assert(be(0, 1) < 8))]
struct Packet {
  kind: u8,
  pair: (u8, bool),
  flags: [bool],
}

#[derive(Pun)]
#[repr(C)]
struct Flags {
  header: [u8; 3],
  flags: [bool],
}

fn flags(packet: &Packet) -> &Flags {
  puns::pun_ref(packet)
}

fn main() {
  let _: fn(&Packet) -> &Flags = flags;
}
