# Roadmap to Pico Ledger v1

The target is a documented **testnet v1** with a repeatable Pico 2 W signing
workflow and a verified recovery path. Mainnet readiness requires a separate
scope and independent assessment.

## Candidate status

| Work | Evidence needed before release |
| --- | --- |
| Restore and backup verification | Complete recovery on an empty regular slot and compare receive indices 0 and 1 before and after the restore. |
| Receive address display | Check both indices, full address text and button navigation on the physical OLED. |
| USB, storage, and firmware upgrades | Record request cancellation, power cuts, reboot and a BOOTSEL upgrade in the hardware results sheet. |
| Device memory | Record the diagnostic build's peak heap and any allocation failures. Measure stack high-water separately on an actual Pico. |
| Coordinator interoperability | Complete a regular-firmware Bitcoin Core testnet4 round trip, including finalization and transaction acceptance. |
| Release artifacts | Verify the candidate build, its checksums, and a second clean build. Record the results against the commit being released. |

Use the [hardware runbook](v1-hardware-validation.md),
[results sheet](v1-hardware-results.md) and
[candidate build guide](release-candidates.md). See the
[threat model](security/threat-model.md) for the scope of the guarantees.

## Starting baseline

The roadmap was initially based on `main` at `72e0f98`.

- Rust core, Pico firmware, and host CLI are separate. The device reviews a
  validated PSBT and requires two-button approval before signing.
- Encrypted wallet entropy is stored in a reserved flash sector. A reboot
  starts locked. The device cannot restore from recovery words if flash is lost.
- CI runs host tests, formatting, Clippy, firmware builds, and short fuzzing
  campaigns. Host tests and cross-builds do not establish hardware behavior.
- The supported signing policy is deliberately narrow: testnet BIP84 account
  zero, native P2WPKH, PSBT v0, full previous transactions, and bounded size and
  counts. See [PSBT policy](psbt.md).
- Physical power-cycle, USB recovery, OLED/button interaction and complete
  coordinator round trips remain open in [verification](../memory/verification.md).

## P0: recoverable wallet

1. **On-device restore.** Enter 24 recovery words and the exact BIP39
   passphrase using the device controls; validate the mnemonic and save the
   encrypted wallet. Design the small-screen entry flow before implementation.
   Never display or log secrets on the host. A reset/replacement flow must have
   explicit confirmation and a documented effect on the existing wallet.
2. **Verify backups.** Ask users to confirm selected recovery words during
   setup and explain that the eight-digit code is also the BIP39 passphrase.
   A different code creates a different wallet, so a valid mnemonic alone
   cannot detect a mistyped passphrase.
3. **Prove recovery.** On physical hardware, create a wallet, record a receive
   address, restore on a fresh device or erased slot, and compare the same
   derivation path and address. Repeat with synthetic data after power loss.

Exit: a user can recover signing capability from a verified backup and the
documentation explains the code, derivation path, and recovery limitations.

## P0: physical reliability and security boundary

1. Define a threat model covering untrusted USB hosts, stolen devices, flash
   extraction, firmware replacement, physical access, and recovery. State the
   guarantees and limitations of the Pico 2 W hardware. Publish a reporting
   path in `SECURITY.md`.
2. Validate entropy generation and initialization on the actual board, and
   document the TRNG assumptions and failure behavior. Review key lifecycle,
   flash encryption, debug access, and realistic protection against offline
   guessing of the eight-digit code. Decide what guarantees v1 can support.
3. Exercise power loss before, during, and after flash writes; boot after
   corruption; repeated power cycles; USB disconnects during payload transfer,
   review, and response; lock and cancellation races; and both buttons and OLED
   on real hardware. Record device revision, firmware commit, steps and results.
4. Measure peak heap and stack under maximum supported PSBTs, including USB
   buffering, previous transactions, display state and signing. Adjust limits or
   memory use and demonstrate that failures are safe and understandable.

Exit: documented threat model, reproducible hardware results, measured resource
headroom, and resolved release-blocking failures. Hardware fault injection and
side-channel resistance require a separate explicit scope and assessment.

## P0: usable end-to-end signing

1. Complete a real testnet coordinator round trip: export the descriptor,
   verify a receiving address on device, create a supported PSBT, review each
   recipient and fee, approve, return the partially signed PSBT, and finalize
   and broadcast it with the coordinator. Repeat rejection, lock and retry.
2. Add a device-side receive-address display and verification flow. A host-only
   derived address cannot by itself be verified on the device. Clarify supported
   testnet network variants and coordinator setup.
3. Improve error messages for unsupported PSBT versions, metadata, scripts,
   full previous transactions and size limits. Document tested coordinator
   versions and exact settings, including the CLI builder's one-input limit.
4. Review the small-screen transaction UX: complete addresses, outputs and
   change, total, fee, lock conditions, and explicit final approval. Test on
   hardware with actual users and include refusal and timeout scenarios.

Exit: a documented coordinator and a physical Pico complete the full testnet
workflow, including independently checked receive address and rejection.

## P1: development and release workflow

1. Add dependency advisory and license/source policy checks and secret scanning
   to CI. Record tool versions and the response to findings.
2. Keep the five fuzz smoke targets and longer scheduled checks. The host
   signing harness now checks refusal and the accepted review. The board
   runbook covers physical approval and cancellation.
3. Publish host coverage by component as a diagnostic, with the firmware and
   hardware exclusions stated. Prioritize untested behavior over a global score.
4. Make release builds reproducible: pin and document toolchains and inputs,
   verify clean builds from a fresh checkout, publish checksums and test
   artifacts. Investigate firmware authenticity and safe update/recovery for
   this board before claiming secure boot or rollback protection.
5. Add a release checklist covering CI, actual hardware matrix, recovery,
   coordinator interoperability, known issues and user-facing instructions.
   Request independent review of the firmware and its threat model.

Exit: checks run automatically, release artifacts can be rebuilt and verified,
and the release notes identify tested hardware and known limitations.

## P2: product improvements and explicit choices

- Decide whether to support additional networks, script types, PSBT versions,
  accounts, multisig or larger transactions based on user needs and resource
  measurements. Each expands the validation and interoperability surface.
- Improve receive-address navigation, wallet reset, error recovery and
  accessibility on the two-button OLED. Consider a more convenient host UI
  after a reliable CLI round trip exists.
- Consider formal verification of isolated state transitions and hardware
  security measures only after specifying the property and platform constraints.

## Release gate

Release testnet v1 only when all P0 exit criteria are met, no unresolved
release-blocking findings remain, the supported workflow is demonstrated on
physical hardware, and the published release includes recovery instructions,
known limitations, and verification evidence. Track mainnet readiness as a
separate milestone with its own acceptance criteria and independent review.
