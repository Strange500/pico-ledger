# Project context

Pico Ledger is a Bitcoin testnet hardware signer for the Raspberry Pi Pico 2 W. The RP2350 firmware uses Embassy, a 128 × 64 SSD1306 OLED, and two active-low buttons. GP3 is left and GP2 is right.

| Area | Source |
| --- | --- |
| Hardware wiring, flashing, and development | [Wiring diagram](../README.md#wire-the-pico) and [development guide](../docs/development.md#hardware) |
| Portable wallet, PSBT validation, and UI | [Core crate](../crates/core/src/lib.rs) |
| Buttons, display, USB, and signer tasks | [Firmware tasks](../src/tasks/mod.rs) |
| Host commands and deterministic fixture | [CLI](../crates/host/src/main.rs) and [fixture builder](../crates/host/src/psbt_builder.rs) |
| Testnet v1 scope, pending release checks and artifacts | [v1 roadmap](../docs/v1-roadmap.md) and [candidate build guide](../docs/release-candidates.md) |
| Device trust assumptions and reporting | [Threat model](../docs/security/threat-model.md) and [security policy](../SECURITY.md) |
| PSBT signing policy and host protocol | [PSBT policy](../docs/psbt.md) and [USB protocol](../docs/usb-protocol.md) |

The host prepares or imports a binary PSBT v0. The device validates and displays it, then returns a partially signed PSBT after physical approval. The optional watch-only descriptor export has its own confirmation.

The firmware saves encrypted wallet entropy to a reserved flash sector after the user verifies the backup. Reboot opens the lock screen with the saved wallet. Restore is available on an empty slot in the regular build using the original 24 English words and eight-digit code. A watch-only descriptor cannot restore signing keys. See the [backup and recovery check](../docs/development.md#backup-and-recovery-check).

The [README](../README.md) is the portfolio overview. Its OLED screenshots are software renders from the firmware UI using the deterministic demo fixture. Keep detailed hardware, flashing, and test instructions in the [development guide](../docs/development.md).
