# Storage and migrations

The database starts with [schema.sql](../server/src/schema.sql) and is upgraded by [Store::open](../server/src/storage.rs). The diagram is in [architecture](../ARCHITECTURE.md). The server is the sole database owner. It dispatches blocking SQLite work off the network worker threads, serializes operations with a mutex and commits each logical operation and its audit event in one transaction.

| Record | Meaning and constraints |
|---|---|
| organizations | Unique organization name and hybrid, control and sharing policy. Defaults permit local control approval and automatic exchange |
| members | Unique name per organization, role, active flag and unique digest |
| groups | Named collections within one organization |
| devices | One group per device, unique name per organization, device credential digest and active flag |
| invites | One-use enrollment digest, organization, group and expiration |
| assignments | Composite organization, member and group key |
| sessions | Device, technician, ephemeral fingerprint, ticket digest, lifecycle and Unix-second timestamps |
| audit | Organization, actor, action, entity ID and timestamp. No screen, keyboard content or bearer values |

The role and tenant checks run in the storage module's transaction helpers. They use bound parameters and join organization IDs. Cross-table tenant consistency currently depends on those checks. SQLite foreign keys protect individual IDs. Consider composite foreign keys and database-level row policies during a future migration. Deactivation keeps historical rows. Personal sessions remain in desktop memory only, capped at 50 entries per process.

## Lifecycle

A ticket starts a requested row. Device verification consumes its digest and sets pending with a 90-second deadline. Approval moves the row to active for at most an hour. Device finish marks it ended. Removing a member, assignment or device invalidates affected sessions transactionally. Expiry is checked on access and stale records are marked during successful operations. A crashed client may leave a row active until cleanup. Session history is server metadata, with no recording.

## Migration and recovery

On open the store enables foreign keys, a two-second busy timeout and WAL mode. Version zero executes the initial schema in one transaction and sets user_version to 1. Version one upgrades transactionally to version two, adding the sharing flag with a disabled default for existing and new organizations. Version two reopens unchanged. Unknown versions fail closed. Reopening and future-version refusal are tested. Before a version upgrade stop the service, back up the entire protected data directory and test recovery on an isolated copy. Add a migration transaction for each supported version with fixture tests before updating the version. Do not discard a database to resolve an unknown version.

Move to PostgreSQL once concurrent writers, reporting or independent service replicas require it. First isolate the Store command interface and move authorization into separately testable domain functions. Preserve tenant checks, translate SQLite JSON projections and parameter syntax, and implement transactional ticket consumption with row locks. Verify record counts, foreign keys, revocations and recovery before switching writers. PostgreSQL is a future migration.
