use std::path::Path;
use std::fs;
use std::sync::atomic::Ordering;
use crate::types::{FolderInfo, ScanMode, ScanProgress};

pub fn scan_folder_async(path: &Path, mode: ScanMode, progress: &ScanProgress) -> Vec<FolderInfo> {
    let mut contents = Vec::new();
    
    if let Ok(entries) = fs::read_dir(path) {
        let entries: Vec<_> = entries.flatten().collect();
        progress.folders_scanned.fetch_add(1, Ordering::Relaxed);
        
        // Use simple sequential scan
        contents = entries
            .into_iter()
            .filter_map(|entry| {
                if progress.is_cancelled() {
                    return None;
                }
                
                let entry_path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry_path.is_dir();
                
                let size = match mode {
                    ScanMode::Shallow => {
                        if is_dir {
                            estimate_dir_size_simple(&entry_path, progress)
                        } else {
                            progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                            entry.metadata().map(|m| m.len()).unwrap_or(0)
                        }
                    }
                    ScanMode::Deep => {
                        if is_dir {
                            get_dir_size_simple(&entry_path, progress, 0)
                        } else {
                            progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                            entry.metadata().map(|m| m.len()).unwrap_or(0)
                        }
                    }
                };
                
                Some(FolderInfo {
                    path: entry_path,
                    name,
                    size,
                    is_dir,
                })
            })
            .collect();
    }
    
    // Sort by size (largest first) if not cancelled
    if !progress.is_cancelled() {
        contents.sort_by(|a, b| b.size.cmp(&a.size));
    }
    contents
}

// Simple shallow estimation
fn estimate_dir_size_simple(path: &Path, progress: &ScanProgress) -> u64 {
    if progress.is_cancelled() {
        return 0;
    }
    
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if progress.is_cancelled() {
                break;
            }
            if let Ok(metadata) = entry.metadata() {
                if metadata.is_file() {
                    total += metadata.len();
                    progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    total
}

// Simple recursive with depth limit and yielding for UI responsiveness
fn get_dir_size_simple(path: &Path, progress: &ScanProgress, depth: u32) -> u64 {
    const MAX_DEPTH: u32 = 20;
    const YIELD_EVERY: u64 = 100;
    
    if depth > MAX_DEPTH || progress.is_cancelled() {
        return 0;
    }
    
    let mut total = 0u64;
    let mut file_count = 0u64;
    
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if progress.is_cancelled() {
                break;
            }
            
            let entry_path = entry.path();
            
            if let Ok(metadata) = entry.metadata() {
                if metadata.is_file() {
                    total += metadata.len();
                    progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                    file_count += 1;
                    
                    // Yield to UI thread every N files
                    if file_count % YIELD_EVERY == 0 {
                        std::thread::sleep(std::time::Duration::from_micros(100));
                    }
                } else if metadata.is_dir() {
                    progress.folders_scanned.fetch_add(1, Ordering::Relaxed);
                    total += get_dir_size_simple(&entry_path, progress, depth + 1);
                    
                    // Yield after each subfolder
                    if depth < 3 {
                        std::thread::sleep(std::time::Duration::from_micros(50));
                    }
                }
            }
        }
    }
    
    total
}
