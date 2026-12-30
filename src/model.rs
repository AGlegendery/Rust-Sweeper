use chrono::{DateTime, Local};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtifactKind {
    TargetDebug,
    TargetRelease,
    TargetOther,
    Fuzz,
    CargoCache,
    RustupTemp,
    TempFile,
}

impl ArtifactKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::TargetDebug => "DEBUG",
            Self::TargetRelease => "RELEASE",
            Self::TargetOther => "TARGET",
            Self::Fuzz => "FUZZ",
            Self::CargoCache => "CARGO",
            Self::RustupTemp => "RUSTUP",
            Self::TempFile => "TEMP",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::TargetDebug => "Debug",
            Self::TargetRelease => "Release",
            Self::TargetOther => "Other",
            Self::Fuzz => "Fuzz",
            Self::CargoCache => "Cargo Cache",
            Self::RustupTemp => "Rustup",
            Self::TempFile => "Temp",
        }
    }

    pub fn default_selected(self) -> bool {
        match self {
            Self::TargetDebug
            | Self::TargetOther
            | Self::Fuzz
            | Self::RustupTemp
            | Self::TempFile => true,
            Self::TargetRelease | Self::CargoCache => false,
        }
    }

    pub fn all() -> &'static [ArtifactKind] {
        &[
            Self::TargetDebug,
            Self::TargetRelease,
            Self::TargetOther,
            Self::Fuzz,
            Self::CargoCache,
            Self::RustupTemp,
            Self::TempFile,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemStatus {
    Ready,
    Deleting,
    Deleted,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct FoundItem {
    pub id: usize,
    pub path: PathBuf,
    pub project_name: String,
    pub kind: ArtifactKind,
    pub size_bytes: u64,
    pub file_count: u64,
    pub modified: Option<SystemTime>,
    pub selected: bool,
    pub status: ItemStatus,
}

impl FoundItem {
    pub fn is_active(&self) -> bool {
        !matches!(self.status, ItemStatus::Deleted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    SizeDesc,
    SizeAsc,
    OldestFirst,
    NewestFirst,
    NameAsc,
}

impl SortBy {
    pub fn label(self) -> &'static str {
        match self {
            Self::SizeDesc => "Largest first",
            Self::SizeAsc => "Smallest first",
            Self::OldestFirst => "Oldest first",
            Self::NewestFirst => "Newest first",
            Self::NameAsc => "Name (A-Z)",
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, &ch) in bytes.iter().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch as char);
    }
    out
}

pub fn format_age(modified: Option<SystemTime>) -> String {
    let Some(mtime) = modified else {
        return "—".to_string();
    };
    let Ok(elapsed) = SystemTime::now().duration_since(mtime) else {
        let dt: DateTime<Local> = mtime.into();
        return dt.format("%Y-%m-%d").to_string();
    };

    let secs = elapsed.as_secs();
    if secs < 60 {
        "just now".to_string()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else if secs < 86_400 * 30 {
        format!("{}d ago", secs / 86_400)
    } else if secs < 86_400 * 365 {
        format!("{}mo ago", secs / (86_400 * 30))
    } else {
        format!("{}y ago", secs / (86_400 * 365))
    }
}

pub fn shorten_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(h) = home {
        if let Ok(rel) = path.strip_prefix(h) {
            return format!("~/{}", rel.display());
        }
    }
    path.display().to_string()
}

pub fn truncate_left(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 4 {
        return s.to_string();
    }
    let skip = count - (max_chars - 3);
    let tail: String = s.chars().skip(skip).collect();
    format!("...{tail}")
}

pub fn truncate_middle(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 7 {
        return s.to_string();
    }
    let keep = max_chars - 3;
    let head_len = keep / 2;
    let tail_len = keep - head_len;
    let head: String = s.chars().take(head_len).collect();
    let tail: String = s.chars().skip(count - tail_len).collect();
    format!("{head}...{tail}")
}

pub fn system_root_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(drive) = std::env::var_os("SystemDrive") {
            let mut s = drive.to_string_lossy().to_string();
            if !s.ends_with('\\') {
                s.push('\\');
            }
            return PathBuf::from(s);
        }
        PathBuf::from("C:\\")
    }
    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("/")
    }
}

pub fn system_root_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "System Drive"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "Entire PC (/)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn test_format_count() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1,000");
        assert_eq!(format_count(130_992), "130,992");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn test_unicode_safe_truncation() {
        let persian = "~/پروژه/مسیر/خیلی/طولانی/target/debug";
        let left = truncate_left(persian, 18);
        assert!(left.starts_with("..."));
        assert!(left.chars().count() <= 18);

        let mid = truncate_middle(persian, 20);
        assert!(mid.contains("..."));
        assert!(mid.chars().count() <= 20);
    }
}
