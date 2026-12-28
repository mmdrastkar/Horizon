# Local service and self-hosting

## Local demonstration

From the project root start `cargo run --locked --release -p server`. The server provides two TCP listeners. Direct LAN sessions use their own host listener and work without this process.

| Setting | Default | Meaning |
|---|---|---|
| HORIZON_DATA | horizon-data | Server-owned private data directory |
| HORIZON_API | 127.0.0.1:7443 | HTTPS API and health |
| HORIZON_RELAY | 127.0.0.1:7444 | TLS rendezvous and forwarding |

For a separate private lab, create a dedicated user-only folder first and set these environment variables in the server's terminal. Replace the example address with one assigned to that server.

```powershell
$env:HORIZON_DATA = Join-Path $HOME 'HorizonLab'
$env:HORIZON_API = '192.168.1.20:7443'
$env:HORIZON_RELAY = '192.168.1.20:7444'
.\target\release\server.exe
```

Use a dedicated account with restricted data-folder ACLs. On Unix precreate the directory with mode 0700. The first startup creates service.der, a private key (service.dpapi on Windows or service.p8 on Unix), a URL-safe public certificate in certificate.txt, the registration.key bootstrap secret and horizon.db. Only certificate.txt is intended for both clients. Share it using a trusted channel. A Windows key needs its original account and DPAPI profile for recovery. Keep the registration key off client machines except when provisioning an organization. Store member and device keys in a secure vault.

Start the second desktop and follow the [user guide](USER-GUIDE.md). Each client sets the server address and certificate for the selected relay and again for HTTPS when using managed accounts. Both peers connect outbound to the same relay. The direct host listen port defaults to 7420. Restrict allowed peers and ports to the intended private network. No incoming port is needed on clients in relay mode.

## Operations

Run `cargo run --locked --release -p server --example health` in a second terminal with the same HORIZON_API and HORIZON_DATA values. This uses the public certificate in the configured directory to verify the HTTPS endpoint and returns aggregate counters. Use a reachable IP for the probe.

For a console with a separate stop command, start `cargo run --locked --release -p server -- --console`. Type `stop` followed by Enter to drain and exit. Console mode also stops on end of input.

- Use Ctrl+C to stop accepting connections. The process allows three seconds for outstanding tasks before aborting them. Notify users first. A stopped relay ends sessions. Restarting requires fresh invitations.
- Keep the same private directory and service identity on restart. Back up the database and WAL consistently with the service stopped. Encrypt backups. Practice restore and certificate replacement on an isolated lab instance. Never silently replace a missing private key.
- For key rotation distribute a newly provisioned public certificate over a trusted channel and update the pins at both endpoints in a planned maintenance window. Keep recovery copies access-controlled. Rotate registration.key offline with a fresh cryptographically random secret and restart the service. Configure retention for personally identifying metadata before use.
- The process caps simultaneous API workers at 48 and relay workers at 160, with 64 waiting slots. Each ten-second interval tracks up to 2048 source IPs and admits at most 100 connections per IP across both ports. HTTPS requests and relay handshakes have time budgets. These are protection settings, not tested capacity guarantees.
- Review [security](../SECURITY.md) before considering internet exposure. The code supports outbound relay routing. No public service, DNS, firewall changes or external deployment are part of this project.

## Growth plan

Use per-instance counters and [bandwidth measurements](PERFORMANCE.md) for sizing. Measure active sessions, total ingress and egress, connection errors, socket limits and tail latency on the target network. Allocate headroom for full-screen changes. A single instance keeps matching simple. For multiple relays pick one relay address per invitation and use draining during upgrades. Do not randomly split the two ends across instances. Require authenticated admission, quotas and abuse monitoring before offering shared infrastructure.

Separate management instances can share PostgreSQL after the migration described in [database notes](DATABASE.md). OIDC can map enterprise identities to organization memberships while retaining host approval. Isolated company installations can have separate certificates, databases and private relays. A future hosted product would require verified tenant boundaries, key rotation, retention controls, billing, metering and contractual decisions. None of those services have been activated.
