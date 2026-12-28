# Remote Desktop · local preview

> Historical walkthrough of the local-only build. The current application
> enables both roles. See the [current guide](USER-GUIDE.md) for the new steps.

A Windows desktop app for the first university demo. All pixels stay in the
process and the preview lasts only while the capture session is open.

## Run

Use a graphical Windows 10 (version 1809 or later) or Windows 11 session with a
D3D11-capable display adapter and Rust installed. From this workspace run

```powershell
cargo run --locked -p desktop
```

After `cargo build`, you can also launch `target\debug\desktop.exe` directly.

## Follow one frame

1. **Select.** `desktop/src/app.rs` holds the idle, picking and sharing states.
   **Get help** opens a Windows picker owned by the app window. The UI polls
   the asynchronous selection while the Windows message loop keeps running.
   Choose a monitor in the picker's display choices. Windows can also offer
   individual windows.
2. **Capture.** `desktop/src/capture/windows.rs` creates a D3D11 capture
   session and a two-buffer free-threaded frame pool. Windows invokes its
   frame-arrival handler on a background thread.
3. **Read.** `desktop/src/capture/windows/readback.rs` copies the GPU texture
   into a reusable CPU-readable texture. It maps the texture, reads BGRA pixels
   row by row using the driver's row pitch, and constructs an opaque egui image.
   A size change releases the transition frame and recreates the buffers.
4. **Display.** The callback replaces the single waiting image in
   `desktop/src/capture/mod.rs`. The UI takes the latest image, updates an egui
   texture, and scales both axes by the same factor to fit the preview.
5. **Stop.** Leaving the sharing state drops its session. The destructor
   unregisters both event handlers and closes the capture session and frame
   pool. The UI drops the preview texture. Each start gets a fresh mailbox, so
   a late callback from an earlier session cannot restore its image. Closing
   the app also drops the session.

## Demo checklist

- [ ] Launch the app. Point out the enabled **Get help** button and disabled **Provide support** button.
- [ ] Open **Get help**, cancel the Windows picker, and show the idle screen.
- [ ] Open it again. If the picker shows **Share your window**, change the dropdown to **Share your display**, select the monitor, and click **OK**. Move a window on that monitor and watch the preview update.
- [ ] Resize the app window. The display keeps its proportions with unused space around it.
- [ ] Click **Stop sharing**. Show that the image clears and **Get help** becomes available.
- [ ] Select a monitor again, verify motion, and stop a second time.
- [ ] If using an external monitor, optionally disconnect it during capture. Show the error and retry with another display.
- [ ] Start once more and close the app during capture to demonstrate exit cleanup.

## Recheck the build

```powershell
cargo fmt --check
cargo check
cargo build
cargo test -p desktop
```

## Verification on the demo machine

The formatting check, type check, build and two mailbox unit tests passed with
the stable x86-64 Windows GNU toolchain. The native picker returned to idle
after Escape. Two consecutive sessions captured Display 1 at 2560 × 1600 in
the same app process. Moving the window changed its position in the preview,
and maximizing the app preserved the monitor's proportions. Both presses of
**Stop sharing** cleared the preview and enabled **Get help** again.

A third session captured the app's own window. Restoring that window changed
its captured size from 2560 × 1528 to 1324 × 932. Closing it during capture
exited with code 0. Physical monitor disconnection was not exercised.
