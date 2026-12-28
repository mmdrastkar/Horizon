# Direct dependency inventory

The versions below come from Cargo.lock and Cargo metadata for Windows GNU x64, Linux x64 and macOS ARM64. Each entry is a linked runtime dependency on applicable targets. There are no separate development crate dependencies. Build tools include rustup, Cargo, rustfmt, Clippy, a compatible linker and the [native prerequisites](INSTALLATION.md). The internally developed `horizon` path dependency is shared by desktop and server. Horizon uses the [MIT License](../LICENSE).

| Direct crate and locked version | License expression | Why it is linked | Native requirements |
|---|---|---|---|
| eframe 0.31.1 | MIT OR Apache-2.0 | Native event loop, rendering and egui re-export. Default features off, Glow, accessibility, fonts, X11 and Wayland enabled | Window system and OpenGL |
| raw-window-handle 0.6.2 | MIT OR Apache-2.0 OR Zlib | Obtain the Windows owner handle for the picker | Handle types only |
| windows 0.58.0 | MIT OR Apache-2.0 | WGC, WinRT, D3D11, monitor enumeration, ordinary input and DPAPI | Windows system APIs |
| pinray 0.2.9 | MIT | Target-specific Linux/macOS raw screen bindings with permission-aware native streams and no separate capture executable | PipeWire, SPA, X11 interfaces or Apple ScreenCaptureKit and Core Graphics. Linux build requires libclang |
| image 0.25.10 | MIT OR Apache-2.0 | JPEG encode/decode only. Horizon owns sizing, frame state, region comparison and scheduling | Rust JPEG codec |
| tokio 1.54.1 | MIT | Async sockets, bounded channels, timers, background runtime and signals | System I/O |
| tokio-rustls 0.26.6 | MIT OR Apache-2.0 | Adapt verified TLS streams to async I/O | AWS-LC through rustls |
| rustls 0.23.49 | Apache-2.0 OR ISC OR MIT | TLS 1.3, certificate checks and provider selection | AWS-LC |
| aws-lc-rs 1.20.0 | ISC AND (Apache-2.0 OR ISC) | Provider, secure random bytes and SHA-256. Prebuilt NASM support for Windows | AWS-LC C and assembly build |
| rcgen 0.14.12 | MIT OR Apache-2.0 | Fresh endpoint and service certificates using the same provider | AWS-LC |
| base64 0.22.1 | MIT OR Apache-2.0 | Text-safe binary invitations and pins | None |
| serde 1.0.230 | MIT OR Apache-2.0 | Typed wire structures and derived serialization | Rust proc macros |
| serde_json 1.0.157 | MIT OR Apache-2.0 | Bounded control records and management JSON | None |
| anyhow 1.0.105 | MIT OR Apache-2.0 | Propagate contextual errors across application layers | None |
| hyper 1.13.1 | MIT | HTTP/1.1 client and server connections over prevalidated TLS | None beyond networking |
| hyper-util 0.1.22 | MIT | Tokio I/O and Axum service adapters for Hyper | None |
| http-body-util 0.1.5 | MIT | Construct request bodies and cap response sizes | None |
| axum 0.8.9 | MIT | Management routing and JSON extraction, limited features | None |
| rusqlite 0.37.0 | MIT | Parameterized transactional SQLite access and migrations | Bundled SQLite C build |

## Review boundaries

The Windows implementation calls Microsoft APIs directly and has no dependency on a running capture program. The Linux and macOS adapter uses [pinray](https://docs.rs/pinray/0.2.9/pinray/) as an OS integration layer. Horizon owns all permission, image processing, networking and UI decisions. No audio capture is requested. The locked dependency graph contains transitive and foreign-target packages which are not all linked into any single binary. The selected stable Windows build verified compatibility. During verification the withdrawn Serde and font parser versions were replaced and the associated ab_glyph renderer updated.

For a release review use `cargo tree --locked -p desktop`, `cargo tree --locked -p server` and `cargo metadata --locked --format-version 1` for each target. Review transitive licenses and bundled C code, fonts and platform redistributables, collect notices, check advisories and obtain legal review before external distribution. This inventory reports metadata and does not constitute clearance for commercial redistribution.
