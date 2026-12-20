# Fuzzing

The fuzz targets exercise the portable core's external input parsers and PIN
screen transitions on a host machine. They must handle arbitrary bytes or
button-event sequences without panicking or reading beyond their bounds.

Install the nightly toolchain and cargo-fuzz, then run either target from the
repository root:

```bash
rustup toolchain install nightly --component llvm-tools-preview
cargo +nightly install cargo-fuzz
cargo +nightly fuzz run psbt_structure
cargo +nightly fuzz run usb_header
cargo +nightly fuzz run wallet_record
cargo +nightly fuzz run psbt_signing
cargo +nightly fuzz run pin_flow
```

To run a short local smoke campaign, limit the run to 30 seconds:

```bash
cargo +nightly fuzz run psbt_structure -- -max_total_time=30
cargo +nightly fuzz run usb_header -- -max_total_time=30
cargo +nightly fuzz run wallet_record -- -max_total_time=30
cargo +nightly fuzz run psbt_signing -- -max_total_time=30
cargo +nightly fuzz run pin_flow -- -max_total_time=30
```

When a crash is found, cargo-fuzz writes a reproducer under
`fuzz/artifacts/<target>/`. Add a regression test for the input and keep the
artifact when it helps reproduce the issue.
