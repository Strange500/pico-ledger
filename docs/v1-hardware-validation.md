# Pico Ledger v1 hardware validation

Run this checklist on a physical Raspberry Pi Pico 2 W with the SSD1306 OLED and
two buttons wired as shown in the [development guide](development.md#hardware).
Use the [results sheet](v1-hardware-results.md) for each candidate and board.
Use a spare or disposable test wallet for recovery, power cuts and upgrades.
Keep recovery words, codes, descriptors and raw wallet files out of the results
sheet, screenshots and public logs.

## Set up the board and host

1. Record the candidate commit, firmware and CLI hashes, board revision,
   operating system and USB cable. Keep the candidate UF2 and the previous
   standard UF2 for the upgrade check.
2. Flash the candidate **standard** UF2 in BOOTSEL mode. Use the standard
   build for backup, recovery, address verification, upgrade and testnet4.
3. Use a matching Linux CLI binary, or build it from the candidate:

   ```bash
   cargo build --locked -p pico-ledger-cli --release --target x86_64-unknown-linux-gnu
   PICO_CLI="$PWD/target/x86_64-unknown-linux-gnu/release/pico-ledger-cli"
   PICO_PORT=/dev/ttyACM1
   "$PICO_CLI" --port "$PICO_PORT" ping
   ```

   Substitute the protocol port that answers `ping`. The other serial
   interface carries firmware logs. Recheck port names after reconnecting.
4. Run the [deterministic USB demo](development.md#deterministic-hardware-test-mode)
   before funding a standard wallet. The deterministic build has a separate
   wallet slot and uses public keys. Its addresses and fixtures are for
   no-funds tests only.

## Setup, reboot and recovery

1. On a board with an empty standard slot, set a disposable eight-digit code
   with a leading zero. Test entering a digit, erasing it, navigating in both
   directions and rejecting mismatched setup entries. Write the 24 numbered
   words in order. At a backup prompt, select a wrong word, then correct it.
   The device should only offer to finish once the required words match.
2. Finish setup and unlock if prompted. From Home, press right to verify a
   receive address. Read all address characters on the OLED and note the
   visible index. Verify that left/right browse addresses and both buttons
   return to Home. Check indices 0 and 1 against the CLI after approving
   descriptor export from Home:

   ```bash
   "$PICO_CLI" --port "$PICO_PORT" export-descriptor wallet-before.desc
   "$PICO_CLI" address wallet-before.desc 0 0
   "$PICO_CLI" address wallet-before.desc 0 1
   ```

3. Remove USB power and reconnect it. Verify the device opens locked,
   rejects a wrong code and unlocks with the original code. Recheck receive
   index 0 and a fresh descriptor export. Repeat for at least three boots.
4. On a spare board with an empty standard slot, choose Restore from Welcome.
   If you only have a board with a saved wallet, keep this case pending and
   continue with the other checks.
   Use left/right to pick each letter or editing action and both buttons to
   accept the choice. Confirm each completed word, then enter the original
   eight-digit code twice on the device. Before completing the correct
   restore, cancel one entry and
   check that setup still starts from Welcome after reboot. Use a word
   substitution with an invalid BIP39 checksum for the rejection check.
   After the correct restore saves, power-cycle and unlock. Compare the
   restored descriptor and both receive addresses to the originals. A valid
   mnemonic with a different code derives a different account, so matching
   the original receive addresses is part of the pass condition.

## Power interruptions and upgrades

- **Before save.** Cut USB power during backup or before completing restore.
  Boot should offer setup again on the previously empty slot.
- **During save.** On a disposable slot with its backup recorded, use a
  controllable power switch to cut power during erase, record programming,
  and commit marker programming. Time the cuts from an observable trigger on
  the save path. A manual cut while a user-facing screen is visible is useful
  additional coverage. Record a stage as pending if you could not verify the
  cut hit it. On reboot expect either fresh setup for an uncommitted record
  or a locked wallet that matches the original addresses after unlock.
  If the device reports a storage error, record the exact message and stop
  using that slot until investigated.
- **After save.** Cut power immediately after the UI shows successful save.
  Reboot must open locked. Confirm the descriptor matches.
- **Upgrade.** With a disposable wallet created in the previous standard
  firmware, record receive index 0, then flash the candidate UF2 over it using
  BOOTSEL. Use the ordinary UF2 copy procedure. Reboot must open locked and
  the original code, descriptor and receive address must still work. Record
  both firmware commits and artifact hashes.

## USB and OLED behavior

With the deterministic fixture on the deterministic firmware, use a new
output filename on each attempt and keep an eye on the OLED.

| Scenario | Expected result |
| --- | --- |
| Review and approve | The OLED shows the whole recipient address, 90,000 sat payment, 9,000 sat verified change and 1,000 sat fee. Holding both buttons for 900 ms on the final screen fills the footer and returns a PSBT with a partial signature. |
| Refuse or approve too early | Press both buttons before the final screen or release either button early on the final screen. The CLI keeps waiting. Left on the first review screen rejects and produces no signed file. |
| Close CLI during review | Stop the waiting CLI while leaving the Pico powered. Approval clears; reconnecting and signing requires a new review. An approval from the abandoned screen must not apply to the retry. |
| Disconnect and reconnect | During a benign send or receive operation, unplug the USB data cable. After reconnect, identify the protocol port and retry. Record whether the interruption also power-cycled the board. To test a live session reset, use the close-CLI case with the Pico powered. |
| Expire review | Wait at least two minutes after the last button press. The device locks and the request yields no signed file. Unlocking and retrying requires a new review. |
| Expire unlocked Home | Leave Home idle for at least one minute. Device locks. Check that the ordinary status/serial workflow remains usable after unlocking. |
| Navigate and hold a button | Check that the previous and current page slide together and that the final review screen slides in vertically. One held press produces one action. Check legibility after each transition, including address wrapping. |
| Receive and work in progress | Quick requests scroll directly to the new receive index. Longer requests show a steady “Deriving address…” status until the result is available. |

If you cannot reliably interrupt a payload transfer or reply on the bench,
mark that timing point pending and record the interruption case you did reach.
Use the recorded timings and [USB protocol](usb-protocol.md#retrying-a-request)
when diagnosing a failure.

## Bitcoin Core 29.0 testnet4 round trip

Use Bitcoin Core 29.0 with a synchronized **testnet4** node and a loaded
wallet called `v1-funder` with spendable testnet4 coins. This wallet funds the
Pico and receives the payment. Use the Pico's **standard** firmware and a
disposable wallet generated on the device. Run this after address and recovery
checks. The Pico CLI prepares the PSBT with this project's required fields.
Bitcoin Core supplies the previous transaction, checks the signed transaction,
finalizes it and broadcasts on testnet4.

Use a fresh private directory and Bash. These commands require `jq` and GNU
`base64`. Keep `PICO_CLI` set to an absolute path.

```bash
set -euo pipefail
mkdir -m 700 pico-v1-testnet4
cd pico-v1-testnet4
node() { bitcoin-cli -testnet4 "$@"; }
funder() { node -rpcwallet=v1-funder "$@"; }
node getblockchaininfo | jq -e '.chain == "testnet4" and .initialblockdownload == false'

"$PICO_CLI" --port "$PICO_PORT" export-descriptor wallet.desc
receive_address=$("$PICO_CLI" address wallet.desc 0 0)
printf '%s\n' "$receive_address"
```

Approve descriptor export on the Pico while the CLI is waiting, then compare
the printed address with every character of receive index 0 on the OLED.
When they match, send the testnet4 payment and wait for confirmation.

```bash
funding_txid=$(funder sendtoaddress "$receive_address" 0.00100000)
```

After the funding transaction confirms, use the same shell:

```bash
funder gettransaction "$funding_txid" | jq -er 'select(.confirmations > 0) | .hex' > previous-tx.hex
funding_vout=$(node decoderawtransaction "$(cat previous-tx.hex)" |
  jq -er --arg address "$receive_address" \
    '[.vout[] | select(.scriptPubKey.address == $address and .value == 0.001) | .n]
      | if length == 1 then .[0] else error("Expected one Pico funding output") end')
node gettxout "$funding_txid" "$funding_vout" | jq -e '.confirmations > 0'
recipient=$(funder getnewaddress "" bech32)
"$PICO_CLI" make-psbt wallet.desc previous-tx.hex "$funding_vout" 0 "$recipient" \
  90000 1000 0 unsigned.psbt
```

If the CLI reports a previous transaction limit, choose another confirmed
funding transaction that fits the [PSBT policy](psbt.md#accepted-policy).
Unlock the Pico if it has timed out. First send `unsigned.psbt` and reject
it on the OLED, then retry with a new output path and approve. Compare the
recipient, 90,000 sat payment, 9,000 sat change, and 1,000 sat fee before approval.

```bash
if "$PICO_CLI" --port "$PICO_PORT" sign unsigned.psbt refused.psbt; then
  echo "Expected the Pico to reject this request" >&2
  exit 1
fi
test ! -e refused.psbt
"$PICO_CLI" --port "$PICO_PORT" sign unsigned.psbt signed.psbt
signed_base64=$(base64 -w 0 signed.psbt)
node decodepsbt "$signed_base64" |
  jq -e '.inputs | (length == 1) and (.[0].partial_signatures | length == 1)'
signed_hex=$(node finalizepsbt "$signed_base64" | jq -er 'select(.complete) | .hex')
node testmempoolaccept "$(jq -cn --arg tx "$signed_hex" '[$tx]')" |
  jq -e '.[0].allowed == true'
node sendrawtransaction "$signed_hex"
```

Run the broadcast command only after all preceding checks succeed. Record
the node version, network, acceptance and broadcast result separately.
The run itself belongs in the results sheet. See the Bitcoin Core 29.0 source
for [network selection](https://github.com/bitcoin/bitcoin/blob/v29.0/src/chainparamsbase.cpp),
[PSBT RPCs](https://github.com/bitcoin/bitcoin/blob/v29.0/src/rpc/rawtransaction.cpp)
and [mempool RPCs](https://github.com/bitcoin/bitcoin/blob/v29.0/src/rpc/mempool.cpp).

## Measure resource headroom

1. Build the candidate with the diagnostic feature and `test-mode` using the
   [resource measurement guide](resource-metrics.md). Start each end-to-end
   measurement from a fresh boot. Record the firmware commit, diagnostic
   features, heap budget, peak heap use and any failed allocation after each
   scenario. Capture the ordinary ELF size evidence for the same revision.
2. Run the small deterministic fixture once. Then generate the stress
   fixture in a fresh directory:

   ```bash
   "$PICO_CLI" test-fixture v1-stress --stress
   wc -c v1-stress/unsigned.psbt
   "$PICO_CLI" --port "$PICO_PORT" sign v1-stress/unsigned.psbt v1-stress/signed.psbt
   ```

   The stress fixture has eight inputs, seven recipients at 100,000 sat each,
   99,000 sat verified change, and a 1,000 sat fee. Its input file is within
   seven bytes of the byte budget after reserving space for signatures. Check
   each amount and address, the fee, any notices, and the final total, then
   approve and capture the measurements.
3. Repeat with refusal and with a host session closed during review. Reboot and
   repeat allowance and rejection to check consistent results. Record separate
   measurements for initialization, unlock and recovery on the standard
   diagnostic build on a disposable standard wallet.
4. Calculate remaining heap bytes using the budget and measured peak.
   Record the number of runs, minimum remaining headroom, any failed
   allocation and any board reset or timeout. This workload exercises
   the configured input and output limits and a near-limit payload. Add other
   supported shapes if they reach different allocation peaks. Keep peak
   physical stack use pending until an aggregate stack high-water
   measurement is available. ELF sizes describe the linked image and static
   allocations.

Flash the standard candidate again before completing the upgrade and
interoperability results sheet.
