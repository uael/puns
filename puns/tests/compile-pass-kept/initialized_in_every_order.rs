//! A source holds initialized bytes if it does in every order of the fields of its parts, where a
//! part is an enum with fields, and where a rule reads bytes by their offsets.
use puns::Pun;

#[derive(Pun)]
#[repr(u8)]
enum Event {
  Key(u8),
  Focus(bool),
}

#[derive(Pun)]
struct Entry {
  count: u8,
  event: Event,
}

#[derive(Pun)]
#[repr(C)]
#[pun(assert(be(0, 1) < 8))]
struct Packet {
  kind: u8,
  pair: (u8, bool),
}

#[derive(Pun)]
#[repr(C)]
#[pun(assert(be(0, 1) < 8))]
struct Stream {
  kind: u8,
  pair: (u8, bool),
  rest: [u8],
}

fn bytes(stream: &Stream) -> &[u8] {
  puns::as_bytes(stream)
}

fn main() {
  for (event, last) in [(Event::Key(7), 7), (Event::Focus(true), 1)] {
    let entry = Entry { count: 9, event };
    let bytes = puns::as_bytes(&entry);
    assert!(bytes.len() == 3 && bytes.contains(&9) && bytes.contains(&last));
  }
  assert_eq!(puns::as_bytes(&Packet { kind: 1, pair: (2, true) })[0], 1);
  let _: fn(&Stream) -> &[u8] = bytes;
}
