# Fuzzing

The fuzz targets exercise parsers in the portable core on a host machine. They
must accept arbitrary bytes without panicking or reading beyond their bounds.

Install the nightly toolchain and cargo-fuzz, then run the PSBT structural
parser target from the repository root:

```bash
rustup toolchain install nightly --component llvm-tools-preview
cargo +nightly install cargo-fuzz
cargo +nightly fuzz run psbt_structure
```

To run a short local smoke campaign, limit the run to 30 seconds:

```bash
cargo +nightly fuzz run psbt_structure -- -max_total_time=30
```

When a crash is found, cargo-fuzz writes a reproducer under
`fuzz/artifacts/psbt_structure/`. Add a regression test for the input and keep
the artifact when it helps reproduce the issue.
