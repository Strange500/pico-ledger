# Project context

Pico Ledger is a Bitcoin testnet hardware signer for the Raspberry Pi Pico 2 W. The RP2350 firmware uses Embassy, a 128 × 64 SSD1306 OLED, and two active-low buttons. GP3 is left and GP2 is right.

| Area | Source |
| --- | --- |
| Hardware wiring, flashing, and development | [README](../README.md) |
| Portable wallet, PSBT validation, and UI | [Core crate](../crates/core/src/lib.rs) |
| Buttons, display, USB, and signer tasks | [Firmware tasks](../src/tasks/mod.rs) |
| Host commands and deterministic fixture | [CLI](../crates/host/src/main.rs) and [fixture builder](../crates/host/src/psbt_builder.rs) |
| PSBT signing policy and host protocol | [PSBT policy](../docs/psbt.md) and [USB protocol](../docs/usb-protocol.md) |

The host prepares or imports a binary PSBT v0. The device validates and displays it, then returns a partially signed PSBT after physical approval. The optional watch-only descriptor export has its own confirmation.
