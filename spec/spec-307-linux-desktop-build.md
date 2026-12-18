# Spec 307 — Linux desktop build

Document how to build and run the desktop on Arch Linux, including WSL2
with WSLg, and how to install the bundled spelling data.

Given an Arch Linux environment with the documented packages and pinned
Rust toolchain, when Cargo builds with the default features and locked
dependencies, then it produces the native desktop executable.

Build in Arch Linux on WSL2 and run the spelling integration suite using
the same toolchain. Where a display is available, use the existing
screenshot command to verify native startup and rendering.
