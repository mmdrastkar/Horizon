# Horizon wire protocol v2

In native Horizon sessions, all multi-byte binary integers use network byte order. All routes carry an identical inner stream. The implementation lives in `horizon/src/protocol.rs`, `transport.rs`, `session.rs` and `video.rs`.

## Separate VNC listener

The optional personal LAN mode implements a subset of [RFB 3.8](https://github.com/rfbproto/rfbproto/blob/master/rfbproto.rst) in [vnc.rs](../horizon/src/session/vnc.rs). It requires security type 19, VeNCrypt 0.2 subtype 262, TLS 1.3, a fresh random password and host approval. The viewer must verify the host's temporary certificate. This mode does not use native Horizon invitation framing, mutual TLS, relay slots or company tickets. Raw RGB pixel rectangles are limited to 32-bit true colour with 8 bits per channel and little-endian layout. The server ignores input and bounded clipboard records. No RDP protocol is implemented.

## Pairing

1. The host generates a new certificate and random 32-byte pairing value. The invitation text is `H2.expiry.route.secret.certificate`. Expiry is Unix milliseconds, route is `lan` or an independent random 43-character slot, secret is 43 characters and certificate is DER. Binary invitation fields use URL-safe base64 without padding. The maximum invitation length is 4096 bytes. Exchange the address separately.
2. Direct mode uses TCP. Relay mode starts two outbound TLS 1.3 connections to a pinned service. Each sends an ASCII H or V followed by 43 slot bytes. The service matches one host and viewer and writes byte 1 to each before forwarding. The slot has no authority to read the stream. The relay can see the slot, public certificate preface, endpoints, traffic sizes and timing.
3. The viewer supplies its public certificate as a big-endian u16 length and 128–2048 DER bytes. This selects the expected client certificate for the inner mutual TLS handshake. Both sides verify TLS signatures and require exact leaf equality. The host still requires the invitation secret.
4. Viewer and host exchange Hello, in that order. Version 2 requires JPEG and region decoding, even when the host sends only whole frames. The viewer sends Request with the pairing secret and optional company ticket. Only a valid request reaches the host approval prompt. Viewer pending state can start before host verification completes.

## Records within TLS

| Field | Size | Rule |
|---|---:|---|
| Magic | 3 | ASCII HZN |
| Version | 1 | 2 only |
| JSON length | 4 | 1 to 4096 bytes, with up to 34 KiB for Tool Data only |
| JSON | variable | UTF-8 externally tagged Serde enum |
| JPEG | conditional | Only immediately after Frame, exactly the declared byte count |

For example `"View"` is a six-byte JSON body including the quotes. A complete record in hexadecimal is `48 5A 4E 02 00 00 00 06 22 56 69 65 77 22`. The parser reads exact lengths across arbitrary TCP segments. A read in progress survives select-loop writes. An invalid version, malformed message, unexpected direction or truncated frame ends the connection.

| Message | Direction and semantics |
|---|---|
| Hello {jpeg, regions} | Both advertise required capabilities |
| Request {secret, ticket} | Viewer asks to connect. Empty ticket for personal sessions |
| View | Host approves initial viewing or resumes view only |
| Display {width, height, control, sharing} | Host describes encoded dimensions and control and sharing availability on the first frame or resolution change |
| Frame {sequence, timestamp, width, height, region, bytes, encode_us} | Host announces the following JPEG rectangle |
| AskControl | Viewer requests an additional host decision |
| Grant {epoch} | Host approves a new grant number |
| Input {epoch, event} | Viewer sends an event under that grant |
| Revoke, Pause | Host denies or withdraws control, or stops sending images and clears the viewer |
| Ping(n), Pong(n) | Each endpoint echoes the other's local elapsed milliseconds for RTT |
| End, Error(text) | Clean end or peer error. The receiver limits error text to 256 bytes. Local protocol failures normally close the transport |

## Session tools

Tool records use the same inner TLS stream and are accepted only during approved viewing without a control grant. Chat and Clipboard carry up to 1800 bytes of UTF-8. The viewer can send SnapshotRequest and the host can send SnapshotDecision. Managed hosts enforce the sharing policy for every tool except Chat.

A file Offer contains an ID, display name and declared length. Files range from one byte to 4 MiB. A receiver accepts with Pull at offset zero. Each Data message contains one base64 chunk of 24 KiB before encoding, except the final shorter chunk. Pull acknowledges the next exact offset. Acknowledgment at the declared length finishes transmission. Decline and Cancel discard pending work. The receiver never uses the display name as a filesystem path.

## Video and input invariants

Frame numbers start at 1 and advance by one for each transmitted JPEG. Timestamp is the sender's Unix time in milliseconds after scaling. Each side of the canvas is at most 1920 pixels and the area at most 2,073,600 pixels. Region is `{x,y,w,h}` in canvas pixels. The region must fit, every dimension must be positive and JPEG length must be 1 through 6 MiB. The decoder checks image dimensions and RGB format against the header. Only a complete image establishes a base. Ordered patches modify the previous canvas. Dropping a pending raw source image never loses an encoded patch. Pause discards the base and forces a new keyframe without resetting sequence numbers.

Pointer Move takes x and y scaled to 0–65535 over the actual drawn image. Button accepts left/right/middle indices 0–2 with a down flag. Scroll accepts signed deltas up to 1200 in magnitude. Text is nonempty UTF-8 up to 128 bytes without controls. Key permits only codes 8, 9, 13, 27, 33 through 40 and 46 with down/up. Both the host worker and host UI check the active grant. Revocation immediately invalidates local input.

## Bounds and liveness

Invitations have a five-minute server-side lifetime enforced by the offering endpoint, with up to five direct attempts and increasing delay. The viewer connection budget is 15 seconds. Host authentication and JPEG body reads have eight-second limits. Record reads time out after 15 seconds. Control and image writes have five- and six-second limits. Heartbeats are scheduled every two seconds. Pending approval is limited to roughly 90 seconds and session duration to one hour. More than 400 received records in a one-second interval closes the link. Control channels hold 64 items. Latest image slots hold one. Clean shutdown sends End, shuts down TLS and briefly drains the peer. Reconnection requires new credentials and grants.
