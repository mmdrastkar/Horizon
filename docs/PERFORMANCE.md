# Performance report

## Test environment

Windows build 26300, Intel Core i9-11900H at 2.50 GHz, 16 logical processors, x86-64 GNU Rust 1.100.1 release profile. These are single short runs. Use the lab to compare options on the actual deployment hardware.

## Reproduction

```powershell
cargo build --locked --release -p server --example lab
$bin=(Resolve-Path -LiteralPath 'target\release\examples\lab.exe').Path
foreach ($mode in @('low','balanced','q45','regions','high','four')) {
  $out=Join-Path (Get-Location) "target\lab-$mode.log"
  $err=Join-Path (Get-Location) "target\lab-$mode.err"
  $timer=[Diagnostics.Stopwatch]::StartNew()
  $p=Start-Process -WindowStyle Hidden -FilePath $bin -ArgumentList $mode -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
  $peak=0
  $cpu=0
  while (!$p.WaitForExit(75)) {
    $p.Refresh()
    $peak=[Math]::Max($peak,[double]$p.PeakWorkingSet64)
    $cpu=$p.TotalProcessorTime.TotalSeconds
  }
  $p.WaitForExit()
  $timer.Stop()
  Get-Content -LiteralPath $out,$err
  "peak_MiB=$([Math]::Round($peak/1MB,1)) oneCorePercent=$([Math]::Round(100*$cpu/$timer.Elapsed.TotalSeconds,1)) status=$($p.ExitCode)"
}
```

The PowerShell loop only samples process counters during development. The Rust example generates a 1920 × 1080 synthetic office pattern with a moving 42 × 42 square, creates pairs sequentially, then runs them concurrently for six seconds. Each pair waits for its previous frame to decode and paces against a fixed schedule. It includes scaling, JPEG, authenticated inner TLS with hybrid exchange, two outer TLS connections, the real in-process relay and decoding. There is no display capture, GUI rendering, user input, disk database or WAN delay in this experiment.

Setup is the mean time from starting each offer through both peer notifications, including polling for relay readiness. Latency is the mean elapsed time before generation through decoded-frame delivery. CPU is process CPU time sampled every 75 ms divided by wall time, where 100% represents one logical processor. The final fraction of an interval may be missed. Memory is the sampled peak Windows working set. **Each process includes the relay and all senders and receivers.**

| Mode | Size, quality | Pairs | Frames | FPS per pair | Setup ms | Encode ms | Latency ms | CPU % | Peak MiB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| low | 853 × 480, 45 | 1 | 36 | 5.99 | 24.68 | 9.79 | 13.50 | 8.6 | 16.6 |
| balanced | 1280 × 720, 72 | 1 | 60 | 9.98 | 12.55 | 19.32 | 26.93 | 27.4 | 22.9 |
| q45 | 1280 × 720, 45 | 1 | 60 | 9.99 | 11.47 | 19.14 | 26.85 | 29.0 | 22.9 |
| regions | 1280 × 720, 72 | 1 | 60 | 9.99 | 29.75 | 0.78 | 5.27 | 7.4 | 25.3 |
| high | 1920 × 1080, 88 | 1 | 90 | 14.67 | 12.14 | 45.59 | 61.68 | 89.1 | 36.5 |
| four | 1280 × 720, 72 | 4 | 240 | 9.97 | 19.83 | 20.47 | 29.28 | 111.7 | 60.0 |

| Mode | Mean JPEG bytes | Aggregate JPEG Mbit/s | Relay bytes forwarded, both directions |
|---|---:|---:|---:|
| low | 62,988 | 3.020 | 2,286,086 |
| balanced | 114,698 | 9.160 | 6,913,366 |
| q45 | 96,210 | 7.692 | 5,801,869 |
| regions | 2,703 | 0.216 | 184,807 |
| high | 171,367 | 20.111 | 15,474,127 |
| four | 114,698 | 36.591 | 27,654,653 |

Relay counts include inner TLS and handshakes, excluding outer TLS, TCP and IP overhead. Provision both ingress and egress. The four-pair test moved roughly 37 Mbit/s in each direction at the relay interface. All nine sessions completed with zero reported relay errors, no missing sequences and zero active or waiting sessions after each run. Four simultaneous pairs are the highest measured concurrency here. This is insufficient to estimate maximum server capacity.

An initial calibration run delivered all frames but counted a relay error on shutdown. After one intermittent test failure, shutdown now drains both TLS layers for up to one second. The table reports the second complete suite of measurements, after this change. In the earlier suite four streams averaged 9.99 FPS each and the high preset averaged 14.98 FPS. The 15 FPS high target was not sustained consistently.

## Interpretation

On this small-change workload the single changed rectangle saved about 98% of JPEG bytes at the cost of retaining the previous frame. A whole-screen scroll or video can change nearly every pixel. Full frames remain the default. Delta mode refreshes the whole canvas at startup, after pause, on format changes and after 100 transmitted frames. Cutting quality alone saved about 16% on the balanced test. High quality left limited headroom at 15 FPS.

## Desktop observations

The Windows physical monitor preview reported 2560 × 1600, about 9.9–10 FPS and sampled readback durations of 9.3, 9.6 and 16.7 ms. Two desktop processes idle after a declined connection averaged about 0.51% and 0.50% of a logical processor over six seconds. Working sets were 195.19 and 123.51 MiB and handle counts 417 and 392. Both responded and exited. The higher memory usage deserves GPU and allocation profiling. These samples cannot establish long-term leak freedom.

Remaining measurements include cold startup, real monitor to rendered viewer throughput, actual input-to-photon latency, sustained memory under repeated sessions, high-motion content, weak office hardware, independent relay CPU, packet loss, WAN latency and large-scale concurrency.
