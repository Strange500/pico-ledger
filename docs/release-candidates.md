# Build a testnet release candidate

The [Testnet Release Candidate workflow](../.github/workflows/release_candidate.yml)
builds on relevant pull requests, manual runs, and tags such as `v1.0.0-rc.1`.
Download the `pico-ledger-testnet-<run ID>` artifact from the Actions run. It
contains the regular Pico 2 W firmware as a UF2, a Linux x86-64 CLI built on
Ubuntu 24.04, SHA-256 checksums, and records of the commit and tool versions.
The workflow builds without the firmware's deterministic test feature and
generates a synthetic fixture separately to smoke test the CLI.

Extract the artifact and check its contents before using it:

```bash
sha256sum -c SHA256SUMS
```

The checksums detect damaged downloads. Use the Actions run for the trusted
source and compare its commit with `BUILD-INFO.txt`. A pull request run builds
GitHub's candidate merge commit. Use a candidate tag on the reviewed commit
when capturing hardware verification for release.

To rebuild locally, check out the candidate commit and use Nix for the
firmware. The committed `flake.lock` pins the inputs that supply the compiler
and conversion tools.

```bash
nix develop --no-update-lock-file -c env DEFMT_LOG=info \
  cargo build --locked --release -p pico-ledger --no-default-features \
  --target thumbv8m.main-none-eabihf
nix develop --no-update-lock-file -c picotool uf2 convert -t elf \
  target/thumbv8m.main-none-eabihf/release/pico-ledger \
  target/pico-ledger-testnet-pico2w.uf2 --family rp2350-arm-s
```

Build the CLI in a native x86-64 Ubuntu 24.04 environment to match the
packaging job, using the pinned host toolchain and the committed Cargo lock.

```bash
rustup toolchain install 1.99.1 --profile minimal
cargo +1.99.1 build --locked --release -p pico-ledger-cli --target x86_64-unknown-linux-gnu
```

Record whether a second clean build produces matching checksums. The runner
image and checkout paths can affect byte-for-byte output. GitHub Actions
stores candidates for verification. A public release still needs the
[testnet v1 release gate](v1-roadmap.md#release-gate).

## Checks alongside the candidate build

- [Dependency and Host Checks](../.github/workflows/assurance.yml) checks the
  main and fuzz dependency graphs for RustSec advisories and unknown sources.
  The license policy covers the standard build and fuzz graph. The optional
  `status-led` dependency graph is included in advisory and source checks.
  The job also scans Git history for secrets and posts the portable core and
  CLI coverage summary for pull requests and pushes to `main`. There is no
  minimum coverage percentage.
- [Extended Host Parser and UI Checks](../.github/workflows/fuzz_extended.yml)
  runs the configured fuzz targets for up to two minutes each on a weekly
  schedule and on demand. The 30-second checks in the normal CI workflow
  continue to run on pull requests.
- The candidate packages the project license terms. Review third party notice
  and source availability requirements before distributing binaries publicly,
  including the [MPL 2.0 terms for serialport](https://crates.io/crates/serialport).
  The scanner warns about the license metadata for `u8g2-fonts`, a transitive
  dependency of Buoyant. Check which font assets ship and record their license
  terms in the release notices.
- Before publishing, complete the [hardware checklist](v1-hardware-validation.md)
  for the exact candidate and fill out the [results sheet](v1-hardware-results.md).
