# Developing and testing Pico Ledger

[Pico Ledger project overview](../README.md)

## Hardware

Use a Raspberry Pi Pico 2 W, an SSD1306 128 × 64 I²C OLED, two normally open pushbuttons, and a USB data cable.

| Pico connection | Connect to |
| --- | --- |
| GP3 (pin 5) | Left button, with its other contact to GND (pin 3) |
| GP2 (pin 4) | Right button, with its other contact to GND (pin 3) |
| GP4 (pin 6) | OLED SDA |
| GP5 (pin 7) | OLED SCL |
| 3V3(OUT) (pin 36) | OLED VCC |
| GND (pin 38) | OLED GND |
| Micro-USB | Host computer for power, flashing, and serial communication |

See the [wiring diagram](../README.md#wire-the-pico) and Raspberry Pi's
[official Pico 2 W pinout](https://www.raspberrypi.com/documentation/microcontrollers/pico-series.html#non-wireless-pinout-pico2w).
Wire the OLED by the printed terminal names. For a four-leg pushbutton, use
two terminals that connect only when pressed.

The firmware enables the buttons’ internal pull-ups and uses I²C0 at 400 kHz. Enable the optional onboard LED with `flash-pico --features status-led`.

## Build and flash with Nix

On Linux, plug in the Pico while holding **BOOTSEL**. From the repository root, run:

```bash
nix develop
flash-pico
```

The script builds the firmware, converts it to UF2, and copies it to the mounted `RP2350` volume. The board then reboots.

| Nix shell command | Standalone equivalent | Purpose |
| --- | --- | --- |
| `flash-pico` | `nix run .#flash` | Build and flash the firmware |
| `flash-watch` | `nix run .#flash-watch` | Flash, then open a serial log monitor |
| `watch-logs` | `nix run .#logs` | Open the serial log monitor |

## Run tests without a Pico

From the repository root on x86-64 Linux, run:

```bash
cargo test --locked -p pico-ledger-core -p pico-ledger-cli --target x86_64-unknown-linux-gnu
cargo test-host --locked --features test-mode
cargo fmt --all -- --check
```

The workspace has three crates. The [firmware](../src/main.rs) handles hardware and USB, the [portable core](../crates/core/src/lib.rs) handles wallet and screen logic, and the [host CLI](../crates/host/src/main.rs) prepares transaction files and talks to the device.

For a separate firmware build check, run `cargo build --locked -p pico-ledger --release` in the Nix shell. Host tests and cross-builds cover the portable logic and build integration. See the [open hardware checks](../memory/verification.md#open-hardware-checks) for physical validation.

## Backup and recovery check

Finish the numbered backup screens and press **right** on the last page. The
Pico writes and verifies the encrypted wallet before opening the home screen.
After a reboot, the same wallet opens at the lock screen. Enter the same code
to unlock it. If setup is interrupted before the save commits, setup starts over.

Keep the 24 recovery words, in order, and the exact eight-digit code. The code
also serves as the BIP39 passphrase, including any leading zeroes. A watch-only
descriptor can derive addresses but cannot restore signing keys.

If testing recovery, record the first receive address, then use a trusted offline
wallet with the backup words, BIP39 passphrase, and testnet BIP84 path
`m/84'/1'/0'/0/0`. Verify that the offline wallet derives the same address.
Keep real recovery words and codes out of commands, logs, and issue reports.

The host suite checks this round trip with synthetic backup data:

```bash
cargo test --locked -p pico-ledger-core --target x86_64-unknown-linux-gnu \
  wallet_backup_recovers_first_receive_address
```

## Storage and power-cycle check

The last two 4 KiB flash sectors are reserved outside the firmware image. The
regular and deterministic builds each use a separate sector. The saved record
contains encrypted recovery entropy, a random nonce that also salts password
derivation, and a checksum for accidental corruption. The unlock code and
decrypted wallet state are never written to flash. A corrupt committed record
stops setup and displays a storage error.

This is a testnet prototype with an eight-digit code and no secure element.
Keep the written backup even when a wallet is saved. Flash erasure and hardware
replacement still require recovery in a trusted offline wallet. The Pico has no
on-device restore screen.

On a physical Pico, complete setup in the standard build and export a watch-only
descriptor or record its first receive address. Power-cycle the board. Verify
that it starts locked, rejects a wrong code, and exports the same descriptor or
first receive address after the correct code. Use fresh output filenames for the
two descriptor exports. Also verify that an interruption before the first save
completes does not leave an unlocked or partially saved wallet accessible.

## Deterministic hardware test mode

**The test firmware uses public keys. Never send funds to its addresses.** The sample transaction uses a synthetic input, so it cannot be broadcast.

1. With the board in BOOTSEL mode, flash the test firmware from the repository root.

   ```bash
   nix develop
   flash-pico --features test-mode
   ```

2. Generate the demo files and identify the protocol port before unlocking. Substitute the actual port if necessary.

   ```bash
   cargo run --locked -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
     test-fixture test-flow
   cargo run --locked -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
     --port /dev/ttyACM1 ping
   ```

3. On a fresh test slot, press **right** to start setup. Enter the displayed code `00000000` by pressing **both buttons** eight times. Repeat on the confirmation screen, then use **right** to advance through the backup screens and save. If the test wallet already exists, unlock with `00000000`. The home screen locks after a minute of inactivity.

4. Send the unsigned transaction.

   ```bash
   cargo run --locked -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
     --port /dev/ttyACM1 sign test-flow/unsigned.psbt test-flow/signed.psbt
   ```

5. Review the 90,000 sat payment, 9,000 sat change, and 1,000 sat fee. Press **both buttons** on the final screen. The CLI should write `test-flow/signed.psbt` with a partial signature.

When finished, flash a standard build before continuing with a non-deterministic testnet wallet. The standard build uses its own wallet sector.

## Build and flash without Nix

Install the ARM target, a cross-compiler that supports bare-metal ARM, the linker, and [picotool](https://github.com/raspberrypi/picotool).

```bash
rustup target add thumbv8m.main-none-eabihf
cargo install --locked flip-link
cargo build --locked -p pico-ledger --release
picotool uf2 convert -t elf \
  target/thumbv8m.main-none-eabihf/release/pico-ledger \
  target/thumbv8m.main-none-eabihf/release/pico-ledger.uf2 \
  --family rp2350-arm-s
```

Hold **BOOTSEL** while plugging in the Pico and copy the UF2 to the mounted `RP2350` volume.

## Logs and troubleshooting

- **Board does not appear for flashing.** Hold **BOOTSEL** while plugging in the board. Use a USB data cable and look for the `RP2350` volume.
- **Unsure which serial port to use.** The Pico exposes separate logging and signing interfaces. Use the CLI’s `ping` to identify the signing port. Open the other port with `tio` or `picocom -q`. See the [USB guide](usb-protocol.md) for signing and descriptor export.
- **Permission denied on `/dev/ttyACM*`.** Add your user to the serial-access group for your distribution, usually `dialout` on Debian or Ubuntu and `uucp` on Arch. Sign out and back in after making the change.
- **Debugging with SWD.** Connect a debug probe to SWCLK, SWDIO, and GND. With `probe-rs` installed, use `cargo run --release` to flash and view RTT logs. To attach to a firmware already running, use `probe-rs attach --chip RP235x target/thumbv8m.main-none-eabihf/release/pico-ledger`.
