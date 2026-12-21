{
  description = "pico-ledger — RP2350 (Pi Pico 2) Rust embedded development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # Provides rustc/cargo with the thumbv8m.main-none-eabihf cross target bundled.
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = {
    self,
    nixpkgs,
    rust-overlay,
    flake-utils,
    ...
  }:
    flake-utils.lib.eachDefaultSystem (
      system: let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [rust-overlay.overlays.default];
        };

        # Stable Rust with the Pi Pico 2 (Cortex-M33) target installed.
        toolchain = pkgs.rust-bin.stable.latest.default.override {
          targets = ["thumbv8m.main-none-eabihf"];
        };

        # Firmware built through Nix. `.cargo/config.toml` supplies the
        # thumbv8m.main-none-eabihf target + flip-link linker, so a plain
        # `cargo build --release` suffices.
        #
        # NOTE: building fetches crates from crates.io, which is unreachable
        # under the default sandbox, so `nix build` must run with
        # `--impure` / `NIX_CONFIG="sandbox = false"` (see `.github/workflows/flake.yml`).
        # Day-to-day: `nix develop -c cargo build`.
        firmware = pkgs.stdenv.mkDerivation {
          pname = "pico-ledger";
          version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter = name: type:
              !(builtins.elem (baseNameOf (toString name))
                ["target" ".github" ".git"]);
          };
          nativeBuildInputs = [toolchain pkgs.llvmPackages.clang-unwrapped pkgs.flip-link];
          buildPhase = ''
            # Nix builds run with an unwritable HOME; give cargo a writable home.
            export CARGO_HOME="$(pwd)/.cargo-home"
            cargo build --release --target thumbv8m.main-none-eabihf
          '';
          installPhase = ''
            mkdir -p "$out/bin"
            cp target/thumbv8m.main-none-eabihf/release/pico-ledger "$out/bin/pico-ledger.elf"
          '';
          meta = {
            description = "pico-ledger RP2350 firmware (ELF)";
            platforms = ["x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin"];
          };
        };
        flash-script = pkgs.writeShellScriptBin "flash-pico" ''
          set -euo pipefail
          export PATH="${pkgs.lib.makeBinPath [toolchain pkgs.llvmPackages.clang-unwrapped pkgs.flip-link pkgs.picotool pkgs.util-linux pkgs.coreutils]}:$PATH"

          echo "== 1. Building release firmware =="
          cargo build --release --target thumbv8m.main-none-eabihf "$@"

          echo "== 2. Converting ELF to RP2350 UF2 =="
          ELF_PATH="target/thumbv8m.main-none-eabihf/release/pico-ledger"
          UF2_PATH="target/thumbv8m.main-none-eabihf/release/pico-ledger.uf2"
          picotool uf2 convert -t elf "$ELF_PATH" "$UF2_PATH" --family rp2350-arm-s

          echo "== 3. Locating RP2350 device =="
          MOUNT_POINT=$(findmnt -rn -o TARGET -S LABEL=RP2350 2>/dev/null || true)
          if [ -z "$MOUNT_POINT" ]; then
            if [ ! -e "/dev/disk/by-label/RP2350" ]; then
              echo "Error: RP2350 device not found in BOOTSEL mode." >&2
              echo "Please connect your Raspberry Pi Pico 2 while holding down the BOOTSEL button." >&2
              exit 1
            fi
            echo "Mounting RP2350 volume..."
            UDISKSCTL=$(command -v udisksctl || echo "${pkgs.udisks2}/bin/udisksctl")
            "$UDISKSCTL" mount -b /dev/disk/by-label/RP2350 >/dev/null
            MOUNT_POINT=$(findmnt -rn -o TARGET -S LABEL=RP2350 2>/dev/null || true)
          fi

          if [ -z "$MOUNT_POINT" ] || [ ! -d "$MOUNT_POINT" ]; then
            echo "Error: Failed to determine mount point for RP2350." >&2
            exit 1
          fi

          echo "Mounted at: $MOUNT_POINT"
          echo "== 4. Copying UF2 firmware to Pico 2 =="
          cp "$UF2_PATH" "$MOUNT_POINT/"
          sync

          echo "Success! The Pico 2 is now flashing and rebooting."
        '';

        e2e-ui = pkgs.writeShellScriptBin "e2e-ui" ''
          set -euo pipefail
          export PATH="${pkgs.lib.makeBinPath [toolchain pkgs.llvmPackages.clang-unwrapped pkgs.flip-link pkgs.picotool pkgs.coreutils]}:$PATH"
          flash_dir="$(mktemp -d)"
          trap 'rm -rf -- "$flash_dir"' EXIT
          target_dir="$PWD/target"
          cargo build --locked --release -p pico-ledger-ui-harness --target-dir "$target_dir" \
            --target thumbv8m.main-none-eabihf
          picotool uf2 convert -t elf \
            "$target_dir/thumbv8m.main-none-eabihf/release/pico-ledger-ui-harness" \
            "$flash_dir/pico-ledger-ui-harness.uf2" --family rp2350-arm-s
          echo "Put the Pico in BOOTSEL mode now, then press Enter. Unplug other BOOTSEL devices."
          IFS= read -r
          picotool load -v -x "$flash_dir/pico-ledger-ui-harness.uf2"
          ${pkgs.python3.withPackages (ps: [ps.pyserial])}/bin/python3 tools/e2e_ui.py "$@"
        '';

        e2e-device = pkgs.writeShellScriptBin "e2e-device" ''
          set -euo pipefail
          if [ "$#" -ne 1 ]; then
            echo "Usage: nix run .#e2e-device -- /dev/ttyACM1" >&2
            exit 2
          fi
          export PATH="${pkgs.lib.makeBinPath [toolchain pkgs.llvmPackages.clang-unwrapped pkgs.flip-link pkgs.gnused]}:$PATH"
          host_target="$(rustc -vV | sed -n 's/^host: //p')"
          cargo build --locked --release -p pico-ledger-cli --target "$host_target" \
            --target-dir "$PWD/target" --bin pico-ledger-cli --example verify_fixture
          echo "Use a bench Pico. Put it in BOOTSEL mode, then press Enter to flash test-mode."
          IFS= read -r
          CARGO_TARGET_DIR="$PWD/target" ${flash-script}/bin/flash-pico --locked --features test-mode
          ${pkgs.python3}/bin/python3 tools/e2e_device.py \
            "$PWD/target/$host_target/release/pico-ledger-cli" \
            "$PWD/target/$host_target/release/examples/verify_fixture" "$1"
        '';

        watch-script = pkgs.writeShellScriptBin "watch-logs" ''
          set -euo pipefail
          export PATH="${pkgs.lib.makeBinPath [pkgs.tio pkgs.coreutils]}:$PATH"

          echo "Waiting for Pico USB serial port (/dev/ttyACM*)..."
          for i in $(seq 1 50); do
            DEVICE=$(ls /dev/ttyACM* 2>/dev/null | head -n 1 || true)
            if [ -n "$DEVICE" ] && [ -e "$DEVICE" ]; then
              break
            fi
            sleep 0.1
          done

          if [ -z "$DEVICE" ] || [ ! -e "$DEVICE" ]; then
            echo "Error: Timed out waiting for /dev/ttyACM*." >&2
            echo "Make sure your Raspberry Pi Pico is connected and powered." >&2
            exit 1
          fi

          echo "== Connected to $DEVICE (press Ctrl+T then q to exit) =="
          exec tio "$DEVICE"
        '';

        flash-watch-script = pkgs.writeShellScriptBin "flash-watch" ''
          set -euo pipefail
          export PATH="${pkgs.lib.makeBinPath [flash-script watch-script]}:$PATH"

          flash-pico "$@"
          echo ""
          watch-logs
        '';
      in {
        packages.default = firmware;
        packages.flash-pico = flash-script;
        packages.flash-watch = flash-watch-script;
        packages.watch-logs = watch-script;

        apps.default = {
          type = "app";
          program = "${flash-watch-script}/bin/flash-watch";
        };
        apps.e2e-ui = {
          type = "app";
          program = "${e2e-ui}/bin/e2e-ui";
        };
        apps.e2e-device = {
          type = "app";
          program = "${e2e-device}/bin/e2e-device";
        };
        apps.flash = {
          type = "app";
          program = "${flash-script}/bin/flash-pico";
        };
        apps.flash-pico = {
          type = "app";
          program = "${flash-script}/bin/flash-pico";
        };
        apps.flash-watch = {
          type = "app";
          program = "${flash-watch-script}/bin/flash-watch";
        };
        apps.watch = {
          type = "app";
          program = "${watch-script}/bin/watch-logs";
        };
        apps.watch-logs = {
          type = "app";
          program = "${watch-script}/bin/watch-logs";
        };
        apps.logs = {
          type = "app";
          program = "${watch-script}/bin/watch-logs";
        };
        devShells.default = pkgs.mkShell {
          name = "pico-ledger-dev";
          packages = [
            toolchain
            pkgs.llvmPackages.clang-unwrapped
            pkgs.flip-link
            pkgs.probe-rs-tools
            pkgs.picotool
            pkgs.tio
            flash-script
            flash-watch-script
            watch-script
          ];

          # The `.cargo/config.toml` supplies the linker + memory layout link-args;
          # do NOT set RUSTFLAGS here — it overrides them and breaks flip-link.
          CARGO_BUILD_TARGET = "thumbv8m.main-none-eabihf";

          shellHook = ''
            echo "pico-ledger dev shell ready."
            echo "  target:      $CARGO_BUILD_TARGET"
            echo "  build:       cargo build"
            echo "  flash & log: flash-watch                  (flashes and attaches live USB logs)"
            echo "  flash:       flash-pico                   (builds, converts, mounts, flashes Pico 2)"
            echo "  logs:        watch-logs                   (streams live USB serial logs via tio)"
            echo "  probe:       probe-rs run --chip RP235x   (over SWD probe)"
            rustc --version 2>/dev/null && cargo --version 2>/dev/null
          '';
        };
      }
    );
}
