# Pico Ledger v1 hardware results sheet

Copy this sheet for each candidate and board. Use **Pass**, **Fail** or
**Pending** for every row. If a case fails, include the shortest ordinary
user workflow that showed the failure and the visible error. Keep codes,
recovery words, descriptors and raw wallet files out of the sheet.

| Field | Value |
| --- | --- |
| Test date and tester | |
| Candidate commit and standard UF2 SHA256 | |
| Host CLI SHA256 and OS | |
| Board revision, OLED model and button wiring | |
| USB cable and debug probe, if used | |
| Previous firmware commit and UF2 SHA256 | |
| Bitcoin Core version and network | |

| Check | Result | Observed behavior or evidence |
| --- | --- | --- |
| Setup, digit correction and backup confirmation | Pending | |
| Receive address appears in full on device and matches CLI at indices 0 and 1 | Pending | |
| Three reboots start locked and retain original addresses | Pending | |
| Wrong unlock code rejected | Pending | |
| Restore cancellation leaves empty slot; malformed backup rejected | Pending | |
| Correct restore survives reboot and reproduces original addresses | Pending | |
| Power cut before save | Pending | |
| Power cut during erase | Pending | |
| Power cut during record programming | Pending | |
| Power cut during commit marker programming | Pending | |
| Power cut after successful save | Pending | |
| BOOTSEL upgrade preserves prior wallet | Pending | |
| Review, physical approval and correct returned PSBT | Pending | |
| Refusal and early confirmation yield no signed file | Pending | |
| Close host session while device stays powered, then retry | Pending | |
| USB disconnect during payload or reply, then retry | Pending | |
| Review and Home inactivity each trigger expected lock behavior | Pending | |
| OLED legibility and one action per deliberate button press | Pending | |
| Bitcoin Core testnet4 standard firmware round trip | Pending | |
| Resource measurement, all scenarios below | Pending | |

| Diagnostic build hash/features | Workload and repetitions | Peak heap / budget (bytes) | Peak stack / budget (bytes) | Failed allocations, resets or timeouts |
| --- | --- | --- | --- | --- |
| | Setup, unlock and restore | | | |
| | Small PSBT review and approval | | | |
| | Near-limit PSBT review and approval | | | |
| | Near-limit PSBT refusal and reconnect | | | |

Record the lowest observed heap headroom and the associated case. Leave stack
headroom pending until a physical stack high-water measurement is available.
Record testnet4 mempool acceptance and broadcast status as separate outcomes.

See the [hardware validation runbook](v1-hardware-validation.md) for steps.
