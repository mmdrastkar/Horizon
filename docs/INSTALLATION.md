# Installation and build

## Windows

Use a graphical Windows 10 1903 or newer system or Windows 11 with a D3D11-capable adapter and an OpenGL driver for eframe. Use an ordinary user account. Install stable Rust through rustup with Cargo, rustfmt and Clippy. Native builds need a matching C/C++ compiler and CMake for dependencies such as AWS-LC and bundled SQLite. On the verified machine, stable x86_64-pc-windows-gnu used a 64-bit MinGW GCC toolchain from w64devkit on PATH. The workspace has a GNU x64 linker setting for the MinGW nanosleep symbol. MSVC builds would need Visual Studio C++ Build Tools and a Windows SDK and were not tested.

```powershell
# Run from the root of the Horizon checkout
rustc -Vv
cargo -V
rustup component add rustfmt clippy
cargo build --locked --workspace --release
cargo run --locked --release -p desktop
```

Once compiled, double-click `target\release\desktop.exe`. Running the optional `target\release\server.exe` in a terminal preserves its startup diagnostics and Ctrl+C support. The default server data folder is relative to the working directory. Use the [deployment guide](DEPLOYMENT.md) before running the server elsewhere.

The first build downloads crates. Subsequent builds can use `--offline` after fetching the locked dependencies for that platform. No external screen recorder, media executable or remote desktop program is needed.

## Windows installer

For a per-user desktop installation, run Horizon-Setup-0.2.1-x64.exe. Open Horizon from Start. The desktop shortcut is optional. Remove Horizon through Windows Settings under Installed apps. Select the desktop-only installation for normal use. The optional server component also installs HorizonServer.exe and DEPLOYMENT.md beside Horizon.exe. It never starts automatically. Follow the deployment guide and use an account-private data folder outside the install directory. Close Horizon and the server before upgrading. Both endpoints must use protocol 2. Back up the server data folder before the first start, which upgrades the database to version 2. A version 1 server cannot open an upgraded database.

To build the installer, use the x64 GNU toolchain above with windres and Inno Setup 6 on PATH. Run `./packaging/build.ps1` in PowerShell. The installer is written to `dist`.

## Linux and macOS build candidates

Use the same Cargo build and run commands in a native checkout. On Linux provide pkg-config, a C/C++ compiler, CMake, Clang with libclang, PipeWire and SPA development files, X11/Wayland and OpenGL development files. A Wayland host needs a running user session with PipeWire, XDG desktop portal and its desktop backend. X11 capture uses the logged-in user's X display. The Linux desktop package links the capture adapter even in viewer mode.

For macOS use a macOS 13 or newer machine, the corresponding Apple SDK and Xcode command line tools. Use the system screen recording prompt when starting host capture. The project never attempts to grant its own permissions. A denied request should be retried through normal system settings.

Prefer native builds on x86-64 or ARM64 machines. No Linux, Apple, ARM64 or MSVC release is supplied here. Validate permissions, display scaling, unplug, shutdown and reconnection before using a new target.
