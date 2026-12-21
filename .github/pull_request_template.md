## What this changes

<!-- One or two sentences. -->

## Compliance (required, see docs/COMPLIANCE.md)

- [ ] This does **not** send keyboard or mouse input to any EVE window, directly or indirectly (R1)
- [ ] This adds **no** automation, macro, timer or repeat action against clients (R2)
- [ ] Thumbnails still show the **whole** client, never a cropped region (R3)
- [ ] This does **not** touch a client's process, memory, files or network traffic (R4)
- [ ] Nothing from one client is drawn **into** another client (R5)

**Does this send input to EVE or show part of another client?** <!-- Must be "No". -->

## Checks

- [ ] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
- [ ] `scripts/compliance-check.ps1` passes
- [ ] New `unsafe` lives only in `crates/win`, each block with a `// SAFETY:` comment
