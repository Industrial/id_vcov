# id_vcov

Line coverage of [Voltaic](https://github.com/Industrial/voltaic) source, from
llvm-cov, with a gate. Written in Voltaic on
[id_effect](https://github.com/Industrial/id_effect).

Voltaic compiles `.vlt` files to Rust in `OUT_DIR`, and writes a source map
(`<file>.rs.map`) beside each generated file. cargo-llvm-cov measures the
generated Rust. id_vcov reads its lcov and puts each measured line back on the
`.vlt` line it came from:

- test code and lines only the compiler wrote are dropped. Test code is every
  `#[cfg(test)]` item (Voltaic's `test` blocks among them) and every `.vlt` file
  under a test root: its map path, relative to its package, starts with
  `tests/` (integration tests), `spec/` (id_vbdd specs, `spec/unit/<m>.vlt`
  included in src module `<m>`) or `changes/` (id_vbdd change trees). Only the
  top of the package counts: `src/spec/a.vlt` is product code. What counts is
  the rest, in practice `src/`;
- a `.vlt` line is covered only when **every** generated line behind it ran.
  Voltaic folds a guard ladder's arms onto one line
  ([voltaic#734](https://github.com/Industrial/voltaic/issues/734)), so a line
  where only some ran is *partial*, and partial is not covered;
- in a workspace, one map path from two packages (each package's `src/lib.vlt`)
  is one row per package, named `<pkg>/<path>` after the `build/<pkg>-<hash>/out/`
  its generated file is in. Two builds of one package are one row;
- a measured file with no map beside it is hand-written Rust, and counts as it is.

Nothing can be excluded: no ignore comments, no exclude list. Dropping test code
is not an exclusion: it is what a coverage measure is not about, and there is no
setting for it.

## Use

```sh
cargo llvm-cov --locked --no-report
cargo llvm-cov report --no-default-ignore-filename-regex \
  --ignore-filename-regex '/rustc/|/\.cargo/(registry|git)/|/nix/store/' \
  --lcov --output-path target/cov.lcov
id_vcov check --lcov target/cov.lcov
```

The report step keeps `target/` (where `OUT_DIR` is), which cargo-llvm-cov's
default ignore pattern hides, and drops the toolchain and the dependencies.
llvm-cov and llvm-profdata must come from the LLVM rustc was built with
(`LLVM_COV`, `LLVM_PROFDATA`); `devenv.nix` here shows how, as a `coverage` script.

id_vcov on the id_voomkiller fixture in `tests/fixtures` (`tests/golden/voomkiller.txt`):

```text
file                                           lines  covered  partial       %  uncovered
src/daemon.vlt                                    31       31        0   100.0
src/live.vlt                                      49       35        1    71.4  111~ 124-125 127 129 132 138-139 141 143 166-167 170-171
src/policy.vlt                                    35       35        0   100.0
src/ports.vlt                                      4        3        1    75.0  27~
tests/fixtures/voomkiller/src/main.rs (rust)       3        0        0     0.0  3-5
total                                            122      104        2    85.2
~ partial: some of the generated lines of it ran, not all; not covered
```

- `report` prints; `check` also exits 1 under the minimum: `--min N`, else
  `min = N` in `./coverage.toml`, the only thing that file may hold.
- `--format json` for programs, `--format lcov` for lcov keyed by `.vlt` paths
  (CI annotations); a partial line has count 0 there.
- `--baseline FILE` holds the run to an earlier `--format json` report (each
  file's `covered_lines`): `check` also exits 1 when a line covered there is not
  covered now, and names each one as `path:line`, whatever the share. A line
  that is no longer counted (its code is gone) is not lost. A baseline that
  names none of the files measured now (another repository's) is refused, and
  so is one without `covered_lines` (written by id_vcov 0.1): exit 2.

  ```sh
  id_vcov report --lcov target/cov.lcov --format json > before.json   # on main
  id_vcov check  --lcov target/cov.lcov --baseline before.json        # on the branch
  ```
- Exit 2 when it cannot measure: a missing or malformed file, a stale map. An lcov
  that measured nothing fails `check`.

## Install

`nix run github:Industrial/id_vcov -- report --lcov target/cov.lcov`, or the
overlay (`overlays.default`) for `pkgs.id_vcov`.

## License

MIT
