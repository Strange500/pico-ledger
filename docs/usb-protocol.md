# USB PSBT transport

The Pico exposes a composite USB CDC-ACM device over its existing micro-USB
connector. Use a USB data cable. The first serial interface is intended for logs and
the second for the PSBT protocol. Operating systems may assign device names in a
different order, so use the `ping` command to identify the protocol interface.

For a no-funds, reproducible hardware walkthrough, use the repository's explicitly
unsafe deterministic firmware and fixture generator described in
[the development guide](development.md#deterministic-hardware-test-mode). The generated PSBT exercises
this complete transport and signing protocol but cannot be broadcast.

```bash
cargo run -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
  --port /dev/ttyACM1 ping
```

## Signing

> [!IMPORTANT]
> Finish the on-device backup to save the encrypted wallet. After reboot, unlock
> it with the same code. Keep the written backup in case the flash is erased
> or the device fails. Use the no-funds demo first. Before using a
> funded testnet address, follow the [backup and recovery check](development.md#backup-and-recovery-check)
> and confirm that an offline recovery wallet reproduces the same receive address.

First export the unlocked wallet's watch-only descriptor. It contains the master
fingerprint and testnet BIP84 account xpub, covering external and change chains. It does
not contain private keys or seed material.

```bash
cargo run -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
  --port /dev/ttyACM1 export-descriptor wallet.desc
```

The OLED asks for privacy approval before releasing the descriptor. Press both buttons
to allow the export or the left button to reject it.

Derive the first receive address from the exported descriptor:

```bash
cargo run -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
  address wallet.desc 0 0
```

For regtest, append `--network regtest` to `address` and `make-psbt` to use
`bcrt1` addresses. The default is testnet (`tb1`), also used by signet. This
host option does not set the device network: select Regtest on compatible Pico
firmware and compare the entire address and index on the device. PSBTs do not
identify the network, so select the matching mode before reviewing outputs.

While the Pico is unlocked at its home screen, press **right** to open
**Receive**. The device starts at index `0` on the external receive chain.
Use **left/right** to move between indices and press **both** to return home.
Compare the displayed index and every character of the address with your
coordinator before sending funds. For another index, replace the `index`
argument of the `address` command with the index shown on the Pico. The device
derives each address from the unlocked wallet without using an address from the
host. Your coordinator tracks which indices have already been used.
Return home before starting a USB signing or descriptor request.

Save the complete raw funding transaction as hexadecimal text in `previous-tx.hex`. Build the
unsigned PSBT with the funding output number, external address index, recipient, amount,
fee, change index and output filename:

```bash
cargo run -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
  make-psbt wallet.desc previous-tx.hex 0 0 tb1qrecipient... \
  90000 1000 0 unsigned.psbt
```

The builder supports one input. It verifies that the selected previous output belongs to
the exported descriptor, requires a P2WPKH recipient for the selected network, embeds the complete previous
transaction and creates change at `m/84'/1'/0'/1/change-index`. The amount and fee are
specified in satoshis. If the input exactly equals amount plus fee, no change output is
created.

The builder checks the firmware's structural limits before writing the PSBT. This
includes the size budget for signatures and the 32-output cap on the previous
transaction. The device still performs full validation before signing.

The builder cannot determine whether the funding output is confirmed or still unspent.
Check that state with your testnet node or block explorer before constructing the PSBT.

Send the resulting PSBT to the device:

```bash
cargo run -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
  --port /dev/ttyACM1 sign unsigned.psbt signed.psbt
```

The client accepts binary PSBT v0 files up to 16 KiB. The device validates the PSBT
against the unlocked testnet BIP84 wallet. For each numbered recipient or verified
change output, check the amount and then compare the complete address. Spaces in
an address only separate groups of characters. Review the fee and any transaction
notices before the final testnet summary of payment and fee. An offline signer
cannot determine whether a lock condition has already been met. A replacement
notice means the transaction signals replacement, not that it has been replaced.
Right advances and left goes back. Left cancels on the first screen. Hold both
buttons for 900 ms on the final screen to approve the exact PSBT held by the
signer. The bar below the controls fills during the hold and clears if either
button is released early.

After the device sends the signed PSBT, the OLED shows **Transaction signed**
and draws a checkmark. Press **right** to return home.

Approval screens allow two minutes between button presses. The idle home screen
locks after one minute. Locking cancels any pending request. Rejections and
validation failures are returned as explicit USB errors. The host waits up to five
minutes, and the device processes one request at a time.

## Retrying a request

Close and reopen the protocol port to retry an interrupted transfer. The CLI
does this on each invocation. Clients must assert CDC DTR while the port is open
and drop it when closing. A partial header, PSBT payload, or device reply has a
five-second transfer deadline. Closing the port or ending the session clears an
outstanding approval. A retry requires a fresh on-device review.

The CLI refuses to replace existing descriptor and PSBT output files, including
the default `signed.psbt`. Choose a fresh output path when retrying.

## Framing

Every request and response starts with a 12-byte little-endian header.

| Offset | Size | Field |
|---:|---:|---|
| 0 | 4 | ASCII `PICO` |
| 4 | 1 | Protocol version, currently `1` |
| 5 | 1 | Message kind |
| 6 | 2 | Request identifier |
| 8 | 4 | Payload length |

Message kinds are `0x01` ping, `0x02` sign PSBT, `0x03` export descriptor, `0x80` ready
for payload, `0x81` pong, `0x82` signed PSBT, `0x83` descriptor and `0xff` error. For
signing, the host sends the header and waits for `0x80` before transmitting the payload.
This lets the device reject an invalid or oversized length without buffering or draining
attacker-controlled data. Error payloads contain UTF-8 text. The serial baud setting is
ignored by USB CDC, although the supplied client requests 115200 baud for compatibility.
