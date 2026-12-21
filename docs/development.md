# Developing and testing Pico Ledger

[Pico Ledger project overview](../README.md)

## Hardware

Use a Raspberry Pi Pico 2 W, an SSD1306 128 × 64 I²C OLED, two normally open pushbuttons, and a USB data cable.

![Pico Ledger wiring diagram](images/wiring.svg)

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

## Change the display

The [UI model](../crates/core/src/ui/state.rs) handles button and device events
and supplies a [screen description](../crates/core/src/ui/screen.rs) with the
title, text, emphasis and controls. Edit the descriptions in
[`ui/screens`](../crates/core/src/ui/screens/) to change what an individual
screen says.

The [OLED renderer](../crates/core/src/ui/oled.rs) uses `embedded-gui` to compose
the screen and converts its colors to monochrome. Each text label uses a top
baseline and clips to its own rectangle. Change this module for the
128 × 64 layout, fonts or visual effects. It is an optional `oled` feature of
the portable core. A different renderer can use the same screen descriptions.
The [display task](../src/tasks/display.rs) owns the SSD1306. Review and backup
pages and receive indices push the previous content out horizontally. Screen
changes triggered by a button push it out vertically. Slides last 224 ms and
target a new frame every 32 ms. The title and controls change together halfway
through, and the new input frame is active once the destination has settled.
Only changed pixels are passed to the SSD1306 driver so the transition and
hold meter can update smaller regions of the display.

Work in progress uses a steady status screen. When deriving a receive address,
the previous page stays visible for up to 120 ms. Results that arrive within
that time open directly, and slower derivations show their status until ready.
If wallet creation fails, the status gives way to a screen that offers to
restart setup.

On the final transaction review screen, a bar below the footer label fills while both buttons
are held. The [button task](../src/tasks/button.rs) measures the 900 ms hold and
cancels it when either button is released. The display accepts the completed
hold for its current frame, and the UI model accepts it on the final review page.

Run the OLED renderer tests on the host without an attached display:

```bash
cargo test --locked -p pico-ledger-core --features oled \
  --target x86_64-unknown-linux-gnu
```

The tests render screens at 128 × 64 with synthetic data, compare their pixels
with the [reference bitmaps](../crates/core/tests/oled_snapshots/), and check
that a line stays in its own row. GitHub Actions also checks the demo screens
and attaches the rendered frames when a host test fails. To export the
current images locally, set `OLED_SNAPSHOT_OUTPUT` to a directory. The PBM
files can be opened in an image viewer and zoomed without smoothing.

For intentional visual changes, review the exported images before updating
the references. Use `--features oled` for the regular firmware screens and
`--features oled,test-mode` for the demo screens:

```bash
UPDATE_OLED_SNAPSHOTS=1 cargo test --locked -p pico-ledger-core --features oled \
  --target x86_64-unknown-linux-gnu --test oled_snapshots
```

Confirm the appearance on the physical Pico after changes to OLED layout, the
driver, wiring or display module.

### Run the OLED hardware scenarios from USB

On Linux, connect one Pico 2 W with its wired SSD1306 and run from the project
root. The command builds a separate image, asks for BOOTSEL, flashes it with
`picotool` and runs the scenarios over its dedicated USB serial port.

```bash
nix run .#e2e-ui -- --report oled-run
```

The optional report directory must be new. It receives PBM images and CSV
timestamps for observed display updates during navigation. The scripts assert
the complete pages, intermediate animation frames, early release of a hold and
the success screen after a completed simulated hold. A timestamp is sampled
after a successful display flush. The host can miss intermediate snapshots, and
the report describes the frames observed over USB rather than the refresh of
the physical OLED panel.

The [test application](../tools/ui-firmware/src/main.rs) links the shared OLED
task but has its own entry point, USB identity, input dispatcher and synthetic
responses. It does not call the wallet or flash APIs, accept PSBT bytes or
return a signature. The USB protocol accepts one allowlisted byte per packet.
The host verifies the USB identity and the `PUI1` handshake before running
buttons. The flash image uses the same linker reservation for wallet storage
as the normal image. Normal firmware has no handler for these commands, and CI
checks the identities in both linked binaries.

For the guided hardware signing check, put the Pico in BOOTSEL and use the
real protocol port once the deterministic firmware reappears. This run uses the
public-key test wallet and synthetic transaction described below.

```bash
nix run .#e2e-device -- /dev/ttyACM1
```

Use the port that responds to `ping`. The command flashes deterministic
firmware, guides the physical holds and rejection, and checks the partial
signature with rust-bitcoin. Flash the standard firmware afterward with
`nix run .#flash` before using a standard wallet.

## Backup and recovery check

Copy the numbered backup words and press **right** on the last page. Verify
words 4, 12, and 24 against your written backup, then press **right** to save.
Use **left/right** to move between letter choices and **both** to select a
letter or confirm a complete word. If a word does not match, you can review
the backup and try again. The Pico writes and verifies the encrypted wallet
before opening the home screen. After a reboot, enter the same code to unlock.
If setup is interrupted before the save commits, setup starts over.

Keep the 24 recovery words, in order, and the exact eight-digit code. The code
also serves as the BIP39 passphrase, including any leading zeroes. A watch-only
descriptor can derive addresses but cannot restore signing keys.

Record the first receive address before testing recovery. On another Pico
running regular firmware with no wallet saved, select **Restore** on the welcome
screen and enter all 24 English words in order. **Undo letter** removes the
last letter and **Prev word** returns to the previous word for correction.
**Cancel** returns to the welcome screen. The Pico checks the phrase checksum
and asks you to enter the original code twice. A different code can produce a
valid but different wallet. After saving, the device starts locked. Unlock it
and verify that it reproduces the first receive address at the testnet BIP84
path `m/84'/1'/0'/0/0`. A compatible trusted offline wallet can also verify
the backup. Keep real recovery words and codes out of commands, logs, and
issue reports.

The host suite checks this round trip with synthetic backup data:

```bash
cargo test --locked -p pico-ledger-core --target x86_64-unknown-linux-gnu \
  restored_wallet_reopens_locked_and_matches_the_original
```

## Storage and power-cycle check

The last two 4 KiB flash sectors are reserved outside the firmware image. The
regular and deterministic builds each use a separate sector. The saved record
contains encrypted recovery entropy, a random nonce that also salts password
derivation, and a checksum for accidental corruption. The unlock code and
decrypted wallet state are never written to flash. A corrupt committed record
stops setup and displays a storage error.

This is a testnet prototype with an eight-digit code and no secure element.
Keep the written backup even when a wallet is saved. Restore is available on an
empty regular wallet slot. A device with a saved wallet opens on the unlock
screen and there is no reset or overwrite action in the UI.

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

3. On a fresh test slot, press **right** to start setup. Enter the displayed code `00000000` by pressing **both buttons** eight times. Repeat on the confirmation screen, then use **right** to advance through the backup screens. Verify words 4 and 12 (`abandon`) and word 24 (`art`) with the word picker, then press **right** to save. If the test wallet already exists, unlock with `00000000`. The home screen locks after a minute of inactivity.

4. Send the unsigned transaction.

   ```bash
   cargo run --locked -p pico-ledger-cli --target x86_64-unknown-linux-gnu -- \
     --port /dev/ttyACM1 sign test-flow/unsigned.psbt test-flow/signed.psbt
   ```

5. Review the 90,000 sat payment and 9,000 sat change, comparing every character on their respective address pages. Check the 1,000 sat fee and any transaction notices. On the final screen, start holding **both buttons**, then release one early. The bar below the controls should clear and the CLI should still be waiting. Now hold both until the bar fills. The CLI should write `test-flow/signed.psbt` with a partial signature. After the USB reply, a checkmark draws in two strokes on the **Signed** screen. Press **right** to return home.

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
