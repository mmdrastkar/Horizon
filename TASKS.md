# Project Horizon roadmap and limitations

The intake workspace contained a functioning Windows local preview. The original walkthrough remains in [the first milestone record](docs/FIRST-MILESTONE.md). The expanded implementation is a Windows demo with local infrastructure. See the [test report](docs/TESTING.md) and [measurement report](docs/PERFORMANCE.md) for evidence.

## 0.2.1 scope

Session chat, opt-in text exchange, approved file delivery, JPEG snapshots, local Wake-on-LAN, read-only Windows reports, role changes, device moves and managed sharing policy are implemented. See [user guide](docs/USER-GUIDE.md#session-tools).

VNC hosting is experimental and limited to approved view-only RFB 3.8 sessions with VeNCrypt X509Plain. Still outside this preview are a VNC client, RDP interoperability, directory authentication and account administration, remote service and registry editing, unattended sessions and native macOS/Linux input. Domain membership reporting does not authenticate a user. The GitHub native checks cover build and automated tests. Real displays, operating-system permissions, physical wake and external networks require separate verification.

| Phase | Implemented and exercised | Remaining verification or work |
|---|---|---|
| 1. Capture | Windows picker cancellation, monitor preview, two consecutive stops, FPS and readback diagnostics. First milestone verified resize and close during capture | Physical monitor unplug, extended leak checks and additional GPUs |
| 2. Processing | Scaled RGB, JPEG profiles, timestamps, sequence and optional changed rectangle. Synthetic loopback comparisons | High-motion content, interpolation, hardware codecs and long runs |
| 3. Protocol | HZN v1, message bounds, negotiation, input validation, heartbeats, deadlines, rejection and partial-read tests | Fuzzing, independent interoperability and version upgrades |
| 4. Security | TLS 1.3, strict hybrid policy, mutual ephemeral identities, tickets, one-use pairing, DPAPI service key and limits | Independent assessment, deployment key rotation, protected bootstrap handling, privacy and abuse review |
| 5. LAN | Direct authenticated connection and two-window pending/decline test. Approved image delivery tested through the shared session layer via local relay | Two authorized physical or virtual machines and direct graphical viewing approval |
| 6. Control | Host gate, additional grant, epoch, revocation, pause, monitor mapping and Windows input adapter. Policy and synthetic input checks | Real mouse, keyboard, emergency key and mixed-DPI validation. No remote control on Linux or macOS |
| 7. Relay | Two outbound streams with endpoint TLS, bounded rendezvous, HTTPS, health probe, shutdown and local forwarding | Public routing, authenticated relay quotas and real internet quality tests |
| 8. Company | Roles, enrollment, groups, assigned device lists, technician verification, policy, audit, history, tenant isolation and live assignment revocation | Full graphical onboarding across devices, account recovery, identity provider and fleet-wide policy enforcement |
| 9. Storage | SQLite version 2, transactional migration, reopen and future version refusal. Four simultaneous lab pairs | Backup restore on another system, longer independent server capacity study and PostgreSQL only once justified |
| 10. Platforms | Windows x64 GNU verified. Shared viewer and Linux/macOS view-only host code prepared, portable adapter API type-checked on Windows | Native X11, Wayland and macOS builds, permissions, capture, control, x64/ARM64 packaging and MSVC testing |

## Next milestones

1. Run the [demo checklist](docs/USER-GUIDE.md) on two clean, authorized test systems. Use a disposable document for input and verify that no keys remain down after interruption.
2. Test Linux and macOS on actual desktops. Validate XDG portal cancellation and PipeWire renegotiation, X11 display geometry, macOS screen-recording permission and scale factors. Add platform-specific input only with a verifiable source-to-desktop mapping and local revocation.
3. Extend load testing to sustained motion, high latency, mixed network conditions and a dedicated relay. Measure cold start, true input-to-display time, graphics memory and handles before optimizing.
4. Separate access policy from database queries further, add backup recovery tests and address public-service security requirements. Plan OIDC, PostgreSQL or multiple relays against measured demand.
5. Review transitive licenses and notices, conduct a security assessment and decide which components can be released. Horizon source is licensed under MIT. Hosting and commercialization remain future work.
