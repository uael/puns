//! Pairs of bytes over a string: the last pair may end within a character, whose other bytes a
//! write could leave without their first.
fn main() {
  let text: &mut str = String::from("text").leak();
  let _: &mut [[u8; 2]] = puns::head_mut(text);
}
