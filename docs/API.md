# HTTPS API v1

The desktop uses `horizon/src/api.rs`. The server implements HTTPS over HTTP/1.1 with a pinned certificate on the default port 7443. The TLS name and Host header are `horizon.invalid`. The configured TCP destination can be an IP or host and port. Never disable verification for the self-issued certificate.

## Endpoints

**GET /health** returns public aggregate counters. Fields are status, active, waiting, completed, errors and completed_bytes. Byte counters include completed forwarding in both directions. Counters reset on restart. Restrict access to the network that needs this endpoint.

**POST /v1/manage** expects an Authorization header of the form `Bearer <credential>`, JSON content type and a JSON object containing `action`. The server caps the body at 8192 bytes. Desktop responses are bounded to 256 KiB. Success uses HTTP 200. Invalid authorization or rejected operations return a generic 403. Malformed bodies, content type and size errors can be rejected by the HTTP framework. Connections close after the request. Use the desktop Organization panel as the sample client.

For example, with an owner credential the following body creates a group.

```json
{"action":"group","name":"Engineering"}
```

A response might be `{"id":3}`. IDs are positive integers. Names are trimmed, nonempty and up to 100 UTF-8 bytes without control characters. Returned credentials must be saved privately before clearing the result. Reports return arrays of up to 200 records. The organization comes from the credential.

## Operations

| Action | Credential | Required fields in addition to action | Result or effect |
|---|---|---|---|
| register | Server registration key | organization, name | org, credential for its owner |
| member | Owner or admin | name, role | id, credential. Only owner can create an admin |
| group | Owner or admin | name | id |
| invite | Owner or admin | group | invitation, lifetime_seconds of 600 |
| enroll | Enrollment invitation | name | device, credential. Consumes invite in the same transaction |
| assign, unassign | Owner or admin | group, member | Associate technician to group or revoke that assignment |
| remove | Owner or admin | device | Disable device and revoke sessions |
| revoke | Owner or admin | member | Disable member and revoke sessions. Only owner can disable an admin. Owner protected |
| profile | Any active member | None | Return member ID, organization ID and current role |
| change_role | Owner | member, role | Change an active non-owner's role, clear assignments and revoke open sessions |
| move_device | Owner or admin | device, group | Move an active device within this organization and revoke its sessions |
| set_policy | Owner | hybrid, control, sharing as booleans | Require hybrid exchange, permit control approval and permit file, snapshot and clipboard tools. Omitted sharing defaults to false |
| devices | Owner, admin, auditor, technician | None | Technician sees active assigned devices only |
| members, assignments, groups, history, audit, policy | Owner, admin, auditor | None | Organization reports. SQLite flags are integers in policy reports |
| ticket | Technician | device, fingerprint | ticket valid for 120 seconds for assigned active device |
| verify | Enrolled device | ticket, fingerprint | Atomically consume ticket and return technician, session, hybrid, control and sharing |
| approved | Enrolled device | session | Mark active after local host approval |
| check | Enrolled device | session | Repeat identity, assignment and policy check |
| finish | Enrolled device | session | Mark ended |

Member roles use `owner`, `admin`, `technician`, `employee` and `auditor`. Employee accounts reserve membership and have no administrative actions. The employee's desktop uses a device credential for support. Auditors have report access only. The technician's fingerprint is the URL-safe unpadded SHA-256 digest of its ephemeral TLS certificate. A device verifies the fingerprint observed in TLS against the ticket. The technician cannot set a host permission through this API.

A service credential cannot replace the live invitation. Registration, enrollment, ticketing and local viewing approval are separate operations. See [the walkthrough](USER-GUIDE.md) for field order.
