use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::Sender;

#[derive(Debug)]
pub enum CleanEvent {
    ItemStarted(usize),
    ItemFinished {
        id: usize,
        freed_bytes: u64,
        result: Result<(), String>,
    },
    Finished {
        total_freed: u64,
        deleted_count: usize,
        error_count: usize,
    },
}

#[derive(Debug, Clone)]
pub struct CleanJob {
    pub id: usize,
    pub path: PathBuf,
    pub size_bytes: u64,
}

pub fn is_safe_to_delete(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }

    // Reject path traversal components (`.` or `..`)
    if path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }

    // Count normal (non-root, non-prefix) path segments; require at least 3
    // e.g. /home/user/proj/target -> 4 normal components; C:\Users\user\proj\target -> 4
    let normal_depth = path
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_depth < 3 {
        return false;
    }

    if let Some(home) = dirs::home_dir() {
        if path == home {
            return false;
        }
    }

    // Reject symlinks themselves from recursive deletion tricks
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return false;
        }
    }

    true
}

pub fn open_in_file_manager(path: &Path) {
    let target = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };

    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(target).spawn();

    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(target).spawn();

    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(target).spawn();
}

fn cleanup_empty_target_parent(deleted_path: &Path) {
    let Some(parent) = deleted_path.parent() else {
        return;
    };
    if parent.file_name().is_none_or(|n| n != "target") {
        return;
    }
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let remaining: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect();

    let only_metadata = remaining.iter().all(|name| {
        matches!(
            name.as_str(),
            "CACHEDIR.TAG"
                | ".rustc_info.json"
                | ".cargo-lock"
                | ".cargo-build-lock"
                | ".cargo-artifact-lock"
        ) || (name == "tmp"
            && fs::read_dir(parent.join("tmp"))
                .map(|mut d| d.next().is_none())
                .unwrap_or(false))
    });

    if only_metadata && is_safe_to_delete(parent) {
        let _ = fs::remove_dir_all(parent);
    }
}

pub fn spawn_clean(
    jobs: Vec<CleanJob>,
    tx: Sender<CleanEvent>,
    repaint: impl Fn() + Send + Sync + 'static,
) {
    let repaint = Arc::new(repaint);
    std::thread::spawn(move || {
        let mut total_freed = 0u64;
        let mut deleted_count = 0usize;
        let mut error_count = 0usize;

        for job in jobs {
            let _ = tx.send(CleanEvent::ItemStarted(job.id));
            repaint();

            let res = if !is_safe_to_delete(&job.path) {
                Err(format!("Refused unsafe path: {}", job.path.display()))
            } else if !job.path.exists() {
                Ok(())
            } else if job.path.is_dir() {
                fs::remove_dir_all(&job.path)
                    .map(|()| cleanup_empty_target_parent(&job.path))
                    .map_err(|e| e.to_string())
            } else {
                fs::remove_file(&job.path).map_err(|e| e.to_string())
            };

            match res {
                Ok(()) => {
                    total_freed = total_freed.saturating_add(job.size_bytes);
                    deleted_count += 1;
                    let _ = tx.send(CleanEvent::ItemFinished {
                        id: job.id,
                        freed_bytes: job.size_bytes,
                        result: Ok(()),
                    });
                }
                Err(err) => {
                    error_count += 1;
                    let _ = tx.send(CleanEvent::ItemFinished {
                        id: job.id,
                        freed_bytes: 0,
                        result: Err(err),
                    });
                }
            }
            repaint();
        }

        let _ = tx.send(CleanEvent::Finished {
            total_freed,
            deleted_count,
            error_count,
        });
        repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_safe_to_delete() {
        assert!(!is_safe_to_delete(Path::new("/")));
        assert!(!is_safe_to_delete(Path::new("/home")));
        assert!(!is_safe_to_delete(Path::new("/home/aglegend")));
        assert!(!is_safe_to_delete(Path::new("relative/target/debug")));
        assert!(!is_safe_to_delete(Path::new(
            "/home/aglegend/proj/target/../../.."
        )));
        assert!(is_safe_to_delete(Path::new(
            "/home/aglegend/proj/target/debug"
        )));
    }
}
