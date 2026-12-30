# Agent instructions

id_vcov is one small tool in its own repository: a crate (`id_vcov`, binary
`id_vcov`) and a flake (package, overlay, checks). It is part of a set of `id_v*`
tools kept on each other's latest releases by
[equilibrium](https://github.com/Industrial/equilibrium).

## Layout

| Path | What |
|------|------|
| `src/lcov.vlt` | Pure: reading lcov's `SF:` and `DA:` lines |
| `src/sourcemap.vlt` | Pure: reading Voltaic's `.rs.map` (versions 1 and 2) |
| `src/scan.vlt` | Pure: which lines of a generated `.rs` are `#[cfg(test)]` items |
| `src/measure.vlt` | Pure: generated counts onto `.vlt` lines, the test roots, the every-hit rule, the arithmetic and the gate |
| `src/baseline.vlt` | Pure: reading a `--format json` report back as a baseline, and the covered lines lost against it |
| `src/render.vlt` | Pure: the table, JSON and lcov |
| `src/cli.vlt` | Pure: the command line and `coverage.toml` |
| `src/ports.vlt` | The capabilities: files, stdout, stderr, the exit status |
| `src/app.vlt` | The program over the capabilities; its tests run it on in-memory ones |
| `src/live.vlt` | The real capabilities and `start`; the only file that touches the machine |
| `src/lib.rs`, `src/main.rs`, `tests/suite.rs` | `include!`s of the generated Rust, and the entry point |
| `tests/fixtures/voomkiller` | A real run: id_voomkiller's generated Rust, maps and lcov |
| `tests/fixtures/synthetic`, `tests/fixtures/scan` | Made-up cases, one each |
| `tests/golden` | The tables id_vcov prints for the fixtures |
| `tests/vlt` | Golden, property and command-line tests |
| `coverage.toml` | `min = N`, the gate's minimum. Nothing else is allowed in it |
| `nix/package.nix` | The package, from `Cargo.lock` alone (no generated Cargo.nix) |
| `devenv.nix` | The development environment; `flake.nix` never imports it |

## Commands

Run everything through devenv; nothing else is assumed on PATH.

```sh
devenv shell -- check                      # fmt, clippy -D warnings, tests, cargo package
devenv shell -- check-nix                  # alejandra, nix flake check
devenv shell -- coverage                   # cargo llvm-cov, then id_vcov check on itself
devenv test                                # check and check-nix: the CI gate, less coverage
VCOV_BLESS=1 devenv shell -- cargo test    # rewrite tests/golden; read the diff before committing
```

## Rules

- No exclusions, ever (owner decision D2): no ignore comments, no exclude list,
  no path filter. `coverage.toml` holds `min = N` and nothing else, and id_vcov
  refuses anything more. An edge without a test seam gets a capability and an
  in-memory implementation, not an exception.
- Test code does not count (owner decision D1): every `#[cfg(test)]` item, and
  every `.vlt` file whose map path (relative to its package) starts with
  `tests/`, `spec/` or `changes/` (`test_root` in `measure.vlt`; the id_vbdd
  spec and change trees were added in 0.2.0). That is the definition of test
  code, fixed in `measure.vlt`, not a setting; do not make it configurable or
  widen it into a path filter.
- `--baseline` compares line by line: a line covered in the baseline and
  counted but not covered now fails `check`. It is the "never reduce coverage"
  proof, not an exclusion, and the JSON report's `covered_lines` is its format.
- In a workspace, one map path from two packages is one row per package
  (`<pkg>/<path>`, `<pkg>` from the `build/<pkg>-<hash>/out/` of the lcov `SF:`);
  two builds of one package merge.
- A `.vlt` line is covered only when every generated line behind it ran
  (Industrial/voltaic#734: guard arms fold onto one line). Do not relax this to
  any-hit while that issue is open.
- A gate that cannot measure must not pass: a missing or unreadable file, a
  malformed lcov or map, a stale map, and an lcov that measured nothing all fail.
- `min` may only rise.
- Source is Voltaic (`.vlt`) on id_effect. Hand-written Rust only in `rust` blocks
  where a system call needs it. No hand-rolled loops, timers or retries around
  effects.
- In Voltaic, `|` rows on adjacent lines are one if/else chain. Two separate
  conditions need a blank line between them. A Rust brace inside a Voltaic string
  is an interpolation: put Rust snippets in fixture files.
- Voltaic and id_effect are pinned exactly (`=x.y.z`).
- `Cargo.lock` is committed and is what Nix builds from. Never hand-edit it.
- Commits are conventional (`feat:`, `fix:`, `chore:` …): equilibrium picks the
  next release version from them.

## Releases

A tag `vX.Y.Z` is a release. `publish.yml` checks the tag against Cargo.toml's
version, creates the GitHub Release, attaches the binary, .crate, SBOM and build
provenance, and publishes to crates.io once Trusted Publishing is configured for
the crate (the owner does the first publish). Tags are not signed. Flake consumers
pin the tag (`github:Industrial/id_vcov/vX.Y.Z`), and equilibrium moves that pin.
