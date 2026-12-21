"""Reject accidental mixing of the two firmware USB identities in CI."""

from pathlib import Path
import sys


def main(directory):
    production = (directory / "pico-ledger").read_bytes()
    harness = (directory / "pico-ledger-ui-harness").read_bytes()
    product_id = b"PICOLEDGER1"
    harness_id = b"PICOLEDGER-UI-1"
    if product_id not in production or harness_id in production or b"PUI1" in production:
        raise SystemExit("Unexpected USB identity or UI test protocol in production firmware")
    if harness_id not in harness or product_id in harness:
        raise SystemExit("Unexpected USB identity in OLED test firmware")
    print("Both firmware binaries carry only their expected USB identity")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
