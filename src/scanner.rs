use crate::model::{ArtifactKind, FoundItem, ItemStatus};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime};
use walkdir::{DirEntry, WalkDir};

#[derive(Debug)]
pub enum ScanEvent {
    Progress {
        current_dir: String,
        dirs_scanned: usize,
    },
    ItemFound(FoundItem),
    Finished {
        dirs_scanned: usize,
        elapsed: Duration,
        cancelled: bool,
    },
}

#[derive(Debug, Clone)]
struct Candidate {
    path: PathBuf,
    project_name: String,
    kind: ArtifactKind,
}

#[cfg(target_os = "linux")]
const SKIP_ABS_PREFIXES: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/boot",
    "/etc",
    "/usr",
    "/lib",
    "/lib64",
    "/bin",
    "/sbin",
    "/snap",
    "/nix",
    "/lost+found",
    "/var/lib/docker",
    "/var/lib/flatpak",
    "/var/lib/systemd",
    "/var/cache/pacman",
];

#[cfg(target_os = "macos")]
const SKIP_ABS_PREFIXES: &[&str] = &[
    "/System",
    "/Library",
    "/Applications",
    "/private/var",
    "/dev",
    "/cores",
    "/usr",
    "/bin",
    "/sbin",
    "/Volumes",
];

#[cfg(target_os = "windows")]
const SKIP_ABS_PREFIXES: &[&str] = &[
    "C:\\Windows",
    "C:\\Program Files",
    "C:\\Program Files (x86)",
    "C:\\ProgramData",
    "C:\\Recovery",
    "C:\\$Recycle.Bin",
    "C:\\System Volume Information",
];

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const SKIP_ABS_PREFIXES: &[&str] = &["/proc", "/sys", "/dev"];

const SKIP_DIR_NAMES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    ".Trash",
    "Trash",
    "$Recycle.Bin",
    "System Volume Information",
    ".npm",
    ".pnpm-store",
    ".bun",
    ".nvm",
    ".mozilla",
    ".chromium",
];

fn should_skip_dir(entry: &DirEntry, root: &Path) -> bool {
    let path = entry.path();
    if path == root {
        return false;
    }

    if let Some(s) = path.to_str() {
        for prefix in SKIP_ABS_PREFIXES {
            #[cfg(target_os = "windows")]
            {
                let s_low = s.to_ascii_lowercase();
                let p_low = prefix.to_ascii_lowercase();
                if s_low == p_low || s_low.starts_with(&format!("{p_low}\\")) {
                    return true;
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                if s == *prefix || s.starts_with(&format!("{prefix}/")) {
                    return true;
                }
            }
        }
    }

    if let Some(name) = entry.file_name().to_str() {
        if SKIP_DIR_NAMES.contains(&name) {
            return true;
        }
    }

    false
}

pub fn measure_path(path: &Path, cancel: &AtomicBool) -> (u64, u64, Option<SystemTime>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0, None);
    };
    let root_mtime = meta.modified().ok();

    if meta.is_file() {
        return (meta.len(), 1, root_mtime);
    }

    let Ok(read_dir) = fs::read_dir(path) else {
        return (0, 0, root_mtime);
    };
    let children: Vec<PathBuf> = read_dir.flatten().map(|e| e.path()).collect();

    let (total_size, total_files, latest_mtime) = children
        .par_iter()
        .map(|child| {
            if cancel.load(Ordering::Relaxed) {
                return (0u64, 0u64, None);
            }
            let child_mtime = fs::symlink_metadata(child)
                .ok()
                .and_then(|m| m.modified().ok());
            let mut size = 0u64;
            let mut files = 0u64;
            for entry in WalkDir::new(child)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if entry.file_type().is_file() {
                    if let Ok(m) = entry.metadata() {
                        size = size.saturating_add(m.len());
                        files = files.saturating_add(1);
                    }
                }
            }
            (size, files, child_mtime)
        })
        .reduce(
            || (0, 0, root_mtime),
            |a, b| {
                let newest = match (a.2, b.2) {
                    (Some(t1), Some(t2)) => Some(t1.max(t2)),
                    (Some(t), None) | (None, Some(t)) => Some(t),
                    (None, None) => None,
                };
                (a.0.saturating_add(b.0), a.1.saturating_add(b.1), newest)
            },
        );

    (total_size, total_files, latest_mtime.or(root_mtime))
}

fn inspect_target_dir(project_dir: &Path, target_dir: &Path, out: &mut Vec<Candidate>) {
    let project_name = project_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("rust-project")
        .to_string();

    if project_name == "fuzz" {
        out.push(Candidate {
            path: target_dir.to_path_buf(),
            project_name: parent_project_label(project_dir, "fuzz/target"),
            kind: ArtifactKind::Fuzz,
        });
        return;
    }

    let Ok(entries) = fs::read_dir(target_dir) else {
        return;
    };

    let mut sub_candidates = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };

        let kind = match name.as_str() {
            "debug" => Some(ArtifactKind::TargetDebug),
            "release" => Some(ArtifactKind::TargetRelease),
            "doc" | "tmp" | "rls" | "rust-analyzer" | "llvm-cov" | "package" | "criterion"
            | "tarpaulin" | "nextest" | "wheels" | "maturin" | "dx" => {
                Some(ArtifactKind::TargetOther)
            }
            n if n.starts_with("flycheck")
                || n.contains("-unknown-")
                || n.contains("-apple-")
                || n.contains("-pc-")
                || n.contains("-linux-")
                || n.starts_with("wasm32")
                || n.starts_with("aarch64")
                || n.starts_with("x86_64") =>
            {
                Some(ArtifactKind::TargetOther)
            }
            _ => None,
        };

        if let Some(k) = kind {
            sub_candidates.push(Candidate {
                path: p,
                project_name: project_name.clone(),
                kind: k,
            });
        }
    }

    if sub_candidates.is_empty() {
        if target_dir.join("CACHEDIR.TAG").exists() || target_dir.join(".rustc_info.json").exists()
        {
            out.push(Candidate {
                path: target_dir.to_path_buf(),
                project_name,
                kind: ArtifactKind::TargetOther,
            });
        }
    } else {
        out.extend(sub_candidates);
    }
}

fn parent_project_label(dir: &Path, suffix: &str) -> String {
    dir.parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .map(|parent| format!("{parent} ({suffix})"))
        .unwrap_or_else(|| suffix.to_string())
}

fn collect_global_rust_caches(root: &Path, seen: &mut HashSet<PathBuf>, out: &mut Vec<Candidate>) {
    let Some(home) = dirs::home_dir() else {
        return;
    };

    if !home.starts_with(root) && !root.starts_with(&home) {
        return;
    }

    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cargo"));

    let rustup_home = std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".rustup"));

    let cache_dir = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));

    let globals = [
        (
            cargo_home.join("registry").join("cache"),
            "Cargo Registry Cache",
            ArtifactKind::CargoCache,
        ),
        (
            cargo_home.join("registry").join("src"),
            "Cargo Registry Sources",
            ArtifactKind::CargoCache,
        ),
        (
            cargo_home.join("git").join("checkouts"),
            "Cargo Git Checkouts",
            ArtifactKind::CargoCache,
        ),
        (
            cargo_home.join("git").join("db"),
            "Cargo Git DB Cache",
            ArtifactKind::CargoCache,
        ),
        (
            rustup_home.join("downloads"),
            "Rustup Downloads",
            ArtifactKind::RustupTemp,
        ),
        (
            rustup_home.join("tmp"),
            "Rustup Temp",
            ArtifactKind::RustupTemp,
        ),
        (
            cache_dir.join("rust-analyzer"),
            "rust-analyzer Cache",
            ArtifactKind::CargoCache,
        ),
    ];

    for (path, label, kind) in globals {
        if path.starts_with(root) && path.exists() && seen.insert(path.clone()) {
            out.push(Candidate {
                path,
                project_name: label.to_string(),
                kind,
            });
        }
    }
}

pub fn spawn_scan(
    root: PathBuf,
    tx: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    let repaint = Arc::new(repaint);
    std::thread::spawn(move || {
        let start = Instant::now();
        let next_id = AtomicUsize::new(1);
        let mut dirs_scanned = 0usize;
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut global_candidates = Vec::new();
        let mut last_progress = Instant::now();

        collect_global_rust_caches(&root, &mut seen, &mut global_candidates);
        for cand in global_candidates {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let (size_bytes, file_count, modified) = measure_path(&cand.path, &cancel);
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if size_bytes > 0 {
                let item = FoundItem {
                    id: next_id.fetch_add(1, Ordering::Relaxed),
                    path: cand.path,
                    project_name: cand.project_name,
                    kind: cand.kind,
                    size_bytes,
                    file_count,
                    modified,
                    selected: cand.kind.default_selected(),
                    status: ItemStatus::Ready,
                };
                let _ = tx.send(ScanEvent::ItemFound(item));
                repaint();
            }
        }

        let mut it = WalkDir::new(&root).follow_links(false).into_iter();
        while let Some(entry_res) = it.next() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(entry) = entry_res else {
                continue;
            };

            let ft = entry.file_type();
            let path = entry.path();

            if ft.is_dir() {
                if should_skip_dir(&entry, &root) {
                    it.skip_current_dir();
                    continue;
                }

                if let Some(name) = entry.file_name().to_str() {
                    if name == ".cargo" || name == ".rustup" {
                        it.skip_current_dir();
                        continue;
                    }
                }

                dirs_scanned += 1;
                if last_progress.elapsed() >= Duration::from_millis(80) {
                    last_progress = Instant::now();
                    let _ = tx.send(ScanEvent::Progress {
                        current_dir: path.display().to_string(),
                        dirs_scanned,
                    });
                    repaint();
                }

                if entry.file_name() == "target" {
                    let parent = path.parent();
                    let is_rust_target = path.join("CACHEDIR.TAG").exists()
                        || parent.is_some_and(|p| p.join("Cargo.toml").exists());

                    if is_rust_target {
                        it.skip_current_dir();
                        let project_dir = parent.unwrap_or(path);
                        let mut cands = Vec::new();
                        inspect_target_dir(project_dir, path, &mut cands);

                        for cand in cands {
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            if !seen.insert(cand.path.clone()) {
                                continue;
                            }
                            let (size_bytes, file_count, modified) =
                                measure_path(&cand.path, &cancel);
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            if size_bytes > 0 {
                                let item = FoundItem {
                                    id: next_id.fetch_add(1, Ordering::Relaxed),
                                    path: cand.path,
                                    project_name: cand.project_name,
                                    kind: cand.kind,
                                    size_bytes,
                                    file_count,
                                    modified,
                                    selected: cand.kind.default_selected(),
                                    status: ItemStatus::Ready,
                                };
                                let _ = tx.send(ScanEvent::ItemFound(item));
                                repaint();
                            }
                        }
                        continue;
                    }
                }

                if let Some(name) = entry.file_name().to_str() {
                    if (name == "artifacts" || name == "corpus")
                        && path.parent().is_some_and(|p| {
                            p.file_name().is_some_and(|n| n == "fuzz")
                                && p.join("Cargo.toml").exists()
                        })
                    {
                        it.skip_current_dir();
                        if seen.insert(path.to_path_buf()) {
                            let (size_bytes, file_count, modified) = measure_path(path, &cancel);
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            if size_bytes > 0 {
                                let fuzz_dir = path.parent().unwrap_or(path);
                                let item = FoundItem {
                                    id: next_id.fetch_add(1, Ordering::Relaxed),
                                    path: path.to_path_buf(),
                                    project_name: parent_project_label(
                                        fuzz_dir,
                                        &format!("fuzz/{name}"),
                                    ),
                                    kind: ArtifactKind::Fuzz,
                                    size_bytes,
                                    file_count,
                                    modified,
                                    selected: true,
                                    status: ItemStatus::Ready,
                                };
                                let _ = tx.send(ScanEvent::ItemFound(item));
                                repaint();
                            }
                        }
                        continue;
                    }
                }
            } else if ft.is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    let is_rust_junk = name.ends_with(".rs.bk")
                        || (name.starts_with("rustc-ice-") && name.ends_with(".txt"));

                    if is_rust_junk && seen.insert(path.to_path_buf()) {
                        let (size_bytes, file_count, modified) = measure_path(path, &cancel);
                        let project_name = path
                            .parent()
                            .and_then(|p| p.file_name())
                            .and_then(|s| s.to_str())
                            .unwrap_or("rust-temp")
                            .to_string();
                        let item = FoundItem {
                            id: next_id.fetch_add(1, Ordering::Relaxed),
                            path: path.to_path_buf(),
                            project_name: format!("{project_name} ({name})"),
                            kind: ArtifactKind::TempFile,
                            size_bytes,
                            file_count,
                            modified,
                            selected: true,
                            status: ItemStatus::Ready,
                        };
                        let _ = tx.send(ScanEvent::ItemFound(item));
                        repaint();
                    }
                }
            }
        }

        let _ = tx.send(ScanEvent::Finished {
            dirs_scanned,
            elapsed: start.elapsed(),
            cancelled: cancel.load(Ordering::Relaxed),
        });
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn test_measure_path_counts_and_sizes() {
        let dir = std::env::temp_dir().join(format!("rust_sweeper_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.bin"), vec![0u8; 1024]).unwrap();
        fs::write(dir.join("sub").join("b.bin"), vec![1u8; 2048]).unwrap();

        let cancel = AtomicBool::new(false);
        let (bytes, files, mtime) = measure_path(&dir, &cancel);
        assert_eq!(bytes, 3072);
        assert_eq!(files, 2);
        assert!(mtime.is_some());

        let _ = fs::remove_dir_all(&dir);
    }
}
