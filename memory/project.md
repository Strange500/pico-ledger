# Project context

Pico Ledger is a Bitcoin testnet hardware signer for the Raspberry Pi Pico 2 W. The RP2350 firmware uses Embassy, a 128 × 64 SSD1306 OLED, and two active-low buttons. GP3 is left and GP2 is right.

| Area | Source |
| --- | --- |
| Hardware wiring, flashing, and development | [Development guide](../docs/development.md) |
| Portable wallet, PSBT validation, and UI | [Core crate](../crates/core/src/lib.rs) |
| Buttons, display, USB, and signer tasks | [Firmware tasks](../src/tasks/mod.rs) |
| Host commands and deterministic fixture | [CLI](../crates/host/src/main.rs) and [fixture builder](../crates/host/src/psbt_builder.rs) |
| PSBT signing policy and host protocol | [PSBT policy](../docs/psbt.md) and [USB protocol](../docs/usb-protocol.md) |

The host prepares or imports a binary PSBT v0. The device validates and displays it, then returns a partially signed PSBT after physical approval. The optional watch-only descriptor export has its own confirmation.

The firmware stores the encrypted wallet in RAM. Reboot starts setup with a fresh wallet, and the firmware has no restore screen. A watch-only descriptor cannot restore signing keys. Use the synthetic fixture for USB validation and see the [recovery policy](../docs/psbt.md#network-and-recovery-compatibility) for the backup requirements.

The [README](../README.md) is the portfolio overview. Its OLED screenshots are software renders from the firmware UI using the deterministic demo fixture. Keep wiring, flashing, and test commands in the [development guide](../docs/development.md).
