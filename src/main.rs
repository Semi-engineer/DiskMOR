use eframe::egui;
use sysinfo::Disks;
use thousands::Separable;
use std::path::{Path, PathBuf};
use std::fs;
use poll_promise::Promise;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

mod frame;

fn main() -> eframe::Result {
    let options = frame::configure_native_options();
    
    eframe::run_native(
        "DiskMOR",
        options,
        Box::new(|_cc| Ok(Box::new(DiskMorApp::default()))),
    )
}

struct DiskInfo {
    name: String,
    mount_point: String,
    file_system: String,
    total_space: u64,
    available_space: u64,
    used_space: u64,
    usage_percentage: f32,
}

impl Clone for DiskInfo {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            mount_point: self.mount_point.clone(),
            file_system: self.file_system.clone(),
            total_space: self.total_space,
            available_space: self.available_space,
            used_space: self.used_space,
            usage_percentage: self.usage_percentage,
        }
    }
}

#[derive(Clone)]
struct FolderInfo {
    path: PathBuf,
    name: String,
    size: u64,
    is_dir: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum ScanMode {
    Shallow,  // Only immediate children, no recursive size calculation
    Deep,     // Full recursive size calculation
}

struct ScanProgress {
    files_scanned: Arc<AtomicU64>,
    folders_scanned: Arc<AtomicU64>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
}

impl ScanProgress {
    fn new() -> Self {
        Self {
            files_scanned: Arc::new(AtomicU64::new(0)),
            folders_scanned: Arc::new(AtomicU64::new(0)),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
    
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
    
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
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

struct DiskMorApp {
    disks: Vec<DiskInfo>,
    last_update: std::time::Instant,
    current_path: Option<PathBuf>,
    folder_contents: Vec<FolderInfo>,
    scanning: bool,
    scan_progress: String,
    scan_promise: Option<Promise<Vec<FolderInfo>>>,
    scan_mode: ScanMode,
    scan_stats: Option<ScanProgress>,
    search_query: String,
    sort_by: SortBy,
}

#[derive(Clone, Copy, PartialEq)]
enum SortBy {
    Name,
    Size,
    Type,
}

impl Default for DiskMorApp {
    fn default() -> Self {
        Self {
            disks: Vec::new(),
            last_update: std::time::Instant::now(),
            current_path: None,
            folder_contents: Vec::new(),
            scanning: false,
            scan_progress: String::new(),
            scan_promise: None,
            scan_mode: ScanMode::Shallow, // Default to fast mode
            scan_stats: None,
            search_query: String::new(),
            sort_by: SortBy::Size,
        }
    }
}

impl DiskMorApp {
    fn refresh_disks(&mut self) {
        self.disks.clear();
        let disks = Disks::new_with_refreshed_list();
        
        for disk in disks.list() {
            let total = disk.total_space();
            let available = disk.available_space();
            let used = total - available;
            let usage_pct = if total > 0 {
                (used as f64 / total as f64 * 100.0) as f32
            } else {
                0.0
            };
            
            self.disks.push(DiskInfo {
                name: disk.name().to_string_lossy().to_string(),
                mount_point: disk.mount_point().to_string_lossy().to_string(),
                file_system: disk.file_system().to_string_lossy().to_string(),
                total_space: total,
                available_space: available,
                used_space: used,
                usage_percentage: usage_pct,
            });
        }
        
        self.last_update = std::time::Instant::now();
    }
    
    fn filter_and_sort_contents(&mut self) {
        let mut contents = self.folder_contents.clone();
        
        // Filter by search query
        if !self.search_query.is_empty() {
            let query = self.search_query.to_lowercase();
            contents.retain(|item| item.name.to_lowercase().contains(&query));
        }
        
        // Sort
        match self.sort_by {
            SortBy::Name => {
                contents.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            }
            SortBy::Size => {
                contents.sort_by(|a, b| b.size.cmp(&a.size));
            }
            SortBy::Type => {
                contents.sort_by(|a, b| {
                    // Folders first, then by extension
                    match (a.is_dir, b.is_dir) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => {
                            let ext_a = Path::new(&a.name)
                                .extension()
                                .and_then(|s| s.to_str())
                                .unwrap_or("");
                            let ext_b = Path::new(&b.name)
                                .extension()
                                .and_then(|s| s.to_str())
                                .unwrap_or("");
                            ext_a.cmp(ext_b)
                        }
                    }
                });
            }
        }
        
        self.folder_contents = contents;
    }
    
    fn open_in_explorer(&self, path: &Path) {
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(path)
                .spawn();
        }
        
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(path)
                .spawn();
        }
        
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open")
                .arg(path)
                .spawn();
        }
    }
    
    fn copy_path_to_clipboard(&self, path: &Path, ctx: &egui::Context) {
        ctx.copy_text(path.to_string_lossy().to_string());
    }
    
    fn start_scan_folder(&mut self, path: PathBuf) {
        self.scanning = true;
        self.folder_contents.clear();
        
        let mode_str = match self.scan_mode {
            ScanMode::Shallow => "Quick",
            ScanMode::Deep => "Deep",
        };
        self.scan_progress = format!("{} scanning {}...", mode_str, path.display());
        
        let scan_mode = self.scan_mode;
        let progress = ScanProgress::new();
        self.scan_stats = Some(progress.clone());
        
        // Start async scanning (thread will yield periodically for UI responsiveness)
        self.scan_promise = Some(Promise::spawn_thread("scan_folder", move || {
            Self::scan_folder_async(&path, scan_mode, &progress)
        }));
    }
    
    fn scan_folder_async(path: &Path, mode: ScanMode, progress: &ScanProgress) -> Vec<FolderInfo> {
        let mut contents = Vec::new();
        
        if let Ok(entries) = fs::read_dir(path) {
            let entries: Vec<_> = entries.flatten().collect();
            progress.folders_scanned.fetch_add(1, Ordering::Relaxed);
            
            // Use simple sequential scan with parallel for each folder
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
                                Self::estimate_dir_size_simple(&entry_path, progress)
                            } else {
                                progress.files_scanned.fetch_add(1, Ordering::Relaxed);
                                entry.metadata().map(|m| m.len()).unwrap_or(0)
                            }
                        }
                        ScanMode::Deep => {
                            if is_dir {
                                Self::get_dir_size_simple(&entry_path, progress, 0)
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
        const MAX_DEPTH: u32 = 20; // Reduced max depth
        const YIELD_EVERY: u64 = 100; // Yield to UI every N files
        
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
                        
                        // Yield to UI thread every N files to prevent lag
                        if file_count % YIELD_EVERY == 0 {
                            std::thread::sleep(std::time::Duration::from_micros(100));
                        }
                    } else if metadata.is_dir() {
                        progress.folders_scanned.fetch_add(1, Ordering::Relaxed);
                        total += Self::get_dir_size_simple(&entry_path, progress, depth + 1);
                        
                        // Yield after each subfolder to keep UI responsive
                        if depth < 3 { // Only yield in shallow depths
                            std::thread::sleep(std::time::Duration::from_micros(50));
                        }
                    }
                }
            }
        }
        
        total
    }
    
    fn format_bytes(bytes: u64) -> String {
        const KB: u64 = 1024;
        const MB: u64 = KB * 1024;
        const GB: u64 = MB * 1024;
        const TB: u64 = GB * 1024;
        
        if bytes >= TB {
            format!("{:.2} TB", bytes as f64 / TB as f64)
        } else if bytes >= GB {
            format!("{:.2} GB", bytes as f64 / GB as f64)
        } else if bytes >= MB {
            format!("{:.2} MB", bytes as f64 / MB as f64)
        } else if bytes >= KB {
            format!("{:.2} KB", bytes as f64 / KB as f64)
        } else {
            format!("{} B", bytes.separate_with_commas())
        }
    }
}

impl eframe::App for DiskMorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Check if scan is complete
        if let Some(promise) = &self.scan_promise {
            if let Some(result) = promise.ready() {
                self.folder_contents = result.clone();
                self.scanning = false;
                self.scan_progress.clear();
                self.scan_promise = None;
            }
        }
        
        // Auto-refresh every 5 seconds
        if self.disks.is_empty() || self.last_update.elapsed().as_secs() >= 5 {
            self.refresh_disks();
        }
        
        let mut action = None; // Store actions to execute after UI
        
        // Custom title bar (frameless with drag support)
        egui::TopBottomPanel::top("title_bar")
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                frame::render_custom_title_bar(ctx, ui, "DiskMOR");
            });
        
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(5.0);
            
            ui.horizontal(|ui| {
                if ui.button("🔄 Refresh Disks").clicked() {
                    action = Some(Action::RefreshDisks);
                }
                
                if self.current_path.is_some() {
                    if ui.button("⬅️ Back to Disks").clicked() {
                        action = Some(Action::BackToDisks);
                    }
                    
                    if let Some(current_path) = &self.current_path {
                        if let Some(parent) = current_path.parent() {
                            if ui.button("⬆️ Parent Folder").clicked() {
                                action = Some(Action::GoToParent(parent.to_path_buf()));
                            }
                        }
                    }
                    
                    ui.separator();
                    
                    // Scan mode toggle
                    ui.label("Scan:");
                    if ui.selectable_label(self.scan_mode == ScanMode::Shallow, "⚡ Quick").clicked() {
                        self.scan_mode = ScanMode::Shallow;
                    }
                    if ui.selectable_label(self.scan_mode == ScanMode::Deep, "🔍 Deep").clicked() {
                        self.scan_mode = ScanMode::Deep;
                    }
                }
                
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!(
                        "Last updated: {:.0}s ago",
                        self.last_update.elapsed().as_secs_f32()
                    ));
                });
            });
            
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);
            
            if self.scanning {
                ui.vertical_centered(|ui| {
                    ui.add_space(50.0);
                    ui.heading(&self.scan_progress);
                    ui.add_space(20.0);
                    ui.spinner();
                    ui.add_space(10.0);
                    
                    // Show progress stats
                    if let Some(stats) = &self.scan_stats {
                        let files = stats.files_scanned.load(Ordering::Relaxed);
                        let folders = stats.folders_scanned.load(Ordering::Relaxed);
                        ui.label(format!("Scanned: {} files, {} folders", 
                            files.separate_with_commas(),
                            folders.separate_with_commas()
                        ));
                        ui.add_space(10.0);
                    }
                    
                    let mode_hint = match self.scan_mode {
                        ScanMode::Shallow => "Quick scan: estimating folder sizes (very fast)",
                        ScanMode::Deep => "Deep scan: calculating exact sizes (max depth: 20 levels)",
                    };
                    ui.label(mode_hint);
                    
                    ui.add_space(20.0);
                    
                    // Cancel button
                    if ui.button("❌ Cancel Scan").clicked() {
                        if let Some(stats) = &self.scan_stats {
                            stats.cancel();
                        }
                        action = Some(Action::CancelScan);
                    }
                });
                ctx.request_repaint(); // Keep repainting while scanning
                return;
            }
            
            // Show current path
            if let Some(current_path) = &self.current_path {
                ui.horizontal(|ui| {
                    ui.label("📂 Current Path:");
                    ui.label(
                        egui::RichText::new(current_path.display().to_string())
                            .color(egui::Color32::from_rgb(100, 200, 255))
                    );
                    
                    // Copy path button
                    if ui.button("📋 Copy").clicked() {
                        self.copy_path_to_clipboard(&current_path, ctx);
                    }
                    
                    // Open in Explorer button
                    if ui.button("📂 Open").clicked() {
                        self.open_in_explorer(&current_path);
                    }
                });
                
                // Search and Sort controls
                ui.horizontal(|ui| {
                    ui.label("🔍");
                    let search_changed = ui.text_edit_singleline(&mut self.search_query).changed();
                    
                    ui.separator();
                    ui.label("Sort:");
                    
                    if ui.selectable_label(self.sort_by == SortBy::Size, "Size").clicked() {
                        self.sort_by = SortBy::Size;
                        self.filter_and_sort_contents();
                    }
                    if ui.selectable_label(self.sort_by == SortBy::Name, "Name").clicked() {
                        self.sort_by = SortBy::Name;
                        self.filter_and_sort_contents();
                    }
                    if ui.selectable_label(self.sort_by == SortBy::Type, "Type").clicked() {
                        self.sort_by = SortBy::Type;
                        self.filter_and_sort_contents();
                    }
                    
                    if search_changed {
                        self.filter_and_sort_contents();
                    }
                });
                
                ui.add_space(10.0);
                
                // Show folder contents
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let folder_contents = self.folder_contents.clone();
                    
                    if folder_contents.is_empty() {
                        if self.search_query.is_empty() {
                            ui.label("No items in this folder");
                        } else {
                            ui.label(format!("No results found for '{}'", self.search_query));
                        }
                    } else {
                        ui.label(format!("Showing {} items", folder_contents.len()));
                        ui.add_space(5.0);
                        
                        for folder in &folder_contents {
                            ui.group(|ui| {
                                ui.set_min_width(ui.available_width());
                                
                                ui.horizontal(|ui| {
                                    let icon = if folder.is_dir { "📁" } else { "📄" };
                                    
                                    if folder.is_dir {
                                        if ui.button(format!("{} {}", icon, folder.name)).clicked() {
                                            action = Some(Action::OpenFolder(folder.path.clone()));
                                        }
                                    } else {
                                        ui.label(format!("{} {}", icon, folder.name));
                                    }
                                    
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        // Context menu
                                        ui.menu_button("⋮", |ui| {
                                            if ui.button("📋 Copy Path").clicked() {
                                                self.copy_path_to_clipboard(&folder.path, ctx);
                                                ui.close_menu();
                                            }
                                            if ui.button("📂 Open Location").clicked() {
                                                if let Some(parent) = folder.path.parent() {
                                                    self.open_in_explorer(parent);
                                                }
                                                ui.close_menu();
                                            }
                                        });
                                        
                                        let size_text = Self::format_bytes(folder.size);
                                        let size_label = if folder.is_dir && self.scan_mode == ScanMode::Shallow {
                                            format!("~{}", size_text) // Show ~ for estimated sizes
                                        } else {
                                            size_text
                                        };
                                        
                                        ui.label(
                                            egui::RichText::new(size_label)
                                                .color(egui::Color32::from_rgb(255, 200, 100))
                                        );
                                    });
                                });
                            });
                            ui.add_space(5.0);
                        }
                    }
                });
            } else {
                // Show disks
                if self.disks.is_empty() {
                    ui.label("No disks found or loading...");
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let disks = self.disks.clone();
                        for disk in &disks {
                            ui.group(|ui| {
                                ui.set_min_width(ui.available_width());
                                
                                // Disk header
                                ui.horizontal(|ui| {
                                    ui.heading(&disk.name);
                                    ui.label(format!("({})", disk.file_system));
                                });
                                
                                ui.label(format!("Mount: {}", disk.mount_point));
                                ui.add_space(5.0);
                                
                                // Usage bar
                                let progress_bar_height = 30.0;
                                let (rect, _response) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), progress_bar_height),
                                    egui::Sense::hover(),
                                );
                                
                                // Draw background
                                ui.painter().rect_filled(
                                    rect,
                                    2.0,
                                    egui::Color32::from_gray(50),
                                );
                                
                                // Draw usage bar with color based on percentage
                                let usage_width = rect.width() * (disk.usage_percentage / 100.0);
                                let usage_rect = egui::Rect::from_min_size(
                                    rect.min,
                                    egui::vec2(usage_width, rect.height()),
                                );
                                
                                let color = if disk.usage_percentage >= 90.0 {
                                    egui::Color32::from_rgb(220, 50, 50) // Red
                                } else if disk.usage_percentage >= 75.0 {
                                    egui::Color32::from_rgb(230, 150, 50) // Orange
                                } else {
                                    egui::Color32::from_rgb(50, 150, 220) // Blue
                                };
                                
                                ui.painter().rect_filled(usage_rect, 2.0, color);
                                
                                // Draw percentage text
                                let text = format!("{:.1}% used", disk.usage_percentage);
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &text,
                                    egui::FontId::proportional(16.0),
                                    egui::Color32::WHITE,
                                );
                                
                                ui.add_space(5.0);
                                
                                // Storage info
                                ui.horizontal(|ui| {
                                    ui.label("Used:");
                                    ui.label(
                                        egui::RichText::new(Self::format_bytes(disk.used_space))
                                            .color(egui::Color32::from_rgb(255, 200, 100)),
                                    );
                                    ui.label(" | ");
                                    ui.label("Available:");
                                    ui.label(
                                        egui::RichText::new(Self::format_bytes(disk.available_space))
                                            .color(egui::Color32::from_rgb(100, 255, 150)),
                                    );
                                    ui.label(" | ");
                                    ui.label("Total:");
                                    ui.label(
                                        egui::RichText::new(Self::format_bytes(disk.total_space))
                                            .color(egui::Color32::from_rgb(150, 180, 255)),
                                    );
                                });
                                
                                ui.add_space(5.0);
                                
                                // Browse button
                                if ui.button("📂 Browse Folders").clicked() {
                                    action = Some(Action::BrowseDisk(disk.mount_point.clone()));
                                }
                            });
                            
                            ui.add_space(10.0);
                        }
                    });
                }
            }
        });
        
        // Execute actions after UI is done
        if let Some(action) = action {
            match action {
                Action::RefreshDisks => {
                    self.refresh_disks();
                    self.current_path = None;
                    self.folder_contents.clear();
                }
                Action::BackToDisks => {
                    self.current_path = None;
                    self.folder_contents.clear();
                }
                Action::GoToParent(path) => {
                    self.current_path = Some(path.clone());
                    self.start_scan_folder(path);
                }
                Action::OpenFolder(path) => {
                    self.current_path = Some(path.clone());
                    self.start_scan_folder(path);
                }
                Action::BrowseDisk(mount_point) => {
                    let mount_path = PathBuf::from(mount_point);
                    self.current_path = Some(mount_path.clone());
                    self.start_scan_folder(mount_path);
                }
                Action::CancelScan => {
                    self.scanning = false;
                    self.scan_promise = None;
                    self.scan_stats = None;
                    self.scan_progress.clear();
                }
            }
        }
        
        // Request repaint for auto-refresh (but not too frequently during scan)
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

enum Action {
    RefreshDisks,
    BackToDisks,
    GoToParent(PathBuf),
    OpenFolder(PathBuf),
    BrowseDisk(String),
    CancelScan,
}
