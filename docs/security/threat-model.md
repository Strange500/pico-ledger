# Pico Ledger testnet v1 threat model

Pico Ledger is a USB signer for Bitcoin test networks on a Pico 2 W. The
firmware, the device buttons and OLED, and the written backup are trusted.
The host software and inputs from USB are outside that trust boundary.
Testnet v1 assumes the user has physical custody of the hardware and flashes
firmware obtained from a source they trust.

| Area | Expected behavior | Release evidence |
| --- | --- | --- |
| Transaction review | The device independently validates the PSBT, displays each destination and amount and the total fee, then signs the exact transaction only after the final two-button action. | Host tests and an on-device round trip, including rejection. |
| Request lifecycle | An abandoned USB session, cancelled review, or device lock clears its pending approval. Each retry starts a new review. | Host state tests and physical cancellation, timeout, and retry checks. |
| Receive address | The device derives and displays its receive address and index. The user compares the full address with the coordinator before funding. | Compare multiple indices on a physical Pico with the watch-only descriptor. |
| Backup and recovery | The backup contains 24 words and the exact code, which is also the BIP39 passphrase. Reboot starts locked. Restoring those inputs recovers the same account. | Host regression tests and restore on an empty slot followed by an address check. |
| Storage interruption | A saved wallet reopens locked. An incomplete first save leaves a usable setup path or a committed wallet. A corrupt committed record is reported. | Physical power-cycle and interrupted-save evidence. |
| Resource limits | Requests follow the documented PSBT size and count limits. The release must handle supported inputs within the Pico's measured RAM budget. | Host checks and board measurements for a representative large transaction. |

Firmware uses the RP2350 TRNG for wallet creation and operation randomness.
The deterministic demo uses public wallet material and a separate flash slot.
The release procedure checks the regular build and keeps demo images labelled
separately. Addresses derived from the demo must stay unfunded.

The Pico 2 W design uses encrypted flash storage and an eight-digit code.
The project has no secure element and makes no guarantee against physical
access to flash, debug or firmware replacement. Its memory cleanup is best
effort, as described in the [PSBT policy](../psbt.md#core-api--trust-boundary).
An offline signer also cannot determine whether a transaction is confirmed
or an output is still unspent. Testnet v1 assumes a trusted firmware image,
an independently verified backup, and test coins only.

The [v1 roadmap](../v1-roadmap.md) tracks required evidence and separates
device test results from host-only verification.
