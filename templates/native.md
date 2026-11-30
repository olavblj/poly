# Building the ejected application

Run these commands from this directory. All source and build inputs are included.
Install Rust stable and the native SDK for the host.

* macOS with Xcode command line tools: `make -C macos build`, then `./macos/PolyApp`.
* x64 Windows with .NET 8, Windows 10 SDK and Visual Studio 2022 MSBuild with Windows application and C++ build tools: `powershell -NoProfile -ExecutionPolicy Bypass -File windows/build.ps1`, then run PolyApp.exe under windows/bin/Release.
* Linux with pkg-config, a C toolchain and GTK4 development headers: `cargo run --release --locked --manifest-path linux/Cargo.toml`.

Run core behavior tests with `cargo test --locked --manifest-path core/Cargo.toml`.
The macOS executable links the Rust archive. Windows copies the Rust DLL beside the app.
Linux depends on the Rust crate by relative path. Keep core/ beside the platform directories.
Native builds may fetch SDK packages or Cargo dependencies.
