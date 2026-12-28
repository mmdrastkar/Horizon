# Developer guide

Start at [desktop/src/main.rs](../desktop/src/main.rs). The desktop owns a Tokio runtime and enters it while eframe runs the native message loop. Windows also establishes the UI apartment for WinRT. Application logic is Rust. The root manifest holds shared dependency versions. Three packages separate the desktop, shared library and optional server.

## Follow one frame for the presentation

1. [app.rs](../desktop/src/app.rs) launches the picker or explicitly selects a physical display. [windows.rs](../desktop/src/capture/windows.rs) creates a capture session with a free-threaded frame pool. The picker is polled without blocking the eframe loop.
2. [readback.rs](../desktop/src/capture/windows/readback.rs) copies a D3D11 texture into a reusable staging texture, maps it while reading rows and converts padded BGRA into egui pixels. The callback respects the FPS cap. [portable.rs](../desktop/src/capture/portable.rs) provides the Linux and macOS implementation on a worker thread.
3. [The mailbox](../desktop/src/capture/mod.rs) holds just one waiting image. Replacing the old value bounds waiting work. A disconnect permanently wins over an in-flight callback for that session.
4. The UI uploads a local texture, scales RGB into the chosen profile and retains a current local frame until approval. [session.rs](../horizon/src/session.rs) uses a latest-value watch channel for the source. Ordered control messages take priority. The worker checks permission before encoding.
5. [video.rs](../horizon/src/video.rs) compares the current RGB image with the last encoded image if changed regions are enabled. It can skip an unchanged frame or send a single bounding rectangle. JPEG is an understandable baseline with independent refresh frames. [protocol.rs](../horizon/src/protocol.rs) validates the frame header and byte count.
6. [transport.rs](../horizon/src/transport.rs) carries these records through a direct or relayed stream. [security.rs](../horizon/src/security.rs) sets trust and TLS policy. The viewer decodes in order, composites patches and publishes its latest complete canvas for egui. A single fit factor prevents stretching and determines pointer mapping.
7. [permissions.rs](../horizon/src/permissions.rs) manages local approval. [controls.rs](../desktop/src/app/controls.rs) translates viewer events only during control. [win.rs](../desktop/src/platform/win.rs) checks the selected monitor and uses SendInput. Stopping clears the preview, ends the link and releases held keys, handlers and capture resources.

## Service tour

The desktop's [management panel](../desktop/src/management.rs) uses a [pinned HTTPS client](../horizon/src/api.rs). The server's [entry point](../server/src/main.rs) starts [two listeners](../server/src/lib.rs). [Relay code](../server/src/relay.rs) pairs opaque slots and moves bytes. [Storage](../server/src/storage.rs) owns tenant-scoped transactions and [schema](../server/src/schema.sql). The [lab example](../server/examples/lab.rs) reuses the server listeners and synthetic inputs so codecs and connection state can be exercised without screen permissions.

## How to extend it

- Change the working name in `horizon/src/lib.rs` and the server banner. Keep protocol magic and certificate name stable unless intentionally versioning trust.
- A capture source implements the session operations for latest image, diagnostics and cleanup. Keep OS objects inside the platform module. New input backends must have a verified physical mapping and a local way to release input before enabling approval.
- To add an encoding, update protocol negotiation, frame bounds, decoding, region handling and benchmark scenarios together. Never let a delta reference a discarded encoded frame.
- To change authorization, add denial, revocation, replay and cross-tenant test cases before enabling a new command. Split the storage helpers behind a repository interface when a second backend is justified.

## Optional future distribution

The independent codec, protocol, capture mailbox and benchmarking examples are candidates for extraction into a separately licensed development kit. A standalone benchmark would need an independent harness if the relay remains private. Keep managed account workflows, hosted operations and service adapters separate. Resolve licenses and redistribution obligations before publishing anything. OIDC, subscription processing, PostgreSQL and hosted administration are future decisions.
