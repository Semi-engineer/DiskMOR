use eframe::egui;
use sysinfo::Disks;
use poll_promise::Promise;
use std::path::{Path, PathBuf};
use thousands::Separable;
use std::sync::atomic::Ordering;

use crate::types::*;
use crate::scanner;
use crate::utils;
use crate::frame;

pub struct DiskMorApp {
    pub disks: Vec<DiskInfo>,
    pub last_update: std::time::Instant,
    pub current_path: Option<PathBuf>,
    pub folder_contents: Vec<FolderInfo>,
    pub scanning: bool,
    pub scan_progress: String,
    pub scan_promise: Option<Promise<Vec<FolderInfo>>>,
    pub scan_mode: ScanMode,
    pub scan_stats: Option<ScanProgress>,
    pub search_query: String,
    pub sort_by: SortBy,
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
            scan_mode: ScanMode::Shallow,
            scan_stats: None,
            search_query: String::new(),
            sort_by: SortBy::Size,
        }
    }
}

impl DiskMorApp {
    pub fn refresh_disks(&mut self) {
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
    
    pub fn filter_and_sort_contents(&mut self) {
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
    
    pub fn start_scan_folder(&mut self, path: PathBuf) {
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
        
        self.scan_promise = Some(Promise::spawn_thread("scan_folder", move || {
            scanner::scan_folder_async(&path, scan_mode, &progress)
        }));
    }
    
    pub fn handle_action(&mut self, action: Action) {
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
        
        let mut action = None;
        
        // Custom title bar
        egui::TopBottomPanel::top("title_bar")
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                frame::render_custom_title_bar(ctx, ui, "DiskMOR");
            });
        
        egui::CentralPanel::default().show(ctx, |ui| {
            render_toolbar(self, ui, &mut action);
            
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);
            
            if self.scanning {
                render_scanning_view(self, ui, ctx, &mut action);
                ctx.request_repaint();
                return;
            }
            
            if self.current_path.is_some() {
                render_folder_view(self, ui, ctx, &mut action);
            } else {
                render_disk_list(self, ui, &mut action);
            }
        });
        
        // Execute actions
        if let Some(action) = action {
            self.handle_action(action);
        }
        
        // Request repaint
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

fn render_toolbar(app: &mut DiskMorApp, ui: &mut egui::Ui, action: &mut Option<Action>) {
    ui.add_space(5.0);
    
    ui.horizontal(|ui| {
        if ui.button("🔄 Refresh Disks").clicked() {
            *action = Some(Action::RefreshDisks);
        }
        
        if app.current_path.is_some() {
            if ui.button("⬅️ Back to Disks").clicked() {
                *action = Some(Action::BackToDisks);
            }
            
            if let Some(current_path) = &app.current_path {
                if let Some(parent) = current_path.parent() {
                    if ui.button("⬆️ Parent Folder").clicked() {
                        *action = Some(Action::GoToParent(parent.to_path_buf()));
                    }
                }
            }
            
            ui.separator();
            
            ui.label("Scan:");
            if ui.selectable_label(app.scan_mode == ScanMode::Shallow, "⚡ Quick").clicked() {
                app.scan_mode = ScanMode::Shallow;
            }
            if ui.selectable_label(app.scan_mode == ScanMode::Deep, "🔍 Deep").clicked() {
                app.scan_mode = ScanMode::Deep;
            }
        }
        
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(format!(
                "Last updated: {:.0}s ago",
                app.last_update.elapsed().as_secs_f32()
            ));
        });
    });
}

fn render_scanning_view(app: &DiskMorApp, ui: &mut egui::Ui, _ctx: &egui::Context, action: &mut Option<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space(50.0);
        ui.heading(&app.scan_progress);
        ui.add_space(20.0);
        ui.spinner();
        ui.add_space(10.0);
        
        if let Some(stats) = &app.scan_stats {
            let files = stats.files_scanned.load(Ordering::Relaxed);
            let folders = stats.folders_scanned.load(Ordering::Relaxed);
            ui.label(format!("Scanned: {} files, {} folders", 
                files.separate_with_commas(),
                folders.separate_with_commas()
            ));
            ui.add_space(10.0);
        }
        
        let mode_hint = match app.scan_mode {
            ScanMode::Shallow => "Quick scan: estimating folder sizes (very fast)",
            ScanMode::Deep => "Deep scan: calculating exact sizes (max depth: 20 levels)",
        };
        ui.label(mode_hint);
        
        ui.add_space(20.0);
        
        if ui.button("❌ Cancel Scan").clicked() {
            if let Some(stats) = &app.scan_stats {
                stats.cancel();
            }
            *action = Some(Action::CancelScan);
        }
    });
}

fn render_folder_view(app: &mut DiskMorApp, ui: &mut egui::Ui, ctx: &egui::Context, action: &mut Option<Action>) {
    if let Some(current_path) = &app.current_path {
        ui.horizontal(|ui| {
            ui.label("📂 Current Path:");
            ui.label(
                egui::RichText::new(current_path.display().to_string())
                    .color(egui::Color32::from_rgb(100, 200, 255))
            );
            
            if ui.button("📋 Copy").clicked() {
                utils::copy_path_to_clipboard(&current_path, ctx);
            }
            
            if ui.button("📂 Open").clicked() {
                utils::open_in_explorer(&current_path);
            }
        });
        
        // Search and Sort controls
        ui.horizontal(|ui| {
            ui.label("🔍");
            let search_changed = ui.text_edit_singleline(&mut app.search_query).changed();
            
            ui.separator();
            ui.label("Sort:");
            
            if ui.selectable_label(app.sort_by == SortBy::Size, "Size").clicked() {
                app.sort_by = SortBy::Size;
                app.filter_and_sort_contents();
            }
            if ui.selectable_label(app.sort_by == SortBy::Name, "Name").clicked() {
                app.sort_by = SortBy::Name;
                app.filter_and_sort_contents();
            }
            if ui.selectable_label(app.sort_by == SortBy::Type, "Type").clicked() {
                app.sort_by = SortBy::Type;
                app.filter_and_sort_contents();
            }
            
            if search_changed {
                app.filter_and_sort_contents();
            }
        });
        
        ui.add_space(10.0);
        
        // Show folder contents
        egui::ScrollArea::vertical().show(ui, |ui| {
            let folder_contents = app.folder_contents.clone();
            
            if folder_contents.is_empty() {
                if app.search_query.is_empty() {
                    ui.label("No items in this folder");
                } else {
                    ui.label(format!("No results found for '{}'", app.search_query));
                }
            } else {
                ui.label(format!("Showing {} items", folder_contents.len()));
                ui.add_space(5.0);
                
                for folder in &folder_contents {
                    render_folder_item(folder, app.scan_mode, ui, ctx, action);
                }
            }
        });
    }
}

fn render_folder_item(
    folder: &FolderInfo, 
    scan_mode: ScanMode,
    ui: &mut egui::Ui, 
    ctx: &egui::Context, 
    action: &mut Option<Action>
) {
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        
        ui.horizontal(|ui| {
            let icon = if folder.is_dir { "📁" } else { "📄" };
            
            if folder.is_dir {
                if ui.button(format!("{} {}", icon, folder.name)).clicked() {
                    *action = Some(Action::OpenFolder(folder.path.clone()));
                }
            } else {
                ui.label(format!("{} {}", icon, folder.name));
            }
            
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("⋮", |ui| {
                    if ui.button("📋 Copy Path").clicked() {
                        utils::copy_path_to_clipboard(&folder.path, ctx);
                        ui.close_menu();
                    }
                    if ui.button("📂 Open Location").clicked() {
                        if let Some(parent) = folder.path.parent() {
                            utils::open_in_explorer(parent);
                        }
                        ui.close_menu();
                    }
                });
                
                let size_text = utils::format_bytes(folder.size);
                let size_label = if folder.is_dir && scan_mode == ScanMode::Shallow {
                    format!("~{}", size_text)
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

fn render_disk_list(app: &DiskMorApp, ui: &mut egui::Ui, action: &mut Option<Action>) {
    if app.disks.is_empty() {
        ui.label("No disks found or loading...");
    } else {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let disks = app.disks.clone();
            for disk in &disks {
                render_disk_item(disk, ui, action);
            }
        });
    }
}

fn render_disk_item(disk: &DiskInfo, ui: &mut egui::Ui, action: &mut Option<Action>) {
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        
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
        
        ui.painter().rect_filled(rect, 2.0, egui::Color32::from_gray(50));
        
        let usage_width = rect.width() * (disk.usage_percentage / 100.0);
        let usage_rect = egui::Rect::from_min_size(
            rect.min,
            egui::vec2(usage_width, rect.height()),
        );
        
        let color = if disk.usage_percentage >= 90.0 {
            egui::Color32::from_rgb(220, 50, 50)
        } else if disk.usage_percentage >= 75.0 {
            egui::Color32::from_rgb(230, 150, 50)
        } else {
            egui::Color32::from_rgb(50, 150, 220)
        };
        
        ui.painter().rect_filled(usage_rect, 2.0, color);
        
        let text = format!("{:.1}% used", disk.usage_percentage);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            &text,
            egui::FontId::proportional(16.0),
            egui::Color32::WHITE,
        );
        
        ui.add_space(5.0);
        
        ui.horizontal(|ui| {
            ui.label("Used:");
            ui.label(
                egui::RichText::new(utils::format_bytes(disk.used_space))
                    .color(egui::Color32::from_rgb(255, 200, 100)),
            );
            ui.label(" | ");
            ui.label("Available:");
            ui.label(
                egui::RichText::new(utils::format_bytes(disk.available_space))
                    .color(egui::Color32::from_rgb(100, 255, 150)),
            );
            ui.label(" | ");
            ui.label("Total:");
            ui.label(
                egui::RichText::new(utils::format_bytes(disk.total_space))
                    .color(egui::Color32::from_rgb(150, 180, 255)),
            );
        });
        
        ui.add_space(5.0);
        
        if ui.button("📂 Browse Folders").clicked() {
            *action = Some(Action::BrowseDisk(disk.mount_point.clone()));
        }
    });
    
    ui.add_space(10.0);
}
