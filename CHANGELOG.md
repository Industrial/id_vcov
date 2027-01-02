# Changelog

## 0.2.3 - 2027-01-02

### Fixes and other changes

- chore(deps): bump 2 dependencies to their latest releases (#15) (de9324c)

## 0.2.2 - 2027-01-01

### Fixes and other changes

- chore(deps): bump id_effect to v0.15.0 (#12) (c5837d8)

## 0.2.1 - 2026-12-31

### Fixes and other changes

- fix(deps): back to id_effect 0.13.0 (#9) (e70def2)

## 0.1.1 - 2026-12-30

### Fixes and other changes

- chore(deps): bump id_effect to v0.14.0 (#6) (c0ffdfc)

## 0.1.0 - 2026-12-28

First version.

- `id_vcov report|check --lcov FILE [--min N] [--format text|json|lcov]`: line
  coverage of Voltaic source from cargo-llvm-cov's lcov, through the `.rs.map`
  beside each generated `.rs`.
- Test code (`#[cfg(test)]` items, `mod __vlt_tests`, and `.vlt` files under
  `tests/`) and compiler-only lines are dropped; a `.vlt` line is covered only
  when every generated line behind it ran.
- Files with no map (hand-written Rust) are counted too.
- One map path from two packages of a workspace is one row per package
  (`<pkg>/<path>`); two builds of one package are one row.
- `check` exits 1 under `--min`, else under `coverage.toml`'s `min`; nothing can
  be excluded.
