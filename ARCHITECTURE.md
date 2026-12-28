# Project Horizon architecture

The existing desktop package remains the entry point. Windows capture stays
behind the picker and session boundary. The shared library owns the wire format,
image pipeline, authorization and encrypted connections. The optional server
owns organization records and the relay. The server never needs a capture device.

```mermaid
flowchart LR
    Picker --> Capture --> Latest --> JPEG --> Host
    Host <-->|end-to-end TLS| Viewer
    Host <-->|outbound| Relay
    Viewer <-->|outbound| Relay
    Desktop -->|HTTPS| Management --> SQLite
```

## Decision record

- Keep the original Windows crate and eframe versions while extending the
  working implementation. Reuse egui on other desktops.
- Use bounded latest-frame handoffs. An old screenshot has no value once a new
  complete one arrives. Keep inputs and permission changes ordered.
- Give every invitation a new TLS identity and a short-lived random secret.
  Exchange the invitation over a trusted channel. Validate certificates before
  exchanging application data. Never put invitation secrets in the relay.
- Separate the transport from the authorization state. A successful handshake
  can create a pending request. Only a local host action can grant viewing or
  control. Dropping a session destroys its grants.
- Keep organization state in a versioned SQLite database. Scope queries to
  the authenticated organization. Use opaque credentials, retaining only
  their digests in storage. Keep private keys outside the repository.
- Keep production deployment, publishing and licensing decisions with the owner.

## Capture and display

```mermaid
flowchart LR
    W[Windows Graphics Capture] --> D[D3D11 staging and BGRA readback]
    P[Portal or X11 or ScreenCaptureKit] --> B[Stride-aware conversion]
    D --> M[One image mailbox]
    B --> M
    M --> T[Local egui texture]
    M --> S[Scale to profile]
    S --> G{View approved}
    G -->|Yes| J[Latest RGB and JPEG encoder]
    G -->|No| L[Local memory only]
    J --> TLS --> Decode --> Canvas --> V[Viewer texture]
```

The Windows picker runs asynchronously on the UI apartment. A free-threaded
two-buffer frame pool calls the readback code. Frames can contain padding
after each row, so the code reads row pitch. A size change releases the
transition frame and recreates buffers. Terminal errors win over late frames.
The local preview uses one image texture. A cached scaled image allows an
unchanged desktop to appear immediately on approval. Latest-image channels
replace stale work before encoding and after decoding. Every patch must be
decoded in order. Only the UI can skip drawing a completed canvas.

## Direct LAN

```mermaid
sequenceDiagram
    participant H as Host
    participant V as Viewer
    H->>H: Select source and bind one listener
    H-->>V: Address and private invitation via trusted channel
    V->>H: TCP and public client certificate
    H<<->>V: Mutual TLS and capabilities
    V->>H: Encrypted request
    H->>H: Verify and ask employee
    H->>V: View, display, frames
    V->>H: AskControl
    H->>V: Grant only after another approval
    H->>V: Pause, revoke or end
```

## Outbound relay

```mermaid
sequenceDiagram
    participant H as Host
    participant R as Relay
    participant V as Viewer
    H->>R: Outbound TLS, H and random slot
    V->>R: Outbound TLS, V and same slot
    R->>H: Ready
    R->>V: Ready
    V->>H: Public identity through relay
    H<<->>V: Inner TLS through relay
    H<<->>V: Same approval and data protocol
    R->>R: Release slot, count bytes and close
```

The relay matches streams and copies bytes. It does not know the invitation
secret. HTTPS uses another listener, a separate connection budget and SQLite.
The management plane handles identities and metadata without accessing images.

## Authentication

```mermaid
flowchart TD
    Invite[Trusted host invitation] --> Pin[Verify host certificate]
    Preface[Viewer certificate] --> Proof[Verify TLS proof of possession]
    Pin --> Pair[Check encrypted one-use secret]
    Proof --> Pair
    Pair --> Mode{Company session}
    Mode -->|No| Local[Local decision]
    Mode -->|Yes| Ticket[Match device, technician, fingerprint and assignment]
    Ticket --> Policy[Check organization policy]
    Policy --> Local
```

## Session approval

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting
    Connecting --> PendingApproval
    Connecting --> Error
    PendingApproval --> Disconnected: decline or timeout
    PendingApproval --> ViewOnly: allow viewing
    ViewOnly --> ControlApproved: request and local grant
    ControlApproved --> ViewOnly: revoke
    ViewOnly --> Paused
    ControlApproved --> Paused
    Paused --> ViewOnly: resume
    ViewOnly --> Disconnected
    ControlApproved --> Disconnected
    Paused --> Disconnected
    Disconnected --> Connecting: fresh pairing
    Error --> Connecting: retry
```

Any active state can fail. The local host checks an input grant at the
network worker and at the OS boundary. Each new approval advances the epoch.
Old input already waiting in a queue cannot regain permission after revocation.
On disconnect the controller releases held buttons and keys.

## Organization management

```mermaid
flowchart TD
    Bootstrap --> Owner
    Owner --> Admin
    Owner --> Policies
    Admin --> Groups
    Admin --> Members
    Members --> Technician
    Members --> Employee
    Members --> Auditor
    Auditor --> Reports[Read-only reports]
    Groups --> Invite[One-use enrollment invitation]
    Invite --> Device
    Technician --> Assignment
    Groups --> Assignment
    Assignment --> Ticket
    Device --> Ticket
    Ticket --> Approval[Employee decides locally]
```

An employee can enroll the supplied device with a group invitation. Device
membership follows the group. The employee need not maintain personal
technician assignments. Personal sessions remain available independently.

## Database relationships

```mermaid
erDiagram
    ORGANIZATIONS ||--o{ MEMBERS : includes
    ORGANIZATIONS ||--o{ GROUPS : contains
    ORGANIZATIONS ||--o{ AUDIT : records
    GROUPS ||--o{ INVITES : authorizes
    GROUPS ||--o{ DEVICES : contains
    MEMBERS ||--o{ ASSIGNMENTS : receives
    GROUPS ||--o{ ASSIGNMENTS : scopes
    MEMBERS ||--o{ SESSIONS : requests
    DEVICES ||--o{ SESSIONS : approves
```

All tenant tables carry an organization ID. The server derives it from the
authenticated credential, then constrains joins and mutations accordingly.
See [database notes](docs/DATABASE.md) for transaction and migration rules.
