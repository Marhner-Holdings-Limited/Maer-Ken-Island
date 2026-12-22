# Benchmarks

Every number here is measured on the real regional paths; nothing is estimated.

## Repeatable baseline

```bash
cargo build --release -p island
target/release/island_bench --ticks 1000 --dt 60 --tmp target/bench --compare-threads
target/release/island_bench --ticks 120 --people 5000 --tmp target/bench      # a populated island
```

`--tmp` must be on a real disk: `/tmp` is often RAM-backed, which hides disk time and competes with
the memory being measured. The output is JSON: `bootstrap_ms`, `ticks_per_second`,
`simulated_days_per_real_minute`, `subsystem_ms` (humans, households, hourly physics, six-hourly
ecology, human-store cadence), `snapshot_bytes`, `save_ms`, `load_ms`, a check that the snapshot
round-trips to the same state hash, `human_store_sync_ms`, `peak_rss_bytes` (`VmHWM`, Linux),
`threads` and, with `--compare-threads`, the single-thread against all-cores speedup.
`spin_up_years` and `spin_up_seconds` are the scenario's own deep-time spin-up, which `bootstrap_ms`
includes; `spin_up_1000y_seconds` scales it to 1,000 years (null when the scenario spins up
none). On 2026-10-14 the full island took 10.8 s for 1,000 years on 8 threads.

Wall-clock numbers depend on what else the machine is doing; on the shared development machine
they vary by 10-50% between runs, and a one-off I/O stall once added 8 s to a 3 s run. Repeat a
measurement before trusting a single figure. Peak memory is the stable column.

## Files

| File | What |
|---|---|
| `2026-10-08-regional-baseline.json` | the `island_bench` baseline for the default island, two founders |
| `2026-12-03-hybrid-release-baseline.json` | post-hybrid release `island_bench` baseline (`12 km / 2 km`, 14 inhabitants, 1000 ticks, `--compare-threads`, `709 MiB` `VmHWM`) |
| `2026-12-03-hybrid-populated-200.json` | post-hybrid populated `island_bench` run (`12 km / 2 km`, 214 inhabitants, 120 ticks, `741 MiB` `VmHWM`) |
| `island_week.md` | one simulated week and one simulated year of the founders |
| `island_population.md` | 200 to 5,000 people: time, memory, snapshots, the human store |
| `island_snapshot.md` | snapshot size and time (see the compression note in `island_population.md`) |
| `phase2_physical.md` | the island physics alone |
| `humans_population.md` | the human runtime alone |

## Concurrent participant and spectator reads

On Linux, use the SDK environment from the installed-backend CI job and run

```bash
cargo build --locked --release -p island --bin island
cargo build --locked -p mk_civilisation
python scripts/test-participant-island.py --benchmark
```

The optional benchmark runs after the credential restore drill. It starts an MCP
stdio client for Bob, uses Alice's rotated credential for REST and reads the
public island view with a separate spectator credential. Each path schedules
60 reads at 250 ms intervals over 15 seconds. Latencies include transport and
decoding. The report uses nearest-rank percentiles, checks each identity and
spectator redaction, requires advancing simulation time and aborts on any failed
read. Peak memory is the island process high-water mark since startup. Use
`island_bench` for tick timing and snapshot size.

This measures a short loopback burst. The gateway defaults to 120 requests
per IP with two tokens replenished per second across both participant clients.
In a preliminary run, adding the account isolation drill immediately after the
burst triggered a shared-IP 429 on Bob's command. The final procedure measures
the burst on the restored gateway after testing per-account throttling on the
original gateway. Do not extrapolate to sustained traffic, command throughput,
TLS latency or maximum population.

[Recorded local run](participant-read-burst.json) on the four-CPU cloud
workspace with a release island, debug gateway and default scenario at 600x.
The test completed 180 reads in 15.001 seconds as the spectator clock advanced
140 ticks. Other Rust tests were building concurrently.

## Sustained mixed traffic

Use the same build and SDK setup, then run the drill with `--benchmark-mixed`.
For roughly three minutes, it schedules a read every two seconds on each of
REST, MCP and the spectator view while the simulation runs at 120×. Each
twelve-second round sends a one-cent REST transfer and then returns it through
MCP after the first transfer settles. The client checks each transfer's
canonical outcome. Transfer latency includes polling at half-second intervals.
The run uses default gateway peer limits and fails on rejected requests,
unapplied transfers or a stalled spectator clock.

The measurement describes this workload on loopback with two participants.
It leaves maximum throughput, larger populations and TLS latency unmeasured.

The [recorded run](participant-mixed-traffic.json) completed 270 reads and
30 applied transfers in 178.006 seconds. The release island and debug gateway
ran together on the four-CPU workspace. Read p95 ranged from 3.302 ms for the
spectator projection to 8.129 ms for MCP. Transfer p95 was below 515 ms
on both paths, including the receipt polling interval.
