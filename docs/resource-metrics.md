# Measure resources on a Pico 2 W

The optional `resource-metrics` firmware feature logs aggregate heap counters
every ten seconds. These measurements describe the diagnostic build and the
workload exercised on the board.

Enter BOOTSEL on your Pico and build the diagnostic demo firmware.

```sh
nix develop
flash-pico --locked --features test-mode,resource-metrics
```

Use the [deterministic walkthrough](development.md#deterministic-hardware-test-mode)
to set up or unlock the device. Run the synthetic stress test from the
[hardware validation runbook](v1-hardware-validation.md) and open the USB
log port during the run. The signed fixture cannot be broadcast.

Save the outcome of the review and the final `resource heap` line. The logged
values are bytes.

- `peak` is the maximum allocator-reported usage since boot, sampled after
  each successful allocation.
- `capacity` is the backing heap size. The difference between capacity and
  peak is aggregate free space. Fragmentation can limit the next allocation.
- `failed_request` is the largest failed allocation request since boot, or zero.
  A restart or stopped log still counts as a failure even if the last line
  shows zero.

Use the release ELF and its size report to record static RAM use, including
Embassy task storage. The heap counter measures heap allocations. Actual
stack high-water and normal-build headroom remain separate hardware evidence.
Record the firmware commit, feature flags, board revision and fixture size
alongside the result.
