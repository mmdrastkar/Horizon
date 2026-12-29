# User guide and presentation checklist

## Before sharing

Use two trusted endpoints and a clean test desktop. Close private material and turn off sensitive notifications. Only exchange invitations through an authenticated private channel. A copied invitation can remain in clipboard history. Never post one to an issue, email list or public screen.

**Settings** selects the theme and a profile before capture. Balanced is 720p at 10 FPS and JPEG quality 72. Low caps at 480p/6/45 and High at 1080p/15/88. To customize, adjust height, FPS and quality. The changed-region switch is useful for mostly static screens. The preview uses the source resolution. The viewer receives an aspect-preserving scaled image.

## Session tools

Both users need Horizon 0.2.1 and a fresh invitation. After **Allow viewing**, keep the session in view-only mode and open **Session tools**. A new message marks the button. Pausing, granting control or ending the session clears the draft, messages, staged files, outstanding transfers and snapshot permissions. Saved files and the system clipboard persist.

1. Type a message and choose **Send chat**. Each side keeps up to 50 messages for the current view-only session. Text is limited to 1,800 UTF-8 bytes per message.
2. For clipboard text, paste into the draft, review it and select **Share text**. The peer can choose **Copy to clipboard**. Horizon never monitors the clipboard. Avoid secrets and avoid pasting untrusted text into a command prompt.
3. Drop a single local file onto the open panel. Verify the selection, then click **Offer file**. The receiver sees its display name and byte count. **Accept into memory** starts reception. **Discard** cancels. When complete, **Save as .download** writes a new file in the user's home folder under Downloads/Horizon. Files must be nonempty and no larger than 4 MiB. Check the source and contents before renaming or opening a file. Horizon never launches it.
4. The viewer chooses **Request screenshot**. After **Allow once**, choose **Save screenshot** for one JPEG of the current scaled frame in Downloads/Horizon. The host can save a frame directly. A declined request saves nothing.
5. On Windows, a host with an empty draft can choose **Draft local Windows report**. Review the build, membership category and Print Spooler, Windows Time and DNS Client states. Edit or delete the draft before choosing **Send chat**. If the entire desktop is being shared, any text visible in the draft may already be visible to the viewer.

For managed hosts, the owner must enable sharing under **Organization → Manage accounts, devices and policy → set_policy** before the session to use file, clipboard, snapshot or report controls. The owner can use **change_role** with a member ID. Administrators can use **move_device** with a target device ID and group ID. Check **profile** for your current role and **health** for relay counts.

## Experimental VNC host

For a personal session on a trusted LAN, select **Get help → Direct LAN**, enter a specific private IPv4 address and port, and enable **VNC viewer compatibility**. Select the display, then create an invitation. Keep Horizon visible.

Use a viewer supporting RFB 3.8, VeNCrypt 0.2, X509Plain, TLS 1.3 and 32-bit full colour. Use the address and explicit port shown, a view-only client setting, and disabled clipboard synchronization. Verify the temporary certificate's SHA-256 fingerprint through an independent trusted channel before entering the user name **horizon** and the copied disposable password. Never enter an operating system password. If the certificate cannot be verified, stop and use a native Horizon viewer.

Only the first connection can try the invitation. After verifying the intended viewer, the host must choose **Allow viewing**. Choose **Stop sharing** to end the session. A viewer can retain previously received pixels. This mode has no control, chat, file transfer, pause, relay, organization policies or dynamic resizing. Use the low bandwidth profile and a fast LAN since VNC uses uncompressed pixels. A change in dimensions requires a fresh invitation.

## Wake-on-LAN

Open **Settings → Wake-on-LAN**. Verify the authorized machine's Ethernet MAC address and send one local broadcast. Firmware, adapter settings and the LAN must permit wake. A successful send cannot confirm power-on. Starting a Horizon session still requires the person at that computer to approve it.

## University demo

- [ ] Start one desktop. Point out the two roles, theme switch, quality controls and optional hybrid requirement.
- [ ] Choose **Get help → Select screen** and cancel the Windows picker. Reopen it, select a display and move a window. Explain the local-only preview, resolution, timing and FPS. The Windows picker also permits a single window.
- [ ] Resize the window and point out the unchanged proportions. Stop, restart and stop again. Explain that closing the session releases the frame pool. Capturing the app's own monitor can produce a repeating mirror image.
- [ ] Open a second desktop. On one PC keep both direct addresses at `127.0.0.1:7420`. On a trusted LAN set the host's listen address to its own LAN IP and port before selecting the screen. Enter that same address on the viewer. Allow that port only between the test devices.
- [ ] Start the host preview, choose **Create invitation → Copy invitation**. On the viewer choose **Provide support**, paste the invitation and click **Request access**. Check both fingerprints through a trusted channel. Show that the viewer has no image. Decline and show that a new invitation is needed.
- [ ] Pair again, approve **Allow viewing**, demonstrate motion, fullscreen and connection details. Show the negotiated group, cipher, cumulative sequence, JPEG time, payload bitrate and ping round trip. Pause, verify the viewer clears, then resume view only.
- [ ] For optional Windows control use **Preview monitor** on the host instead of the system picker. Use two separate authorized desktops. Open a blank text editor on the selected display. Request control in the viewer, then allow it on the host. Demonstrate pointer movement and harmless text with the pointer inside the viewer image. Revoke locally. Demonstrate that fresh approval is needed.
- [ ] Click **Stop sharing**. On Windows hold F12 while the host is connected as a second way to end. Do not minimize the host during a session. A reported minimized state ends the host session. Losing viewer focus during control ends the connection.
- [ ] Show **About & history** for recent in-memory connections and the optional organization history. Explain the [measurements](PERFORMANCE.md) and distinguish synthetic and graphical results.

## Relay demo

Start the server on loopback. Copy the **public** contents of `horizon-data/certificate.txt` to both desktops over a trusted channel. Select **Relay** on each side before starting and use `127.0.0.1:7444` on this machine. For a separate server use its reachable address and configured relay port. Both endpoints dial out. Follow the same invitation and approval steps. A server certificate identifies the service. Each invitation separately identifies the host.

## Company walkthrough

1. Configure the HTTPS address (default `127.0.0.1:7443`) and public certificate under **Organization**. Use the server's private registration key in the masked credential field for initial setup only. Under **Manage accounts, devices and policy** choose **register**, enter organization and owner names and apply. Copy the new owner credential into a secure vault before clearing the result.
2. Replace the setup credential with the owner credential. Use **group** for a team, **member** with role **technician** for a named technician, and **assign** with the resulting member and group IDs. Store the technician credential separately. **set_policy** lets the owner require hybrid exchange or disable control.
3. Use **invite** for the group. On the employee's machine use that one-time invitation as the credential with **enroll** and a device name within ten minutes. Save the resulting device credential and ID. The enrollment invitation differs from the live screen invitation.
4. Set the employee's masked credential to the device key. On the technician's desktop enter the technician key and the assigned device ID. Enable **Require company authorization** on both. Match the relay or direct route separately. Generate a fresh live invitation. The host should see the verified technician name before deciding whether to approve.
5. Use the report tabs to inspect devices, assignments, history and audit. Use **unassign**, **remove** or **revoke** with the intended IDs to withdraw access. Managed sessions poll the server and close on failed revalidation. Use **Clear credentials and results** on shared PCs. The app does not clear the operating system clipboard.

## Troubleshooting

- A busy listen address means another instance is already hosting. Stop the old session or choose the same new port on both endpoints.
- Check clocks, route, complete invitation and service certificate if pairing fails. Do not relax certificate checks. An invitation expires after five minutes, and approval times out after 90 seconds.
- A control request is available only for a supported full monitor and policy. Picker targets are view only. Text uses Unicode and navigation keys are limited. Operating system security restrictions still apply.
- A lost display or connection ends the session. Select an available source again and issue a new invitation. Use **Stop sharing** to close a pending preview. On Wayland also dismiss an outstanding system chooser.
