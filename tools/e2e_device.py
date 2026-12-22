"""Guide the physical-button smoke test after flashing deterministic firmware."""

import argparse
from pathlib import Path
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli")
    parser.add_argument("verifier")
    parser.add_argument("port")
    args = parser.parse_args()
    client = [args.cli, "--port", args.port]
    with tempfile.TemporaryDirectory(prefix="pico-ledger-device-") as directory:
        fixture = Path(directory) / "fixture"
        source = fixture / "unsigned.psbt"
        signed = fixture / "signed.psbt"
        subprocess.run([args.cli, "test-fixture", fixture], check=True)
        input("Complete setup or unlock code 00000000, then press Enter. ")
        subprocess.run([*client, "ping"], check=True, timeout=10)
        output = [*client, "sign", source, signed]
        with subprocess.Popen(output) as request:
            try:
                print("Review the amount and complete address for the recipient and change, then the fee and any notices.")
                input("On the final screen, start holding both buttons and release one early. Then press Enter here. ")
                if request.poll() is not None or signed.exists():
                    raise RuntimeError("The signing request ended during the early-release check")
                print("PASS early release left the request pending")
                print("Now hold both buttons until the Pico shows the checkmark.")
                if request.wait(timeout=45) != 0:
                    raise RuntimeError("The physical signing request failed")
            finally:
                if request.poll() is None:
                    request.terminate()
                    request.wait(timeout=5)
        subprocess.run([args.verifier, source, signed], check=True, timeout=10)
        print("Press Right on the Pico to return home.")
        input("When ready, press Enter to start the rejection check. ")
        rejected = fixture / "rejected.psbt"
        print("Cancel with Left on the first review page.")
        result = subprocess.run(
            [*client, "sign", source, rejected], capture_output=True, timeout=45,
        )
        if result.returncode == 0 or rejected.exists() or b"Transaction rejected on device" not in result.stderr:
            raise RuntimeError(f"Expected explicit device rejection, received {result.stderr!r}")
        print("PASS device rejection produced no signed file")


if __name__ == "__main__":
    main()
