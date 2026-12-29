# Project Horizon security model

This is an attended university prototype. Run it on trusted test machines. There is no unattended access, service installation on the employee desktop, persistence of desktop keys, automatic approval or reconnect with old permissions.

## Session tools and trust

Chat, file contents and clipboard text share the authenticated screen channel. The relay still observes sizes and timing. Received files stay in memory until explicitly saved under a generated name and are never executed. Treat all peer content as untrusted. A .download extension is no guarantee of safety. A clipboard copy may enter OS clipboard history.

Screenshot consent governs the built-in save command. A viewer who can see a frame can record it outside Horizon. A sharing policy cannot prevent someone typing information into chat or showing it on screen. Grant control only to a trusted person. The tools panel is unavailable while a control grant is active.

The experimental VNC listener uses separate server-authenticated TLS. Verify its certificate fingerprint before submitting the one-use password. It is limited to private IPv4 or loopback, one attempt and local approval. It cannot be used in managed mode. Enabling it exposes a temporary listener to the selected network. No native Horizon viewer identity or company authorization is established on that connection.

## What each native Horizon check establishes

- **Service authentication** uses the configured DER certificate as a trust anchor, the fixed application DNS name `horizon.invalid` and an exact peer certificate check. Obtain the pin independently from the operator. A reachable address alone confers no trust.
- **Endpoint authentication** uses separate ephemeral identities for each invitation. The host certificate is pinned by the invitation. The viewer proves ownership of its offered key through client TLS authentication and proves possession of a random, expiring one-use secret inside TLS. Compare the local and peer SHA-256 fingerprints out of band. A personal invitation establishes key possession. It cannot identify a human by itself.
- **Company authentication** binds a short-lived ticket to the assigned technician's certificate fingerprint and target device in the service database. The device validates both before showing the technician name. The service is trusted for identity and policy. Credentials are bearer keys generated with system randomness and stored as SHA-256 digests in SQLite.
- **Authorization** is a separate host decision for viewing and then control. Local pause, revocation or stop clears held keys and buttons and invalidates control. The host checks the grant number again before applying input. Reconnection starts from pending. Company changes are checked periodically, nominally every four to six seconds plus API latency. Failure to revalidate ends the session. Central revocation can therefore lag a local decision.
- **Key establishment** uses rustls and AWS-LC. Automatic mode uses the provider's preferences. Strict mode restricts the inner handshake to X25519MLKEM768. The negotiated group is checked as a typed value and displayed independently of the traffic cipher. See [rustls AWS-LC groups](https://docs.rs/rustls/latest/rustls/crypto/aws_lc_rs/kx_group/index.html).
- **Traffic protection** uses TLS 1.3. The outer relay connections terminate at the relay. The inner session terminates only on the two desktops. A relay can drop or delay traffic and infer timing, size and endpoint metadata. The relay never needs the pairing secret or endpoint private keys. Hybrid key exchange does not provide post-quantum identity signatures.

## Handling secrets

Use a private channel to deliver invitations and verify fingerprints before granting access. A stolen invitation may be used first. Never paste invitations into the server certificate field. Clipboard history and synchronization can retain copied secrets. Account credentials stay in process memory on the desktop until cleared or exit. The process does not promise zeroization or protection against local administrators, memory dumps, malware or screen recording by the viewer.

The server private key is protected with account-scoped DPAPI on Windows. On Unix the private key and bootstrap file are created with mode 0600. Use a dedicated service account and a restricted server data directory. The registration key is a reusable high-entropy provisioning secret held as a file. Restrict access separately and rotate it if exposed. Protect device keys in an approved vault. Disable compromised members or devices. Keep the database, audit history, binaries' crash dumps and backups private. Logs should never contain bearer values, invite strings, image payloads or text input.

## Limits and deployment risks

- The software assumes cooperating endpoints. Screen content already delivered cannot be recalled, and in-flight bytes may arrive after stopping. A modified client or compromised OS can record a session.
- Windows control uses ordinary user-level input. It is restricted to explicit monitor sessions, small input types and ordinary foreground windows. Windows focus and pointer changes can race checks. Monitor geometry is no OS sandbox. Only allow a trusted technician and close sensitive windows. The picker path and other host platforms are view only. F12 polling depends on a responsive Windows host UI. No elevated, secure-desktop or login-screen support.
- Company mode is optional on the desktop. It cannot enforce fleet-wide restrictions against a user who can run a separate personal session. The API supports role and organization checks, with no password reset, MFA or external identity provider.
- Relay slots can be consumed by unauthenticated clients. Counts, timeouts and per-IP limits reduce abuse. Public exposure requires authenticated relay admission, review of limits and logging, certificate rotation, monitoring and an independent security assessment.
- Strict hybrid mode applies to desktop sessions. The outer service connections use the automatic provider configuration. No custom cryptography or disabled certificate checks are used.

Report suspected issues privately to the project owner with sanitized reproduction steps. Disconnect immediately if the displayed peer, employee device or technician is unexpected.
