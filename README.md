<div align="center">

# Rust Sweeper

**Blazing-fast, ultra-lightweight (~7.2 MB), cross-platform desktop scanner & cleaner for Rust build artifacts and caches.**

Reclaim tens of gigabytes of forgotten `target/debug`, fuzz corpora, and Cargo caches in seconds — packed into a single tiny **~7.2 MB** native binary with zero Electron bloat and zero external runtime dependencies.

[![CI](https://img.shields.io/github/actions/workflow/status/AGlegendery/Rust-Sweeper/ci.yml?branch=main&label=CI&style=flat-square&logo=githubactions&logoColor=white)](https://github.com/AGlegendery/Rust-Sweeper/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/AGlegendery/Rust-Sweeper?style=flat-square&color=EA580C&logo=github)](https://github.com/AGlegendery/Rust-Sweeper/releases)
[![Rust](https://img.shields.io/badge/Rust-1.85%2B-EA580C?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/Platforms-Linux%20%7C%20Windows%20%7C%20macOS-27272A?style=flat-square)](https://github.com/AGlegendery/Rust-Sweeper/releases)
[![Binary Size](https://img.shields.io/badge/Binary-~7.2%20MB-10B981?style=flat-square)](https://github.com/AGlegendery/Rust-Sweeper/releases)
[![License](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-3B82F6?style=flat-square)](LICENSE)

<br />

<img src="assets/preview-obsidian.png" alt="Rust Sweeper — Obsidian Dark Theme" width="960" />

</div>

---

## Why Rust Sweeper?

Rust's incremental compilation and debug symbols are notoriously disk-hungry — a single active workspace easily balloons past **20–60 GB**. `cargo clean` only cleans one repository at a time and gives you no visibility into what is eating your SSD.

**Rust Sweeper** scans your entire home folder or drive in parallel, breaks down every gigabyte by artifact type, lets you filter/sort/inspect before touching anything, and cleans safely with a single click.

---

## Real-World Performance

Measured on an NVMe laptop running Linux (Wayland), release binary (`opt-level = 3`, thin LTO, stripped):

| Metric | Measured Result |
| :--- | :--- |
| **Directories scanned** | `131,183` directories |
| **Files measured** | `137,646` files (`45.26 GB` across 18 targets) |
| **Total scan wall-clock time** | **`1.1 seconds`** |
| **Standalone binary size** | **`~7.2 MB`** (zero external runtime dependencies) |
| **UI responsiveness during scan** | **60 FPS non-blocking** (dedicated worker pool reserves 1 core for UI) |

---

## What It Detects & Cleans

| Badge | Category | Examples Detected | Selected by Default |
| :--- | :--- | :--- | :---: |
| `DEBUG` | **Target Debug** | `**/target/debug` | Yes |
| `RELEASE` | **Target Release** | `**/target/release` | No *(protects active binaries)* |
| `TARGET` | **Target Other** | `target/doc`, `tmp`, `llvm-cov`, `criterion`, `flycheck*`, cross-compile triples (`wasm32-*`, `aarch64-*`, `x86_64-*`) | Yes |
| `FUZZ` | **Fuzzing Artifacts** | `fuzz/target`, `fuzz/artifacts`, `fuzz/corpus` | Yes |
| `CARGO` | **Cargo Global Cache** | `~/.cargo/registry/cache`, `registry/src`, `git/checkouts`, `git/db`, `rust-analyzer` cache | No *(opt-in)* |
| `RUSTUP` | **Rustup Temp** | `~/.rustup/downloads`, `~/.rustup/tmp` | Yes |
| `TEMP` | **Backup & Crash Dumps** | `*.rs.bk`, `rustc-ice-*.txt` | Yes |

---

## Built-In Themes

Switch themes instantly from the top-right header button:

- **Obsidian** *(default)* — Neutral carbon/zinc dark UI with copper-rust accents.
- **Catppuccin Mocha** — Soft pastel dark palette for long sessions.
- **Paper** — High-contrast daylight studio light theme.

---

## Usage & Examples

### Launch the Desktop App
```bash
# Scan your home directory (~) automatically on startup
rust-sweeper

# Jump straight into a specific workspace or drive
rust-sweeper ~/projects
rust-sweeper /mnt/work
```

### Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+R` / `F5` | Rescan current root path |
| `Ctrl+A` | Select all visible items |
| `Esc` | Close confirmation modal or clear search filter |

---

## Installation

### 1. Prebuilt Binaries (Recommended)
Download the latest archive for your OS from the [GitHub Releases](https://github.com/AGlegendery/Rust-Sweeper/releases) page:

| OS | Architecture | Asset |
| :--- | :--- | :--- |
| **Linux** | `x86_64` | `rust-sweeper-linux-x86_64.tar.gz` |
| **Windows** | `x86_64` | `rust-sweeper-windows-x86_64.zip` |
| **macOS** | Apple Silicon (`arm64`) | `rust-sweeper-macos-aarch64.tar.gz` |
| **macOS** | Intel (`x86_64`) | `rust-sweeper-macos-x86_64.tar.gz` |

Verify downloads with the published `SHA256SUMS.txt`.

### 2. Build from Source
Requires **Rust 1.85+**:

```bash
git clone https://github.com/AGlegendery/Rust-Sweeper.git
cd Rust-Sweeper
cargo build --release --locked
```

Install globally on Linux/macOS:
```bash
install -Dm755 target/release/rust-sweeper ~/.local/bin/rust-sweeper
```

---

## Safety Guarantees

Rust Sweeper is engineered for daily use by professional developers:

- **Zero source modification:** Only touches verified Cargo/Rust build outputs and caches.
- **OS & VCS protection:** Automatically skips `/proc`, `/sys`, `/dev`, `/usr`, `/System`, `C:\Windows`, `C:\Program Files`, `.git`, `node_modules`, and virtual environments.
- **Defense-in-depth deletion guard (`is_safe_to_delete`):** Rejects relative paths, `..` traversal components, symlinks, root drives, and `$HOME`.
- **Explicit confirmation:** Always previews exact paths and reclaimable byte totals before permanent deletion.
- **Automatic cleanup:** Removes leftover empty `target/` shells (containing only `CACHEDIR.TAG` / `.rustc_info.json`) once their sub-artifacts are deleted.

---

## Architecture

```text
src/
├── main.rs      # Entry point, Rayon pool sizing, Wayland/Windows/macOS viewport setup
├── model.rs     # Artifact types, formatting, UTF-8 safe truncation, OS root helpers
├── scanner.rs   # Parallel non-blocking scanner & size/mtime measurement (rayon + walkdir)
├── cleaner.rs   # Safe background deletion worker, path guards, cross-platform file manager open
├── theme.rs     # Obsidian, Catppuccin Mocha, and Paper Light palettes
└── ui.rs        # Aligned table layout, segmented storage bar, filters, shortcuts, modals
```

---

## License

Dual-licensed under [MIT](LICENSE) or Apache-2.0 at your option.
