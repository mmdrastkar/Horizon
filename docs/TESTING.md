# Verification record

## Horizon 0.2.1

On Windows x64 GNU, `cargo test --workspace --release --locked --offline` passed 31 tests (9 desktop, 13 core and 9 server). Formatting and Clippy with warnings denied passed. Tests include panorama seam regression, session panel rendering, bounded local reports and file saves, Wake-on-LAN packet construction, JPEG snapshot decoding, malformed chunks, explicit acceptance, managed sharing restrictions, schema migration, role changes, device moves, and a real loopback TLS relay transfer of 65,537 synthetic bytes. The VNC tests use an in-process protocol peer to check approval, rejection of insecure negotiation, ignored pointer events and raw region output. No independent VNC client was tested.

The four-pair loopback lab delivered 240 synthetic frames over six seconds with four clean completions and zero relay errors. This is a short local test. Physical wake, WAN operation, third-party viewer compatibility, and two-person use of the new session controls still need independent trials.

The final unsigned x64 installer was exercised in a fresh temporary folder. The desktop-only installation matched the release executable, opened a responsive Horizon window and contained no server. Adding the optional component installed the expected server binary and guide. The packaged server returned a healthy response to a pinned HTTPS probe on loopback and shut down via its console. Uninstall removed both executables and the test registration.

## Earlier Windows workspace checks (0.1.0)

The available stable toolchain was Rust 1.100.1 for x86_64-pc-windows-gnu. This workspace built on Windows with native development tools. The earlier local preview was kept and extended. The [historical record](FIRST-MILESTONE.md) describes its own checks.

| Command | Result |
|---|---|
| `cargo fmt --all --check` | Passed |
| `cargo check --workspace` | Passed |
| `cargo clippy --workspace --all-targets` | Passed without warnings |
| `cargo test --workspace` | 18 passed, 0 failed |
| `cargo build --workspace` | Passed |
| `cargo build --workspace --release` | Passed for Windows x64 GNU |
| `cargo build --locked --release --examples -p server` | Built the load lab and health probe |

### Coverage

- Three desktop tests verify replacement of older waiting images, priority of disconnect over in-flight callbacks and negative-origin monitor mapping.
- Eight shared library tests cover approval and stale epochs, serialization through partial reads, malformed data and incompatible version, patch round trip and ordering, region overflow and frame bounds, mutual hybrid TLS and single use, incorrect pin and expiration, and retry after a bad pairing secret.
- Seven server tests cover DPAPI round trip, expired enrollment and restricted roles, organization isolation including ticket replay and revocation, migration reopening, unknown future schema rejection, a real HTTPS and relay session, and managed live revocation.
- The loopback relay test uses actual ephemeral sockets and synthetic pixels. It verifies zero preapproval image delivery, approved decoding, blocked input before a grant and after revocation, delivery under the approved epoch without injecting OS input, pause and unchanged-image resume, and completed relay cleanup.
- The managed integration case provisions an organization, device and assigned technician through the actual HTTPS client. It checks verified identity, hybrid policy and control denial, active history and closure after the assignment is removed.
- An early relay close sometimes counted a normal disconnect as an error. After the two-layer TLS drain change the relay test passed 15 consecutive targeted reruns. The complete suite passed again after subsequent grant checks. This is finite evidence, not a long-duration stability claim.

## Graphics and service smoke tests

- Launched the expanded Windows release. Opened **Get help → Select screen**, confirmed a native Windows dialog, pressed Escape and confirmed the host setup became available. Used **Preview monitor 1** for two consecutive 2560 × 1600 captures in one process. Observed a live desktop and approximately 9.9 FPS. Both presses of **Stop sharing** cleared the image and restored selection. Inspected Organization controls, checked default 720/72/10 settings, switched to light mode and returned to Home. Closed the app and confirmed its window disappeared.
- In an earlier build of the expanded application, paired two local release GUI processes at 127.0.0.1:7420. Copied the private invitation through the UI. Observed a blank viewer pending approval, sequence zero, incoming host prompt, TLS 1.3, X25519MLKEM768 and TLS13_AES_256_GCM_SHA384. Declined on the host and saw both sides return to setup. Sampled idle usage and closed both processes. The graphical test did not grant remote viewing or input. Positive streaming and control messages were exercised with synthetic inputs in integration tests.
- The original local milestone also exercised monitor selection through the system picker, resizing the preview, source-size change and close during active capture. The current graphical checks used the physical display action for the two positive cycles. The final extra protocol denial checks were followed by builds and automated tests.
- Started the standalone release server with ephemeral loopback ports and an isolated data directory. A separate Rust client validated the service pin and read healthy, idle JSON counters. Ctrl+C through the automation terminal did not stop the first launch. That test process was terminated explicitly. Added a console stop command, reopened the same database and protected key, confirmed an unchanged service certificate, queried health and observed exit code zero on `stop`. Automated integration tests also signal the bounded graceful shutdown path.
- Performed two complete short [synthetic load comparisons](PERFORMANCE.md). Each suite covered nine sessions in six modes. All measured runs finished with zero relay errors and no active or waiting sessions.
- Ran a temporary Windows compilation probe under target with the portable capture and non-Windows UI code selected against pinray's public API. The test checked shared Rust types using Windows libraries. No Linux or macOS operating system build was produced. Windows executable imports were inspected with objdump.

## Remaining manual matrix

| Environment | Checks still needed |
|---|---|
| Two independent authorized Windows systems | Live granted graphical stream, fullscreen, pointer and text control, cleanup while dragging, local emergency stop, revocation and fresh pairing |
| Multiple physical displays | Mixed DPI and orientation, hot unplug, source mode change, screen lock and reconnect |
| Real managed setup | GUI onboarding with separate account holders, external network policy, service outage and recovery |
| Linux x64 and ARM64 | Build and test X11 and Wayland portal selection, permission denial, PipeWire cleanup, viewer and reconnect |
| macOS Intel and Apple Silicon | Build, recording prompt and denial, ScreenCaptureKit, Retina scale, viewer and reconnect |
| Independent relay and network | WAN and constrained links, latency distribution, long-duration memory/handle tests, connection churn and security assessment |

There was no second authorized device, running isolated test VM, usable Linux desktop or macOS system available. No public relay was deployed.
