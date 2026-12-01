
// A measurement, not a test of CI: the deepest byte of stack that a check of each shape changes.
#[test]
#[ignore = "a measurement, run on its own"]
fn stack_probe() {
  /// Runs `check` on a thread whose stack below this frame is first filled with a pattern, and
  /// returns how many bytes below the frame it changed.
  fn deepest(check: fn() -> Result<(), Error>) -> (usize, Result<(), Error>) {
    const PAINT: usize = 2 << 20;
    std::thread::Builder::new()
      .stack_size(8 << 20)
      .spawn(move || {
        /// An address in the frame of a call, below the frame of its caller.
        #[inline(never)]
        fn below() -> usize {
          let local = 0u8;
          core::hint::black_box(&raw const local) as usize
        }
        let local = 0u8;
        let top = core::hint::black_box(&raw const local) as usize;
        let start = below() - 256;
        for addr in start - PAINT..start {
          // SAFETY: none in the abstract machine: the stack of the thread below this frame, which
          // nothing else uses, for a measurement only.
          unsafe { core::ptr::with_exposed_provenance_mut::<u8>(addr).write_volatile(0xa5) };
        }
        let result = core::hint::black_box(check)();
        let mut addr = top - PAINT;
        // SAFETY: as above.
        while unsafe { core::ptr::with_exposed_provenance::<u8>(addr).read_volatile() } == 0xa5 {
          addr += 1;
        }
        println!("stack | floor | {}", top - start);
        (top - addr, result)
      })
      .unwrap()
      .join()
      .unwrap()
  }
  let shapes: &[(&str, fn() -> Result<(), Error>)] = &[
    ("expr balanced 3", || { let mut i = Image::new(); balanced(&mut i, 3); head::<Expr>(&i) }),
    ("expr balanced 20", || { let mut i = Image::new(); balanced(&mut i, 20); head::<Expr>(&i) }),
    ("tree balanced 3", || head::<Tree>(&balanced_trees(3))),
    ("tree balanced 20", || head::<Tree>(&balanced_trees(20))),
    ("expr left 5", || head::<Expr>(&sided(5, true))),
    ("expr left 100000", || head::<Expr>(&sided(100_000, true))),
    ("expr right 5", || head::<Expr>(&sided(5, false))),
    ("expr right 100000", || head::<Expr>(&sided(100_000, false))),
    ("trees 5", || head::<Tree>(&trees(5))),
    ("trees 100000", || head::<Tree>(&trees(100_000))),
    ("json 3", || head::<Json>(&json(3))),
    ("json 10000", || head::<Json>(&json(10_000))),
    ("three types 5", || head::<One>(&in_turn(5))),
    ("three types 100000", || head::<One>(&in_turn(100_000))),
    ("pairs 5", || head::<Pair>(&chain(5))),
    ("pairs 100000", || head::<Pair>(&chain(100_000))),
    ("nodes 7", || head::<Node>(&nodes(7))),
    ("named 11", || head::<Named>(&named(11))),
    ("outers 7", || head::<Outer>(&outers(7))),
    ("comb 100 of 2", || head::<Expr>(&comb(100, 2))),
    ("shared pairs 5", || {
      let mut image = chain(5);
      let root = image.reserve(size_of::<Lent>(), 4);
      image.aim(root, 0);
      puns::from_tail::<Lent>(image.aligned().bytes()).map(|_| ())
    }),
    ("shared pairs 100000", || {
      let mut image = chain(100_000);
      let root = image.reserve(size_of::<Lent>(), 4);
      image.aim(root, 0);
      puns::from_tail::<Lent>(image.aligned().bytes()).map(|_| ())
    }),
  ];
  for (name, check) in shapes {
    let (used, result) = deepest(*check);
    println!("stack | {name} | {used} | {result:?}");
  }
}
