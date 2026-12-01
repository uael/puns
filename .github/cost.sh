#!/bin/sh
# A measurement, removed before merge: the instructions of each function of `examples/codegen.rs`,
# and the instructions retired per check of the cases of aims of `benches/checks.rs`.
set -eu
cargo rustc -q --release -p puns --features unstable --example codegen -- --emit asm \
  -C llvm-args=-x86-asm-syntax=intel
python3 - <<'PY'
import glob, re
for path in glob.glob('target/release/examples/codegen*.s'):
    name, count = None, 0
    for line in open(path):
        s = line.strip()
        m = re.match(r'^([A-Za-z_][A-Za-z0-9_]*):$', s)
        if m and not s.startswith('.'):
            if name and count: print(f'codegen | {name} | {count}')
            name, count = m.group(1), 0
        elif s.startswith('.Lfunc_end'):
            if name: print(f'codegen | {name} | {count}')
            name = None
        elif name and s and not s.startswith(('.', '#')) and not s.endswith(':'):
            count += 1
PY
cargo bench -q -p puns --features unstable --bench checks --no-run
bin=$(ls -t target/release/deps/checks-* | grep -v '\.d$' | head -1)
for case in "aims, 1 M items (a name, 4 tags):1" "aims, a tree of 1,000 x 1,000:2" \
  "aims, a tree of 3 levels of 4:10000" "aims, a chain of 100,000:10"; do
  name=${case%:*}; n=${case##*:}
  out=$(PUNS_BENCH_RUNS=$n valgrind --tool=callgrind --callgrind-out-file=/dev/null \
    --toggle-collect='*checks*runs*' "$bin" "=$name" 2>&1 | grep 'Collected')
  echo "cost | $name | $n runs | $out"
done
