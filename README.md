# Pico Ledger

**A Bitcoin testnet transaction signer built in Rust for the Raspberry Pi Pico 2 W.**

A computer prepares the transaction. Pico Ledger shows the destination, amount, and network fee on its own screen. The user reviews those details and presses both buttons to approve. The signing keys stay on the device.

## Wiring

Connect the OLED, two buttons, and USB cable as shown. The buttons connect between their GPIO and GND. See the [hardware guide](docs/development.md#hardware) for the full pin table and setup notes.

<p align="center">
  <img src="docs/images/wiring.svg" width="760" alt="Raspberry Pi Pico 2 W wiring diagram showing GP3 and GP2 buttons, GP4 SDA and GP5 SCL for the OLED, 3V3 power, shared ground, and USB to the host computer">
</p>

<p align="center">
  <img src="docs/images/oled-review.png" width="390" alt="Pico Ledger OLED showing a test payment of 90,000 sat and the full recipient address">
  <img src="docs/images/oled-confirm.png" width="390" alt="Pico Ledger OLED showing a test payment total of 90,000 sat, a 1,000 sat network fee, and the two-button signing prompt">
</p>

*Actual 128 × 64 OLED screens rendered from the firmware using a sample transaction.*

## What it does

- Guides the user through wallet setup, backup verification, and recovery on a Pico with an empty wallet slot.
- Shows the full receive address on the device so the user can compare it with their wallet software before receiving a payment.
- Reviews the full address and amount for each payment output, including any change returned to the wallet.
- Sends the signed transaction data back over USB after on-device approval.

## How it’s built

**Embedded Rust · Embassy · Raspberry Pi Pico 2 W**

- **A small interface for a small screen.** Each transaction output gets its own screen, and the final screen puts the total and fee next to the approval prompt.
- **Firmware and host tools share the same checks.** The USB command-line tool checks the transaction format before writing a file. The device validates the transaction and waits for physical approval before signing.
- **Core logic runs on a desktop.** Automated tests cover wallet setup, transaction validation, signature verification, and approval without requiring a Pico.

## Wire the Pico

Connect the SSD1306 I²C OLED and two normally open buttons before plugging in
the USB data cable. The diagram shows the physical pin numbers with the USB
connector at the top.

![Pico 2 W wiring: OLED SDA to GP4 (pin 6), SCL to GP5 (pin 7), VCC to 3V3 OUT (pin 36), and GND to pin 38. Left button between GP3 (pin 5) and GND (pin 3). Right button between GP2 (pin 4) and GND (pin 3). Micro-USB data cable to the computer.](docs/images/wiring.svg)

## Explore the project

- [Hardware wiring, build instructions, and tests](docs/development.md)
- [How the firmware and host communicate over USB](docs/usb-protocol.md)
- [Transaction signing rules](docs/psbt.md)
- [Roadmap to v1](docs/v1-roadmap.md)
- [Build and verify a release candidate](docs/release-candidates.md)
- [Security policy and reporting](SECURITY.md)

### Deterministic hardware test mode

The [demo walkthrough](docs/development.md#deterministic-hardware-test-mode) exercises the USB signing flow with a sample transaction and no funds.

**Project status.** Testnet v1 candidate. The Pico saves the encrypted wallet after backup verification and asks for the unlock code after reboot. The [hardware checklist](docs/v1-hardware-validation.md) tracks the physical checks required for the release.
