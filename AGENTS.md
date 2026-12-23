# AGENTS.md — SigmaOS-cut

Machine-readable rules for AI agents working in this repository.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- Single `main` branch; feature branches only for work needing tests,
  merged after tests pass.
- No `unsafe` code (crate has `#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Docs live in the GitHub Wiki; keep `docs/` minimal staging content.
- Follow SOLID, DRY, KISS, YAGNI; fail-fast errors; secure defaults.
- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.
- Fidelity target: byte-identical observable behaviour vs the reference
  tool where applicable.

## Component notes

- Faithful port of the GNU coreutils `cut` engine: `set-fields.c`
  LIST parser (ranges, `N-`, `-M`, blanks, complement, overflow
  diagnostics) and the `cut.c` byte/field state machines, including
  the field-1 lookahead buffering and `delim==line_delim` peek logic.
- `src/lib.rs` is the engine (`set_fields`, `cut_bytes`, `cut_fields`,
  `quotef` — a clean-room port of gnulib `quotearg` shell-escape
  style with colon quoting for diagnostics); `src/main.rs` is the CLI
  (getopt_long emulation, multi-file + stdin handling).
- Differential contract: output must stay byte-identical to GNU
  `cut` for the supported option surface; extend `tests/` fixtures
  when adding cases.

## Repository Skill

- Read `.agents/skills/sigmaos-cut-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
