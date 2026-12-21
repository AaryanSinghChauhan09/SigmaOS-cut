# Changelog

## Unreleased

### Added

- faithful GNU cut port — set-fields parser, byte/field engines, CLI (2026-12-15, `8bd1213`)
- faithful GNU cut port — set-fields parser, byte/field engines, quotef diagnostics (2026-12-15, `422a604`)
- Add CONTRIBUTING.md (2026-12-02, `7677b53`)
- Add SECURITY.md (2026-12-02, `f0f33de`)
- Add docs directory (2026-12-02, `a6ef525`)
- Add CHANGELOG.md (2026-12-02, `f3c863d`)
- Add Wiki documentation link to README (2026-11-24, `ecda9a8`)
- Add AGENTS.md and COMPONENT.tomL (2026-11-23, `59389b6`)

### Fixed

- match GNU getopt_long diagnostics for =arg option forms (2026-12-20, `ff9ce72`)
- locale-conditional translation-bugs line in --help (2026-12-15, `8d33382`)

### Changed

- standardize to GPL-3.0-or-later (2026-11-30, `3c7091b`)
- tools-sigmaos v2.1: dual manifest dep parsing + check command (2026-11-24, `838de7e`)
- Upgrade tools-sigmaos.sh to v2 with interconnect commands (2026-11-24, `c569304`)
- Update component ID: omacut → sigmaos-cut (2026-11-24, `6882475`)
- SigmaOS fork branding (2026-11-23, `08c510d`)
- Pick dialog buttons with a bare letter (2026-11-12, `7f845b2`)
- Skip Qt's hardware encoder probe to open in 0.1s instead of 2s (2026-11-12, `6f5218a`)
- Skip VA-API decoding on NVIDIA to stop the preview freezing (2026-11-12, `eb4f658`)
- Name the timeline's pointer modes and the remove button's geometry (2026-11-11, `3ad18a1`)
- Lay the timeline over the footage so cuts and trims stay put (2026-11-11, `2969d73`)
- Run the tests offscreen and fail them on QML warnings (2026-11-11, `c85bd6e`)
- Tidy Main.qml and correct stale comments (2026-11-11, `cc7af7a`)
- Clear the timeline's hover when a drag ends off it (2026-11-11, `4d6b98d`)
- Keep the playhead on its frame when trimming from the keyboard (2026-11-11, `7dd2c7d`)
- Match the play button's tooltip to its icon (2026-11-11, `64fe509`)
