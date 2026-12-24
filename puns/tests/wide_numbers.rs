//! Numbers that would be valid if they were cut to the width of a narrow `usize`, on each target that
//! the tests run on: `usize` has 32 bits on one of them.

#[path = "support/wide_numbers.rs"]
mod wide_numbers;

#[test]
fn an_offset_is_not_cut() {
  wide_numbers::offsets_are_not_cut();
}

#[test]
fn a_length_is_not_cut() {
  wide_numbers::lengths_are_not_cut();
}

#[test]
fn a_number_of_a_rule_is_not_cut() {
  wide_numbers::numbers_of_rules_are_not_cut();
}
