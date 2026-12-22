"""Exercise the OLED test firmware on a connected Pico. Run from the repository root."""

import argparse
from dataclasses import dataclass
from pathlib import Path
import struct
import sys
import time

import serial
from serial.tools import list_ports

IDENTITY = (0xC0DE, 0xCB01, "PICOLEDGER-UI-1")
MAGIC = b"PUI1"
HEADER = struct.Struct("<4sIQB")
PBM_HEADER = b"P4\n128 64\n"
FRAME_BYTES = 1024
REFERENCES = Path("crates/core/tests/oled_snapshots/regular")
INVERT = bytes(range(255, -1, -1))


@dataclass(frozen=True)
class Frame:
    number: int
    time_ms: int
    ready: bool
    pixels: bytes

    @property
    def pbm(self):
        return PBM_HEADER + self.pixels.translate(INVERT)


def find_port(seconds=15):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        matches = [
            p.device for p in list_ports.comports()
            if (p.vid, p.pid, p.serial_number) == IDENTITY
        ]
        if len(matches) > 1:
            raise RuntimeError("Connect exactly one Pico Ledger OLED test device")
        if matches:
            return matches[0]
        time.sleep(0.1)
    raise RuntimeError("OLED test firmware did not enumerate")


def read_exact(connection, size):
    data = connection.read(size)
    if len(data) != size:
        raise RuntimeError(f"USB response truncated ({len(data)} of {size} bytes)")
    return data


class Harness:
    def __init__(self, connection, report):
        self.connection = connection
        self.report = report
        self.last = None
        self.trace = {}
        self.connection.write(b"P")
        if read_exact(self.connection, len(MAGIC)) != MAGIC:
            raise RuntimeError("Unexpected USB protocol; expected the OLED test firmware")
        self.connection.write(b"?")
        if read_exact(self.connection, 1) != b"E":
            raise RuntimeError("Unexpected acceptance of an unknown command")

    def snapshot(self):
        self.connection.write(b"S")
        data = read_exact(self.connection, HEADER.size + FRAME_BYTES)
        magic, number, time_ms, ready = HEADER.unpack_from(data)
        if magic != MAGIC or ready not in (0, 1):
            raise RuntimeError("Invalid OLED snapshot header")
        self.last = Frame(number, time_ms, bool(ready), data[HEADER.size:])
        return self.last

    def send(self, command):
        self.connection.write(command)
        if read_exact(self.connection, 1) != b"K":
            raise RuntimeError(f"Test firmware rejected command {command!r}")

    def wait(self, name, predicate, *, after=0, seconds=4):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            frame = self.snapshot()
            if frame.number > after:
                self.trace[frame.number] = frame
                if predicate(frame):
                    self.save(name, frame)
                    return frame
            time.sleep(0.008)
        raise RuntimeError(f"Timed out waiting for {name}")

    def expected(self, name, after=0):
        bitmap = (REFERENCES / f"{name}.pbm").read_bytes()
        return self.wait(name, lambda frame: frame.ready and frame.pbm == bitmap, after=after)

    def save(self, name, frame):
        if self.report:
            (self.report / f"{name}.pbm").write_bytes(frame.pbm)

    def move(self, command, destination, start):
        self.trace.clear()
        self.send(command)
        final = self.expected(destination, start.number)
        moving = sum(
            not frame.ready and frame.pixels not in (start.pixels, final.pixels)
            for frame in self.trace.values()
        )
        if moving == 0:
            raise RuntimeError(f"No intermediate OLED frame observed before {destination}")
        print(f"PASS {destination} ({moving} intermediate frames observed)")
        if self.report:
            self.trace_report(f"{destination}-{start.number:04}")
        return final

    def trace_report(self, name):
        lines = ["update,pico_time_ms,ready"]
        for frame in self.trace.values():
            lines.append(f"{frame.number},{frame.time_ms},{int(frame.ready)}")
        (self.report / f"{name}.csv").write_text("\n".join(lines) + "\n")

    def run(self):
        home = self.expected("home")
        self.send(b"R")
        receive = self.expected("receive", home.number)
        self.send(b"B")
        home = self.expected("home", receive.number)
        print("PASS receive and return home")

        self.send(b"T")
        recipient = self.expected("review-recipient", home.number)
        address = self.move(b"R", "review-recipient-address", recipient)
        page = self.move(b"L", "review-recipient", address)
        for name in ("review-recipient-address", "review-change", "review-change-address",
                     "review-fee", "review-notices", "review-confirm"):
            page = self.move(b"R", name, page)
        notices = self.move(b"L", "review-notices", page)
        confirm = self.move(b"R", "review-confirm", notices)

        self.send(b"H")
        partial = self.wait(
            "hold-progress", lambda frame: frame.ready and any(frame.pixels[-16:]),
            after=confirm.number,
        )
        cleared = self.expected("review-confirm", partial.number)
        print("PASS early release clears the hold bar")

        self.send(b"Y")
        self.wait("hold-complete-progress", lambda frame: frame.ready and any(frame.pixels[-16:]),
                  after=cleared.number)
        signed = self.expected("signed", cleared.number)
        self.send(b"R")
        self.expected("home", signed.number)
        print("PASS completed hold, simulated approval and return home")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path, help="new directory for OLED PBM and cadence CSV reports")
    args = parser.parse_args()
    harness = None
    try:
        if args.report:
            args.report.mkdir()
        with serial.Serial(find_port(), timeout=1, write_timeout=1, exclusive=True) as connection:
            harness = Harness(connection, args.report)
            harness.run()
    except (OSError, RuntimeError) as error:
        if harness is not None and harness.last:
            harness.save("failure-last-frame", harness.last)
        print(f"FAIL {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
