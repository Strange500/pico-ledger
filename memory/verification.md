# Verification

## Verify the signature on the host

Run the test that independently assembles the BIP143 signature preimage, then checks the signature:

```bash
cargo test --locked -p pico-ledger-core --target x86_64-unknown-linux-gnu \
  --test psbt verifies_signature_against_independently_assembled_bip143_preimage
```

For the portable core and CLI suite, run:

```bash
cargo test --locked -p pico-ledger-core -p pico-ledger-cli --target x86_64-unknown-linux-gnu
```

## Fuzz PSBT structural parsing

The `fuzz/psbt_structure` target passes arbitrary bytes to the core PSBT
structural checker. Install nightly and cargo-fuzz as described in
[`fuzz/README.md`](../fuzz/README.md), then run a continuous campaign with
`cargo +nightly fuzz run psbt_structure`. For a short smoke campaign, use
`cargo +nightly fuzz run psbt_structure -- -max_total_time=30`.

The structure harness checks that arbitrary bytes do not crash the structural
parser. CI runs a 30-second smoke campaign for
each fuzz target on pushes and pull requests in the `Security Fuzz Smoke Tests`
job.

The `fuzz/usb_header` target exercises the fixed-size USB header decoder with
arbitrary bytes, padding short inputs to a complete header. It checks that
accepted headers re-encode to the same bytes. CI runs a 30-second smoke
campaign for this target as part of the fuzz job as well.

The `fuzz/wallet_record` target exercises loading a fixed-size encrypted
record with a fuzzed prefix and a synthetic record as the baseline. Accepted
records must reopen locked and serialize byte for byte.

The `fuzz/psbt_signing` target calls the public wallet signing entry point with
arbitrary PSBT bytes and a deterministic synthetic wallet. The host harness
checks that invalid inputs never reach the approval callback, refusal produces
no signed output, and approved output preserves the review. The hardware
runbook verifies physical approval. A valid synthetic PSBT seed exercises the
accepted path. The `fuzz/pin_flow` target feeds arbitrary button-event sequences
through PIN creation and unlock screens. Mnemonic restore is not a separate
input path in the current product. Seed phrases are displayed for backup and
the wallet is recovered from its encrypted entropy record.

## Verify a backup

Run the [recovery check](../docs/development.md#backup-and-recovery-check). The host
test discards the original wallet and re-derives the first receive address from
synthetic recovery words and the correct code. It also checks that a different
code derives a different address. A separate test loads the saved record locked, rejects a wrong code, checks the same account after unlock, and rejects corruption. The [power-cycle test](../docs/development.md#storage-and-power-cycle-check) remains open on a physical Pico.

## Verify receive addresses on a Pico

Export the watch-only descriptor and compare `address wallet.desc 0 0` with
Receive index 0 on the unlocked Pico. Advance to index 1 and compare again
with `address wallet.desc 0 1`. Check the first and last characters and the
whole address between them. Press both buttons to return home. The host suite
compares device and CLI derivation, including the valid index boundary, and
verifies that the locked wallet refuses derivation.

## Verify USB signing on a Pico

Follow the [deterministic hardware test in the development guide](../docs/development.md#deterministic-hardware-test-mode). The test build uses public keys and the fixture uses a synthetic previous transaction. Keep funds away from its addresses.

Generate the fixture and identify the protocol port with `ping` before unlocking the Pico. The unlocked home screen has a one-minute inactivity window. On a fresh test slot, start setup with the right button, enter and confirm the eight-zero code, and finish the backup to save. On later boots, unlock with the same code. If the device locks, re-enter the code and retry the sign command.

Send the fixture PSBT and verify the three screens show a 90,000 sat recipient, 9,000 sat change, and 1,000 sat fee. At the final screen, press both buttons. Expect the host to write `signed.psbt` with a partial signature. Repeat and cancel from the first review screen to check rejection.

## Open hardware checks

The host tests, cross-builds, and software OLED render have been exercised for PR #24. A physical Pico is still needed to verify button timing, the OLED, USB signing and rejection end to end.

On hardware, also check that an expired approval is cancelled and that queued requests cannot extend an expired lock deadline.

## Repository audit follow-ups

Ponytail audit of the tree merged at `1abc02c`. Keep these checks with the relevant fixes.

- On a powered Pico, verify that closing and reopening the serial port after an interrupted transfer or abandoned approval allows a fresh request and clears the old approval.
- The CLI regression test checks that an existing output remains intact. The UI regression test checks that a cancelled approval cannot be confirmed and an older cancellation does not affect a newer request.

## Regression coverage from the audit

- The CLI and firmware share the PSBT structural check. The CLI test accepts 32 outputs in a previous transaction and rejects 33.
- Test-mode setup accepts only the fixed code it displays. CI exercises this feature on the host. Use the physical Pico walkthrough above for button and USB checks.
