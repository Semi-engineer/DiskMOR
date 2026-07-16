use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicBool};
use std::sync::Arc;

#[derive(Clone)]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_space: u64,
    pub available_space: u64,
    pub used_space: u64,
    pub usage_percentage: f32,
}

#[derive(Clone)]
pub struct FolderInfo {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ScanMode {
    Shallow,  // Only immediate children, no recursive size calculation
    Deep,     // Full recursive size calculation
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortBy {
    Name,
    Size,
    Type,
}

pub struct ScanProgress {
    pub files_scanned: Arc<AtomicU64>,
    pub folders_scanned: Arc<AtomicU64>,
    pub cancelled: Arc<AtomicBool>,
}

impl ScanProgress {
    pub fn new() -> Self {
        Self {
            files_scanned: Arc::new(AtomicU64::new(0)),
            folders_scanned: Arc::new(AtomicU64::new(0)),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    
    pub fn cancel(&self) {
        self.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Clone for ScanProgress {
    fn clone(&self) -> Self {
        Self {
            files_scanned: Arc::clone(&self.files_scanned),
            folders_scanned: Arc::clone(&self.folders_scanned),
            cancelled: Arc::clone(&self.cancelled),
        }
    }
}

pub enum Action {
    RefreshDisks,
    BackToDisks,
    GoToParent(PathBuf),
    OpenFolder(PathBuf),
    BrowseDisk(String),
    CancelScan,
}
