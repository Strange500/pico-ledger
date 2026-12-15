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

## Verify USB signing on a Pico

Follow the [deterministic hardware test in the README](../README.md#deterministic-hardware-test-mode). The test build uses public keys and the fixture uses a synthetic previous transaction. Keep funds away from its addresses.

Generate the fixture and identify the protocol port with `ping` before unlocking the Pico. The unlocked home screen has a one-minute inactivity window. Start setup with the right button, enter and confirm the eight-zero code with both buttons, and advance through the backup words with the right button. If the device locks, re-enter the code and retry the sign command.

Send the fixture PSBT and verify the three screens show a 90,000 sat recipient, 9,000 sat change, and 1,000 sat fee. At the final screen, press both buttons. Expect the host to write `signed.psbt` with a partial signature. Repeat and cancel from the first review screen to check rejection.

## Open hardware checks

The host tests, cross-builds, and software OLED render have been exercised for PR #24. A physical Pico is still needed to verify button timing, the OLED, USB signing and rejection end to end.

## PR #24 review follow-ups

- Verify timeout precedence when a request is queued at the lock deadline. The display loop needs to enforce the deadline before processing the request.
- Verify absolute and relative lock wording. An offline signer can identify a transaction's lock conditions but cannot determine from the PSBT whether the chain has already satisfied them.
