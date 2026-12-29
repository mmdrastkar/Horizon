<img src="desktop/assets/horizon.png" width="80" alt="Horizon sunrise">

# Horizon

![Horizon home screen](docs/horizon-home.png)

For Windows x64, run **Horizon-Setup-0.2.2-x64.exe** and open **Horizon** from Start. See the [installation guide](docs/INSTALLATION.md) for building the installer and optional server.

Attended support in Rust for a university demonstration. One desktop executable can share a selected screen or join as a viewer. A second, optional executable runs HTTPS organization management and a relay. Direct pairing works with both servers off.

**Verified platform** — 64-bit Windows GNU. Linux and macOS have viewer and view-only host code. Native desktop sessions on those systems still need hands-on validation. Windows supports optional approved control for explicitly selected physical displays. This prototype needs further security and operational review before public deployment.

## What's in 0.2.2

History & about now shows the Kyden Studio developer credit and transparent gold mark. This desktop update keeps the 0.2.1 session protocol and server compatible.

## Upgrading from 0.1

Upgrade **both desktops** before pairing. Session protocol 2 rejects old invitations. Stop the optional server, back up its data folder and update it before using company features.

- Chat in a view-only session, share selected text, or offer one file at a time up to 4 MiB. Each receiver decides what to copy or save.
- Ask the host before saving a screenshot. A Windows host can draft a local troubleshooting report and edit it before sending.
- Offer an experimental view-only VNC session on a private LAN to a compatible VeNCrypt viewer. See [requirements](docs/USER-GUIDE.md#experimental-vnc-host).
- Send a wake packet to a known device on the local network from Settings.
- Check service health, change member roles, move devices and set an organization sharing policy. The Windows installer includes an optional manual-start server.

See the [session tools walkthrough](docs/USER-GUIDE.md#session-tools) and [remaining work](TASKS.md). This preview requires a person at the host.

## Run from the workspace root

```powershell
cargo build --locked --workspace --release
cargo run --locked --release -p desktop
```

For a second window, run `target\release\desktop.exe` again. To try the optional local service, run this in another terminal.

```powershell
cargo run --locked --release -p server
```

## First demonstration

1. On the host choose **Get help → Select screen**. Cancel once. Repeat and pick your display. Only the local preview is visible.
2. Leave **Direct LAN** at `127.0.0.1:7420` for two windows on one PC. Create and copy an invitation. Treat it as a secret.
3. In the second window choose **Provide support**, paste the invitation and request access. Compare each device fingerprint against the peer value in the other window. The viewer must remain blank until the host chooses **Allow viewing**.
4. Show motion, resize, open connection details, pause and resume. Stop sharing and repeat with a fresh invitation. Use separate authorized systems for actual input tests.

## Project map

| Start here | Purpose |
|---|---|
| [Installation](docs/INSTALLATION.md) | Toolchains, platform prerequisites and binaries |
| [User guide and demo checklist](docs/USER-GUIDE.md) | Local preview, LAN, relay, control and company workflow |
| [Architecture](ARCHITECTURE.md) | Eight diagrams and engineering decisions |
| [Security](SECURITY.md) | Approval, keys, trust assumptions and risks |
| [Developer guide](docs/DEVELOPMENT.md) and [contributing](CONTRIBUTING.md) | Source tour, tests, possible distribution boundaries |
| [Protocol](docs/PROTOCOL.md) | Message framing, ordering, limits and state |
| [API](docs/API.md) and [database](docs/DATABASE.md) | HTTPS contract, roles, tenancy and migrations |
| [Self-hosting](docs/DEPLOYMENT.md) | Configuration, data protection and scaling |
| [Test record](docs/TESTING.md) and [measurements](docs/PERFORMANCE.md) | Reproducible evidence and outstanding checks |
| [Dependencies](docs/DEPENDENCIES.md) | Direct dependency and license inventory |
| [Roadmap](TASKS.md) | Phase status, limitations and next work |
| [First milestone](docs/FIRST-MILESTONE.md) | Original local-only walkthrough and historical results |

## Developer

Built by [Mohammad Rastkar](https://github.com/mmdrastkar) · [Kyden Studio](https://www.instagram.com/kydenstudio/)

## License

Horizon is available under the [MIT License](LICENSE). Third-party dependencies retain their own licenses.
