# Rust Sweeper

A fast, lightweight, cross-platform desktop utility built in Rust to scan, visualize, and safely clean regenerable Rust build artifacts and caches across your machine.

## Features

- **Blazing-Fast Parallel Scanner** — Uses `rayon` + `walkdir` to scan tens of thousands of directories and measure multi-gigabyte `target/` trees in ~1 second without blocking the UI.
- **Smart Artifact Classification** — Automatically detects and categorizes:
  - `target/debug` (selected by default)
  - `target/release` (unchecked by default to protect active release binaries)
  - Other `target/` outputs (`doc`, `tmp`, `llvm-cov`, `criterion`, `flycheck*`, cross-compile triples)
  - Fuzzing artifacts (`fuzz/target`, `fuzz/artifacts`, `fuzz/corpus`)
  - Global Cargo caches (`~/.cargo/registry/cache`, `registry/src`, `git/checkouts`, `git/db`, `rust-analyzer`)
  - Rustup temporary downloads (`~/.rustup/downloads`, `~/.rustup/tmp`)
  - Stray Rust backup & ICE crash dumps (`*.rs.bk`, `rustc-ice-*.txt`)
- **Refined Multi-Theme Native UI** — Built with `egui` / `eframe` (native Wayland/X11 on Linux, DirectX/OpenGL on Windows, Metal/OpenGL on macOS) with 3 handcrafted themes:
  - **Obsidian** (default dark)
  - **Catppuccin Mocha**
  - **Paper** (light)
- **Safety First** — Never touches source files, skips OS/system directories (`/proc`, `/sys`, `C:\Windows`, `/System`, `.git`, etc.), blocks path traversal and symlinks, requires explicit confirmation before permanent deletion, and automatically removes empty `target/` shells after cleanup.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+R` / `F5` | Rescan current path |
| `Ctrl+A` | Select all visible items |
| `Esc` | Close modal or clear search filter |

## Installation

### Prebuilt Releases (Linux, Windows, macOS)
Download the latest binary for your platform from the [Releases](https://github.com/AGlegendery/Rust-Sweeper/releases) page.

### Build from Source
Requires Rust 1.85+:

```bash
git clone https://github.com/AGlegendery/Rust-Sweeper.git
cd Rust-Sweeper
cargo build --release
```

The optimized binary will be created at `target/release/rust-sweeper` (or `rust-sweeper.exe` on Windows).

## License

Dual-licensed under [MIT](LICENSE) or Apache-2.0.
