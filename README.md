# SigmaOS cut

A faithful port of the GNU coreutils `cut(1)` utility: select bytes,
characters, or fields from each line of input.

## Usage

```sh
cut -b LIST [FILE]...   # select bytes
cut -c LIST [FILE]...   # select characters
cut -f LIST -d DELIM [FILE]...   # select fields
```

`LIST` is a comma/blank-separated set of ranges (`N`, `N-M`, `N-`, `-M`),
combinable with `--complement`, `-s`/`--only-delimited`,
`--output-delimiter`, and `-z`/`--zero-terminated`. With no `FILE`, or
when `FILE` is `-`, input is read from standard input.

Output and diagnostics are byte-identical to GNU cut for the supported
option surface; the test suite diffs against the system `cut`.

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

GPL-3.0-or-later. See `LICENSE`.

## Documentation

Wiki documentation is available in the SigmaOS Wiki Staging repository:

- [SigmaOS Wiki Staging](https://github.com/AaryanSinghChauhan09/sigmaos-wiki-staging#SigmaOS-cut) - Full Wiki documentation for all SigmaOS components

## See Also

Related SigmaOS **sigmaos** repositories:

- [SigmaOS-aether](../SigmaOS-aether/README.md) — SigmaOS-aether
- [SigmaOS-aether.nvim](../SigmaOS-aether.nvim/README.md) — SigmaOS-aether.nvim
- [SigmaOS-amiga-screensaver](../SigmaOS-amiga-screensaver/README.md) — SigmaOS-amiga-screensaver
- [SigmaOS-app-env](../SigmaOS-app-env/README.md) — SigmaOS-app-env
- [SigmaOS-archs](../SigmaOS-archs/README.md) — SigmaOS-archs
