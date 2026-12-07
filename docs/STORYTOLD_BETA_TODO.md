# Storytold Beta Readiness TODO - SplatCraft

**Target:** Submit to https://getartcraft.com/beta (Tier A Candidate #3 - 3D Gaussian Splatting toolkit)
**Audited:** 2026-11-21 (11.5k LOC, 128 tests, zero external sibling path deps)
**Reference:** `mcp-central-docs/integrations/storytold-artcraft/BETA_CANDIDATES.md`

---

## Already In Place
- [x] `LICENSE-MIT`, `LICENSE-APACHE`, `AGENTS.md`
- [x] Zero external `../sibling` path dependencies (fresh-clone safe)
- [x] 128 unit/integration tests + sample render (`plant-front.png`)

---

## P0 - Hard Submission Blockers (Must Complete Before Beta Form)

- [x] **Legal & governance files** (93f8ea1, 2026-12-06)
  - [x] Add `NOTICE` (explicit non-affiliation disclaimer).
  - [x] Add `ATTRIBUTION.md` (all Rust crate and sample-splat/asset licenses).
  - [x] Verify every dependency in `Cargo.lock` matches Storytold `standards/licences.md` SPDX allowlist (`deny.toml`, cargo-deny in `cargo xtask ci`).
- [x] **Add `xtask` (`cargo xtask ci`)** (vendored template; fmt, clippy, test, assets, layers, wasm, deny): `fmt --check`, `clippy --all-targets -- -D warnings` (with `#![forbid(unsafe_code)]`, `unwrap_used`, `expect_used`, `panic`), `cargo test`, crate layering check, and license allowlist check.
- [x] **CI workflow** `.github/workflows/ci.yml`: matrix on `ubuntu-latest`, `macos-latest`, `windows-latest`, runs `cargo xtask ci`.
- [ ] **Release workflow** not added: releases are built and uploaded locally by `scripts/release.ps1` (exes, NSIS setup, `.mcpb`, `SHA256SUMS.txt`). A second release path in Actions would conflict with it; the owner decides whether to add one (Windows-only today, no macOS or Linux binaries).
- [x] **Add `packaging/env.sh`** (app ID, display name, binary names).

## P1 - Documentation, Naming & Feature Honesty

- [x] **Add `docs/feature-names.md`** (2026-12-07: recipe `ghibli` to `pastoral`, starship skin labels in craft-biz-ui; naming gate test).
- [x] **Add `docs/target-app-parity.md` and `docs/gaps.md`** (2026-12-07).
- [x] **Sync `AGENTS.md`** with `storytold/craft-contrib/standards/app-agents.md` (main, 2026-12-07). Following its rules also brought: `splatcraft-cli mcp` requires `--automation-read-root` and `--automation-write-root` (rule 18), and helpers start without PowerShell (rule 20, standards/processes.md).

## P2 - Polish, Accessibility & Evidence

- [x] (2026-12-07, `docs/images/app-dark.png`, `app-light.png`) **Real desktop UI screenshots (dark + light modes)** in `docs/images/` linked from `README.md` (full app window showing viewport + scene controls, not only standalone render).
- [ ] **Accessibility check (RFC-0014)**: keyboard camera (done 2026-12-07: arrows, +/-, Home, focus frame), numeric entry for transform and crop (done), high-contrast light skins (done, tested in craft-biz-ui), viewport role and name (done). Open: a window-by-window keyboard pass and a screen reader check.
- [ ] **Clean fresh-clone build**: verify `cargo xtask ci` and `--smoke` on a fresh checkout with zero warnings.
- [ ] **Submit** 4-field form at https://getartcraft.com/beta (App name, Email, Repo URL, Description).
