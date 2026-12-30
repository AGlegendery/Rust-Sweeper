use crate::cleaner::{CleanEvent, CleanJob, open_in_file_manager, spawn_clean};
use crate::model::{
    ArtifactKind, FoundItem, ItemStatus, SortBy, format_age, format_bytes, format_count,
    shorten_path, system_root_label, system_root_path, truncate_left, truncate_middle,
};
use crate::scanner::{ScanEvent, spawn_scan};
use crate::theme::{Palette, ThemeKind, apply_theme};
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

#[derive(Debug, Clone)]
enum ConfirmTarget {
    Selected,
    Single(usize),
}

/// Shared column X-ranges so header labels and row cells align to the exact pixel.
#[derive(Debug, Clone, Copy)]
struct TableCols {
    checkbox: (f32, f32),
    badge: (f32, f32),
    project: (f32, f32),
    files_age: (f32, f32),
    size_bar: (f32, f32),
    size_text: (f32, f32),
    actions: (f32, f32),
}

impl TableCols {
    fn compute(row_rect: Rect) -> Self {
        let left = row_rect.left() + 14.0;
        let right = row_rect.right() - 22.0; // leave room for scrollbar

        let cb_l = left;
        let cb_r = cb_l + 24.0;

        let badge_l = cb_r + 8.0;
        let badge_r = badge_l + 66.0;

        let actions_r = right;
        let actions_l = actions_r - 114.0;

        let size_text_r = actions_l - 14.0;
        let size_text_l = size_text_r - 78.0;

        let size_bar_r = size_text_l - 10.0;
        let size_bar_l = size_bar_r - 68.0;

        let files_r = size_bar_l - 16.0;
        let files_l = files_r - 108.0;

        let proj_l = badge_r + 12.0;
        let proj_r = (files_l - 14.0).max(proj_l + 140.0);

        Self {
            checkbox: (cb_l, cb_r),
            badge: (badge_l, badge_r),
            project: (proj_l, proj_r),
            files_age: (files_l, files_r),
            size_bar: (size_bar_l, size_bar_r),
            size_text: (size_text_l, size_text_r),
            actions: (actions_l, actions_r),
        }
    }

    fn rect(&self, (x0, x1): (f32, f32), top: f32, bottom: f32) -> Rect {
        Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x1, bottom))
    }
}

pub struct RustSweeperApp {
    theme: ThemeKind,
    home_dir: Option<PathBuf>,
    scan_path_input: String,
    items: Vec<FoundItem>,
    filter_kind: Option<ArtifactKind>,
    search_query: String,
    sort_by: SortBy,

    // Scan state
    is_scanning: bool,
    scan_rx: Option<Receiver<ScanEvent>>,
    scan_cancel: Option<Arc<AtomicBool>>,
    scan_current_dir: String,
    scan_dirs_count: usize,
    last_scan_elapsed: Option<Duration>,

    // Clean state
    is_cleaning: bool,
    clean_rx: Option<Receiver<CleanEvent>>,
    clean_total_jobs: usize,
    clean_done_jobs: usize,
    freed_this_session: u64,
    status_banner: Option<(String, bool)>,

    // Confirmation modal
    confirm_modal: Option<ConfirmTarget>,
    auto_started: bool,
}

impl RustSweeperApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let theme = ThemeKind::Obsidian;
        apply_theme(&cc.egui_ctx, theme);
        let home_dir = dirs::home_dir();
        let default_path = initial_path
            .or_else(|| home_dir.clone())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| system_root_path().display().to_string());

        Self {
            theme,
            home_dir,
            scan_path_input: default_path,
            items: Vec::new(),
            filter_kind: None,
            search_query: String::new(),
            sort_by: SortBy::SizeDesc,
            is_scanning: false,
            scan_rx: None,
            scan_cancel: None,
            scan_current_dir: String::new(),
            scan_dirs_count: 0,
            last_scan_elapsed: None,
            is_cleaning: false,
            clean_rx: None,
            clean_total_jobs: 0,
            clean_done_jobs: 0,
            freed_this_session: 0,
            status_banner: None,
            confirm_modal: None,
            auto_started: false,
        }
    }

    fn palette(&self) -> Palette {
        Palette::from_theme(self.theme)
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.is_scanning || self.is_cleaning {
            return;
        }
        let raw = self.scan_path_input.trim();
        let root = if raw == "~" || raw.starts_with("~/") || raw.starts_with("~\\") {
            if let Some(home) = &self.home_dir {
                if raw == "~" {
                    home.clone()
                } else {
                    home.join(raw.trim_start_matches("~/").trim_start_matches("~\\"))
                }
            } else {
                PathBuf::from(raw)
            }
        } else if raw.is_empty() {
            system_root_path()
        } else {
            PathBuf::from(raw)
        };

        if !root.exists() {
            self.status_banner = Some((format!("Path not found: {}", root.display()), true));
            return;
        }

        self.items.clear();
        self.is_scanning = true;
        self.scan_dirs_count = 0;
        self.scan_current_dir = root.display().to_string();
        self.last_scan_elapsed = None;
        self.status_banner = None;

        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let repaint_ctx = ctx.clone();

        spawn_scan(root, tx, Arc::clone(&cancel), move || {
            repaint_ctx.request_repaint();
        });

        self.scan_rx = Some(rx);
        self.scan_cancel = Some(cancel);
    }

    fn stop_scan(&mut self) {
        if let Some(cancel) = &self.scan_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn start_clean(&mut self, ctx: &egui::Context, jobs: Vec<CleanJob>) {
        if jobs.is_empty() || self.is_cleaning || self.is_scanning {
            return;
        }
        self.is_cleaning = true;
        self.clean_total_jobs = jobs.len();
        self.clean_done_jobs = 0;
        self.status_banner = None;

        let (tx, rx) = mpsc::channel();
        let repaint_ctx = ctx.clone();
        spawn_clean(jobs, tx, move || {
            repaint_ctx.request_repaint();
        });
        self.clean_rx = Some(rx);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.confirm_modal = None;
            }
            return;
        }

        let mut trigger_scan = false;
        let mut select_all = false;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                self.confirm_modal = None;
                self.search_query.clear();
            }
            if i.key_pressed(egui::Key::F5) || (i.modifiers.command && i.key_pressed(egui::Key::R))
            {
                trigger_scan = true;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::A) && !self.is_cleaning {
                select_all = true;
            }
        });

        if trigger_scan && !self.is_scanning && !self.is_cleaning {
            self.start_scan(ctx);
        }
        if select_all {
            let visible = self.visible_indices();
            for idx in visible {
                self.items[idx].selected = true;
            }
        }
    }

    fn poll_events(&mut self) {
        if let Some(rx) = &self.scan_rx {
            let mut finished = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    ScanEvent::Progress {
                        current_dir,
                        dirs_scanned,
                    } => {
                        self.scan_current_dir = current_dir;
                        self.scan_dirs_count = dirs_scanned;
                    }
                    ScanEvent::ItemFound(item) => {
                        self.items.push(item);
                    }
                    ScanEvent::Finished {
                        dirs_scanned,
                        elapsed,
                        cancelled,
                    } => {
                        self.scan_dirs_count = dirs_scanned;
                        self.last_scan_elapsed = Some(elapsed);
                        self.is_scanning = false;
                        finished = true;
                        let active_count = self.items.iter().filter(|i| i.is_active()).count();
                        let msg = if cancelled {
                            format!(
                                "Scan stopped after {:.1}s ({} dirs, {active_count} items)",
                                elapsed.as_secs_f32(),
                                format_count(dirs_scanned as u64)
                            )
                        } else {
                            format!(
                                "Scanned {} directories in {:.1}s",
                                format_count(dirs_scanned as u64),
                                elapsed.as_secs_f32()
                            )
                        };
                        self.status_banner = Some((msg, false));
                    }
                }
            }
            if finished {
                self.scan_rx = None;
                self.scan_cancel = None;
            }
        }

        if let Some(rx) = &self.clean_rx {
            let mut finished = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    CleanEvent::ItemStarted(id) => {
                        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                            item.status = ItemStatus::Deleting;
                        }
                    }
                    CleanEvent::ItemFinished {
                        id,
                        freed_bytes,
                        result,
                    } => {
                        self.clean_done_jobs += 1;
                        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                            match result {
                                Ok(()) => {
                                    item.status = ItemStatus::Deleted;
                                    item.selected = false;
                                    self.freed_this_session =
                                        self.freed_this_session.saturating_add(freed_bytes);
                                }
                                Err(err) => {
                                    item.status = ItemStatus::Error(err);
                                }
                            }
                        }
                    }
                    CleanEvent::Finished {
                        total_freed,
                        deleted_count,
                        error_count,
                    } => {
                        self.is_cleaning = false;
                        finished = true;
                        if error_count == 0 {
                            self.status_banner = Some((
                                format!(
                                    "Cleaned {deleted_count} item(s) - freed {}",
                                    format_bytes(total_freed)
                                ),
                                false,
                            ));
                        } else {
                            self.status_banner = Some((
                                format!(
                                    "Cleaned {deleted_count} item(s) ({}), {error_count} failed",
                                    format_bytes(total_freed)
                                ),
                                true,
                            ));
                        }
                    }
                }
            }
            if finished {
                self.clean_rx = None;
            }
        }
    }

    fn visible_indices(&self) -> Vec<usize> {
        let query = self.search_query.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.is_active())
            .filter(|(_, item)| self.filter_kind.is_none_or(|k| item.kind == k))
            .filter(|(_, item)| {
                if query.is_empty() {
                    true
                } else {
                    item.project_name.to_lowercase().contains(&query)
                        || item.path.to_string_lossy().to_lowercase().contains(&query)
                        || item.kind.display_name().to_lowercase().contains(&query)
                }
            })
            .map(|(idx, _)| idx)
            .collect();

        match self.sort_by {
            SortBy::SizeDesc => {
                indices.sort_by(|&a, &b| {
                    self.items[b]
                        .size_bytes
                        .cmp(&self.items[a].size_bytes)
                        .then_with(|| self.items[a].path.cmp(&self.items[b].path))
                });
            }
            SortBy::SizeAsc => {
                indices.sort_by(|&a, &b| {
                    self.items[a]
                        .size_bytes
                        .cmp(&self.items[b].size_bytes)
                        .then_with(|| self.items[a].path.cmp(&self.items[b].path))
                });
            }
            SortBy::OldestFirst => {
                indices.sort_by(|&a, &b| {
                    self.items[a]
                        .modified
                        .cmp(&self.items[b].modified)
                        .then_with(|| self.items[a].path.cmp(&self.items[b].path))
                });
            }
            SortBy::NewestFirst => {
                indices.sort_by(|&a, &b| {
                    self.items[b]
                        .modified
                        .cmp(&self.items[a].modified)
                        .then_with(|| self.items[a].path.cmp(&self.items[b].path))
                });
            }
            SortBy::NameAsc => {
                indices.sort_by(|&a, &b| {
                    self.items[a]
                        .project_name
                        .to_lowercase()
                        .cmp(&self.items[b].project_name.to_lowercase())
                        .then_with(|| self.items[a].path.cmp(&self.items[b].path))
                });
            }
        }

        indices
    }

    fn render_header(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let p = self.palette();
        Frame::new()
            .fill(p.bg_surface)
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(32.0);

                    // Vector geometric brand mark
                    let (mark_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    paint_brand_mark(ui.painter(), mark_rect, &p);

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Rust Sweeper")
                            .size(16.0)
                            .strong()
                            .color(p.text_primary),
                    );
                    Frame::new()
                        .fill(p.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, p.border_hairline))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("v0.1")
                                    .size(10.5)
                                    .monospace()
                                    .color(p.text_muted),
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Theme switcher
                        let theme_btn = egui::Button::new(
                            RichText::new(format!("Theme: {}", self.theme.label()))
                                .size(12.0)
                                .color(p.text_secondary),
                        )
                        .fill(p.bg_elevated)
                        .stroke(Stroke::new(1.0_f32, p.border_hairline))
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(112.0, 30.0));
                        if ui
                            .add(theme_btn)
                            .on_hover_text("Switch theme (Obsidian / Mocha / Paper)")
                            .clicked()
                        {
                            self.theme = self.theme.next();
                            apply_theme(ctx, self.theme);
                        }

                        // Primary Scan / Stop button
                        let scan_btn = if self.is_scanning {
                            egui::Button::new(
                                RichText::new("Stop")
                                    .size(12.5)
                                    .strong()
                                    .color(p.on_danger()),
                            )
                            .fill(p.danger)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(82.0, 30.0))
                        } else {
                            egui::Button::new(
                                RichText::new("Scan")
                                    .size(12.5)
                                    .strong()
                                    .color(p.on_accent()),
                            )
                            .fill(p.accent)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(82.0, 30.0))
                        };

                        if ui.add_enabled(!self.is_cleaning, scan_btn).clicked() {
                            if self.is_scanning {
                                self.stop_scan();
                            } else {
                                self.start_scan(ctx);
                            }
                        }

                        // Centered framed path input (exact 30px height)
                        let mut trigger_scan = false;
                        centered_text_input(
                            ui,
                            &p,
                            &mut self.scan_path_input,
                            236.0,
                            30.0,
                            "Scan root path...",
                            true,
                            !self.is_scanning && !self.is_cleaning,
                            &mut trigger_scan,
                        );
                        if trigger_scan {
                            self.start_scan(ctx);
                        }

                        // Segmented scope selector: Home (~) | Entire PC (/)
                        let sys_root_str = system_root_path().display().to_string();
                        let home_str = self
                            .home_dir
                            .as_ref()
                            .map(|h| h.display().to_string())
                            .unwrap_or_else(|| "~".to_string());
                        let is_root = self.scan_path_input.trim() == sys_root_str;
                        let is_home = self.scan_path_input.trim() == "~"
                            || self.scan_path_input.trim() == home_str;

                        Frame::new()
                            .fill(p.bg_input)
                            .stroke(Stroke::new(1.0_f32, p.border_hairline))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::same(2))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                ui.horizontal(|ui| {
                                    let root_btn = segmented_btn(system_root_label(), is_root, &p);
                                    if ui
                                        .add_enabled(
                                            !self.is_scanning && !self.is_cleaning,
                                            root_btn,
                                        )
                                        .clicked()
                                    {
                                        self.scan_path_input = sys_root_str;
                                        self.start_scan(ctx);
                                    }

                                    let home_btn = segmented_btn("Home (~)", is_home, &p);
                                    if ui
                                        .add_enabled(
                                            !self.is_scanning && !self.is_cleaning,
                                            home_btn,
                                        )
                                        .clicked()
                                    {
                                        self.scan_path_input = home_str;
                                        self.start_scan(ctx);
                                    }
                                });
                            });
                    });
                });
            });

        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0_f32, p.border_hairline),
        );
    }

    fn render_summary_strip(&self, ui: &mut Ui) {
        let p = self.palette();
        let active_items: Vec<&FoundItem> = self.items.iter().filter(|i| i.is_active()).collect();
        let total_bytes: u64 = active_items.iter().map(|i| i.size_bytes).sum();
        let selected_count = active_items.iter().filter(|i| i.selected).count();
        let selected_bytes: u64 = active_items
            .iter()
            .filter(|i| i.selected)
            .map(|i| i.size_bytes)
            .sum();
        let total_files: u64 = active_items.iter().map(|i| i.file_count).sum();

        let mut breakdown: Vec<(ArtifactKind, u64)> = ArtifactKind::all()
            .iter()
            .filter_map(|&k| {
                let sum: u64 = active_items
                    .iter()
                    .filter(|i| i.kind == k)
                    .map(|i| i.size_bytes)
                    .sum();
                (sum > 0).then_some((k, sum))
            })
            .collect();
        breakdown.sort_by_key(|a| std::cmp::Reverse(a.1));

        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_hairline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.columns(4, |cols| {
                    summary_stat(
                        &mut cols[0],
                        &p,
                        "Reclaimable",
                        &format_bytes(total_bytes),
                        &format!(
                            "{} files across {} items",
                            format_count(total_files),
                            active_items.len()
                        ),
                        p.text_primary,
                        false,
                    );
                    summary_stat(
                        &mut cols[1],
                        &p,
                        "Selected to Clean",
                        &format_bytes(selected_bytes),
                        &format!("{selected_count} of {} selected", active_items.len()),
                        if selected_bytes > 0 {
                            p.accent
                        } else {
                            p.text_muted
                        },
                        true,
                    );
                    let scan_sub = if self.is_scanning {
                        "Scanning in parallel...".to_string()
                    } else if let Some(d) = self.last_scan_elapsed {
                        format!("Completed in {:.1}s", d.as_secs_f32())
                    } else {
                        "Ready".to_string()
                    };
                    summary_stat(
                        &mut cols[2],
                        &p,
                        "Directories Scanned",
                        &format_count(self.scan_dirs_count as u64),
                        &scan_sub,
                        p.text_primary,
                        true,
                    );
                    summary_stat(
                        &mut cols[3],
                        &p,
                        "Freed This Session",
                        &format_bytes(self.freed_this_session),
                        if self.freed_this_session > 0 {
                            "Reclaimed back to disk"
                        } else {
                            "No items deleted yet"
                        },
                        if self.freed_this_session > 0 {
                            p.success
                        } else {
                            p.text_muted
                        },
                        true,
                    );
                });

                if total_bytes > 0 && !breakdown.is_empty() {
                    ui.add_space(10.0);
                    let bar_w = ui.available_width();
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(bar_w, 7.0), Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(bar_rect, CornerRadius::same(4), p.bg_input);

                    let mut cursor_x = bar_rect.left();
                    for (idx, (kind, bytes)) in breakdown.iter().enumerate() {
                        let frac = *bytes as f32 / total_bytes as f32;
                        let seg_w = if idx + 1 == breakdown.len() {
                            (bar_rect.right() - cursor_x).max(0.0)
                        } else {
                            (bar_w * frac).max(3.0)
                        };
                        let seg_rect = Rect::from_min_size(
                            Pos2::new(cursor_x, bar_rect.top()),
                            Vec2::new((seg_w - 1.5).max(2.0), bar_rect.height()),
                        );
                        painter.rect_filled(seg_rect, CornerRadius::same(3), p.kind_color(*kind));
                        cursor_x += seg_w;
                    }

                    ui.add_space(7.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for (kind, bytes) in &breakdown {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let (dot_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                                ui.painter().circle_filled(
                                    dot_rect.center(),
                                    3.5,
                                    p.kind_color(*kind),
                                );
                                ui.label(
                                    RichText::new(kind.display_name())
                                        .size(11.5)
                                        .color(p.text_secondary),
                                );
                                ui.label(
                                    RichText::new(format_bytes(*bytes))
                                        .size(11.5)
                                        .monospace()
                                        .color(p.text_primary),
                                );
                            });
                        }
                    });
                }
            });
    }

    fn render_toolbar(&mut self, ui: &mut Ui) {
        let p = self.palette();
        ui.horizontal(|ui| {
            ui.set_height(30.0);

            let total_active = self.items.iter().filter(|i| i.is_active()).count();
            filter_pill(
                ui,
                &p,
                &format!("All ({total_active})"),
                self.filter_kind.is_none(),
                p.accent,
                || self.filter_kind = None,
            );

            for &kind in ArtifactKind::all() {
                let count = self
                    .items
                    .iter()
                    .filter(|i| i.is_active() && i.kind == kind)
                    .count();
                if count == 0 && self.filter_kind != Some(kind) {
                    continue;
                }
                let active = self.filter_kind == Some(kind);
                filter_pill(
                    ui,
                    &p,
                    &format!("{} ({count})", kind.display_name()),
                    active,
                    p.kind_color(kind),
                    || {
                        self.filter_kind = if active { None } else { Some(kind) };
                    },
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::ComboBox::from_id_salt("sort_by_combo")
                    .selected_text(self.sort_by.label())
                    .width(124.0)
                    .height(220.0)
                    .show_ui(ui, |ui| {
                        for opt in [
                            SortBy::SizeDesc,
                            SortBy::SizeAsc,
                            SortBy::OldestFirst,
                            SortBy::NewestFirst,
                            SortBy::NameAsc,
                        ] {
                            ui.selectable_value(&mut self.sort_by, opt, opt.label());
                        }
                    });

                let mut _unused = false;
                centered_text_input(
                    ui,
                    &p,
                    &mut self.search_query,
                    210.0,
                    28.0,
                    "Search project or path...",
                    false,
                    true,
                    &mut _unused,
                );
            });
        });
    }

    fn render_table(&mut self, ui: &mut Ui) {
        let p = self.palette();
        let visible = self.visible_indices();
        let max_size = visible
            .iter()
            .map(|&idx| self.items[idx].size_bytes)
            .max()
            .unwrap_or(1)
            .max(1);

        let home_ref = self.home_dir.clone();
        let mut single_delete_id: Option<usize> = None;

        Frame::new()
            .fill(p.bg_surface)
            .stroke(Stroke::new(1.0_f32, p.border_hairline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::ZERO)
            .show(ui, |ui| {
                // Pixel-aligned table header painted directly using TableCols
                let header_h = 32.0;
                let (hdr_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), header_h),
                    Sense::hover(),
                );
                let cols = TableCols::compute(hdr_rect);
                ui.painter().rect_filled(
                    hdr_rect,
                    CornerRadius {
                        nw: 10,
                        ne: 10,
                        sw: 0,
                        se: 0,
                    },
                    p.bg_elevated,
                );
                ui.painter().hline(
                    hdr_rect.x_range(),
                    hdr_rect.bottom(),
                    Stroke::new(1.0_f32, p.border_hairline),
                );

                let hdr_font = FontId::new(10.5, FontFamily::Proportional);
                let cy = hdr_rect.center().y;

                // Master select-all checkbox in table header
                let all_visible_selected = !visible.is_empty()
                    && visible.iter().all(|&idx| self.items[idx].selected);
                let hdr_cb_rect = cols.rect(cols.checkbox, hdr_rect.top(), hdr_rect.bottom());
                if paint_custom_checkbox(
                    ui,
                    hdr_cb_rect,
                    &p,
                    all_visible_selected,
                    !self.is_cleaning && !visible.is_empty(),
                    0,
                ) {
                    let target_state = !all_visible_selected;
                    for &idx in &visible {
                        self.items[idx].selected = target_state;
                    }
                }

                let painter = ui.painter();
                painter.text(
                    Pos2::new(cols.badge.0, cy),
                    Align2::LEFT_CENTER,
                    "TYPE",
                    hdr_font.clone(),
                    p.text_muted,
                );
                painter.text(
                    Pos2::new(cols.project.0, cy),
                    Align2::LEFT_CENTER,
                    "PROJECT & PATH",
                    hdr_font.clone(),
                    p.text_muted,
                );
                painter.text(
                    Pos2::new(cols.files_age.1, cy),
                    Align2::RIGHT_CENTER,
                    "FILES / AGE",
                    hdr_font.clone(),
                    p.text_muted,
                );
                painter.text(
                    Pos2::new(cols.size_text.1, cy),
                    Align2::RIGHT_CENTER,
                    "SIZE",
                    hdr_font.clone(),
                    p.text_muted,
                );
                painter.text(
                    Pos2::new(cols.actions.1, cy),
                    Align2::RIGHT_CENTER,
                    "ACTIONS",
                    hdr_font,
                    p.text_muted,
                );

                if visible.is_empty() {
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), ui.available_height().max(240.0)),
                        Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            if self.is_scanning {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(70.0);
                                    ui.spinner();
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Scanning for Rust build artifacts...")
                                            .size(14.5)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(truncate_left(&self.scan_current_dir, 64))
                                            .size(11.5)
                                            .monospace()
                                            .color(p.text_muted),
                                    );
                                });
                            } else {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(80.0);
                                    ui.label(
                                        RichText::new("No Rust artifacts found")
                                            .size(15.5)
                                            .strong()
                                            .color(p.text_primary),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(
                                            "Everything in this scope is clean. Try scanning another directory or switching filters.",
                                        )
                                        .size(12.5)
                                        .color(p.text_secondary),
                                    );
                                });
                            }
                        },
                    );
                    return;
                }

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let total_rows = visible.len();

                        for (row_pos, idx) in visible.into_iter().enumerate() {
                            let item = &mut self.items[idx];
                            let is_deleting = matches!(item.status, ItemStatus::Deleting);
                            let err_msg = match &item.status {
                                ItemStatus::Error(e) => Some(e.clone()),
                                _ => None,
                            };

                            let row_height = if err_msg.is_some() { 64.0 } else { 52.0 };
                            let avail_w = ui.available_width();
                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                Vec2::new(avail_w, row_height),
                                Sense::hover(),
                            );
                            let cols = TableCols::compute(row_rect);
                            let cy = row_rect.center().y;

                            // Row background
                            let bg = if item.selected {
                                p.bg_selected
                            } else if row_resp.hovered() {
                                p.bg_hover
                            } else {
                                p.bg_surface
                            };
                            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg);

                            // Crisp 2.5px left selection bar
                            if item.selected {
                                let bar_rect = Rect::from_min_size(
                                    row_rect.min,
                                    Vec2::new(2.5, row_rect.height()),
                                );
                                ui.painter()
                                    .rect_filled(bar_rect, CornerRadius::ZERO, p.accent);
                            }

                            // Hairline row divider
                            if row_pos + 1 < total_rows {
                                ui.painter().hline(
                                    row_rect.x_range(),
                                    row_rect.bottom(),
                                    Stroke::new(1.0_f32, p.border_hairline),
                                );
                            }

                            // 1. Checkbox (vertically centered in checkbox column)
                            let cb_rect = cols.rect(cols.checkbox, row_rect.top(), row_rect.bottom());
                            let cb_clicked = paint_custom_checkbox(
                                ui,
                                cb_rect,
                                &p,
                                item.selected,
                                !self.is_cleaning && !is_deleting,
                                item.id,
                            );
                            if cb_clicked {
                                item.selected = !item.selected;
                            }

                            // 2. Category badge (vertically centered in badge column)
                            let badge_rect = Rect::from_center_size(
                                Pos2::new((cols.badge.0 + cols.badge.1) * 0.5, cy),
                                Vec2::new(62.0, 20.0),
                            );
                            paint_category_badge(ui.painter(), badge_rect, &p, item.kind);

                            // 3. Project name + path (strictly vertically centered!)
                            let proj_w = (cols.project.1 - cols.project.0).max(120.0);
                            let short = shorten_path(&item.path, home_ref.as_deref());
                            let max_chars = ((proj_w / 7.2) as usize).max(24);
                            let display_path = truncate_middle(&short, max_chars);

                            let name_y = if err_msg.is_some() { cy - 15.0 } else { cy - 8.5 };
                            let path_y = if err_msg.is_some() { cy + 1.0 } else { cy + 8.5 };

                            ui.painter().text(
                                Pos2::new(cols.project.0, name_y),
                                Align2::LEFT_CENTER,
                                &item.project_name,
                                FontId::new(13.5, FontFamily::Proportional),
                                p.text_primary,
                            );
                            ui.painter().text(
                                Pos2::new(cols.project.0, path_y),
                                Align2::LEFT_CENTER,
                                &display_path,
                                FontId::new(11.5, FontFamily::Monospace),
                                p.text_muted,
                            );
                            if let Some(err) = &err_msg {
                                ui.painter().text(
                                    Pos2::new(cols.project.0, cy + 17.0),
                                    Align2::LEFT_CENTER,
                                    format!("Error: {err}"),
                                    FontId::new(11.0, FontFamily::Proportional),
                                    p.danger,
                                );
                            }

                            // Clickable project/path column toggles selection + shows full path tooltip
                            let proj_rect =
                                cols.rect(cols.project, row_rect.top(), row_rect.bottom());
                            let proj_resp = ui.interact(
                                proj_rect,
                                egui::Id::new(("proj_tip", item.id)),
                                if !self.is_cleaning && !is_deleting {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                },
                            );
                            if proj_resp.clicked() && !self.is_cleaning && !is_deleting {
                                item.selected = !item.selected;
                            }
                            if display_path != short {
                                proj_resp.on_hover_text(&short);
                            }

                            // 4. Files & Age (strictly vertically centered, right-aligned!)
                            ui.painter().text(
                                Pos2::new(cols.files_age.1, cy - 8.0),
                                Align2::RIGHT_CENTER,
                                format!("{} files", format_count(item.file_count)),
                                FontId::new(12.0, FontFamily::Proportional),
                                p.text_secondary,
                            );
                            ui.painter().text(
                                Pos2::new(cols.files_age.1, cy + 8.0),
                                Align2::RIGHT_CENTER,
                                format_age(item.modified),
                                FontId::new(11.0, FontFamily::Proportional),
                                p.text_muted,
                            );

                            // 5. Usage proportion bar (strictly vertically centered)
                            let bar_rect = Rect::from_min_max(
                                Pos2::new(cols.size_bar.0, cy - 3.0),
                                Pos2::new(cols.size_bar.1, cy + 3.0),
                            );
                            ui.painter()
                                .rect_filled(bar_rect, CornerRadius::same(3), p.bg_input);
                            let frac = (item.size_bytes as f32 / max_size as f32).clamp(0.05, 1.0);
                            let fill_rect = Rect::from_min_size(
                                bar_rect.min,
                                Vec2::new(bar_rect.width() * frac, bar_rect.height()),
                            );
                            ui.painter().rect_filled(
                                fill_rect,
                                CornerRadius::same(3),
                                p.kind_color(item.kind),
                            );

                            // 6. Size text (strictly vertically centered, right-aligned)
                            let size_color = if item.size_bytes >= 1024 * 1024 * 1024 {
                                p.accent
                            } else {
                                p.text_primary
                            };
                            ui.painter().text(
                                Pos2::new(cols.size_text.1, cy),
                                Align2::RIGHT_CENTER,
                                format_bytes(item.size_bytes),
                                FontId::new(13.0, FontFamily::Monospace),
                                size_color,
                            );

                            // 7. Action buttons (strictly vertically centered in actions column)
                            let actions_rect =
                                cols.rect(cols.actions, row_rect.top(), row_rect.bottom());
                            let mut act_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(actions_rect)
                                    .layout(Layout::right_to_left(Align::Center)),
                            );
                            act_ui.spacing_mut().item_spacing.x = 6.0;

                            if is_deleting {
                                act_ui.spinner();
                            } else {
                                let del_btn = egui::Button::new(
                                    RichText::new("Delete").size(11.5).color(p.danger),
                                )
                                .fill(p.danger_soft)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(
                                        p.danger.r(),
                                        p.danger.g(),
                                        p.danger.b(),
                                        95,
                                    ),
                                ))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(54.0, 26.0));
                                if act_ui.add_enabled(!self.is_cleaning, del_btn).clicked() {
                                    single_delete_id = Some(item.id);
                                }

                                let open_btn = egui::Button::new(
                                    RichText::new("Open").size(11.5).color(p.text_secondary),
                                )
                                .fill(p.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, p.border_hairline))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(48.0, 26.0));
                                if act_ui
                                    .add(open_btn)
                                    .on_hover_text("Open folder in file manager")
                                    .clicked()
                                {
                                    open_in_file_manager(&item.path);
                                }
                            }
                        }
                    });
            });

        if let Some(id) = single_delete_id {
            self.confirm_modal = Some(ConfirmTarget::Single(id));
        }
    }

    fn render_footer(&mut self, ui: &mut Ui) {
        let p = self.palette();
        let selected_count = self
            .items
            .iter()
            .filter(|i| i.is_active() && i.selected)
            .count();
        let selected_bytes: u64 = self
            .items
            .iter()
            .filter(|i| i.is_active() && i.selected)
            .map(|i| i.size_bytes)
            .sum();

        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(1.0_f32, p.border_hairline),
        );

        Frame::new()
            .fill(p.bg_surface)
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    let can_select = !self.is_cleaning && !self.items.is_empty();

                    if ui
                        .add_enabled(
                            can_select,
                            egui::Button::new(
                                RichText::new("Select All").size(12.0).color(p.text_primary),
                            )
                            .min_size(Vec2::new(0.0, 28.0)),
                        )
                        .clicked()
                    {
                        let visible = self.visible_indices();
                        for idx in visible {
                            self.items[idx].selected = true;
                        }
                    }

                    if ui
                        .add_enabled(
                            can_select,
                            egui::Button::new(
                                RichText::new("Debug & Temp")
                                    .size(12.0)
                                    .color(p.text_primary),
                            )
                            .min_size(Vec2::new(0.0, 28.0)),
                        )
                        .clicked()
                    {
                        for item in &mut self.items {
                            if item.is_active() {
                                item.selected = item.kind.default_selected();
                            }
                        }
                    }

                    if ui
                        .add_enabled(
                            can_select,
                            egui::Button::new(
                                RichText::new("Clear Selection")
                                    .size(12.0)
                                    .color(p.text_secondary),
                            )
                            .min_size(Vec2::new(0.0, 28.0)),
                        )
                        .clicked()
                    {
                        for item in &mut self.items {
                            item.selected = false;
                        }
                    }

                    ui.add_space(12.0);

                    if self.is_scanning {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!(
                                "Scanning {}",
                                truncate_left(&self.scan_current_dir, 48)
                            ))
                            .size(12.0)
                            .monospace()
                            .color(p.text_secondary),
                        );
                    } else if self.is_cleaning {
                        ui.spinner();
                        let prog = if self.clean_total_jobs > 0 {
                            self.clean_done_jobs as f32 / self.clean_total_jobs as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(prog)
                                .desired_width(180.0)
                                .text(format!(
                                    "Cleaning {}/{}",
                                    self.clean_done_jobs, self.clean_total_jobs
                                )),
                        );
                    } else if let Some((msg, is_err)) = &self.status_banner {
                        let color = if *is_err {
                            p.danger
                        } else if msg.starts_with("Cleaned") {
                            p.success
                        } else {
                            p.text_muted
                        };
                        ui.label(RichText::new(msg).size(12.0).color(color));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_clean =
                            selected_count > 0 && !self.is_scanning && !self.is_cleaning;
                        let label = if selected_count > 0 {
                            format!(
                                "Clean Selected ({selected_count} items, {})",
                                format_bytes(selected_bytes)
                            )
                        } else {
                            "Clean Selected".to_string()
                        };

                        let btn =
                            egui::Button::new(RichText::new(label).strong().size(12.5).color(
                                if can_clean {
                                    p.on_danger()
                                } else {
                                    p.text_muted
                                },
                            ))
                            .fill(if can_clean { p.danger } else { p.bg_elevated })
                            .stroke(if can_clean {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0_f32, p.border_hairline)
                            })
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(168.0, 34.0));

                        if ui.add_enabled(can_clean, btn).clicked() {
                            self.confirm_modal = Some(ConfirmTarget::Selected);
                        }
                    });
                });
            });
    }

    fn render_confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = self.confirm_modal.clone() else {
            return;
        };
        let p = self.palette();

        let jobs: Vec<CleanJob> = match &target {
            ConfirmTarget::Selected => self
                .items
                .iter()
                .filter(|i| i.is_active() && i.selected)
                .map(|i| CleanJob {
                    id: i.id,
                    path: i.path.clone(),
                    size_bytes: i.size_bytes,
                })
                .collect(),
            ConfirmTarget::Single(id) => self
                .items
                .iter()
                .filter(|i| i.is_active() && i.id == *id)
                .map(|i| CleanJob {
                    id: i.id,
                    path: i.path.clone(),
                    size_bytes: i.size_bytes,
                })
                .collect(),
        };

        if jobs.is_empty() {
            self.confirm_modal = None;
            return;
        }

        let total_bytes: u64 = jobs.iter().map(|j| j.size_bytes).sum();

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("modal_backdrop"))
            .fixed_pos(screen.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(150),
                );
            });

        egui::Window::new("Confirm Permanent Cleanup")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(450.0, 0.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Permanently delete {} item(s) and free {}?",
                        jobs.len(),
                        format_bytes(total_bytes)
                    ))
                    .size(14.5)
                    .strong()
                    .color(p.text_primary),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Only regenerable Rust build outputs and caches will be removed. Source files are never modified.",
                    )
                    .size(12.0)
                    .color(p.text_secondary),
                );

                ui.add_space(10.0);
                Frame::new()
                    .fill(p.bg_input)
                    .stroke(Stroke::new(1.0_f32, p.border_hairline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            for job in jobs.iter().take(25) {
                                ui.horizontal(|ui| {
                                    let short = shorten_path(&job.path, self.home_dir.as_deref());
                                    ui.label(
                                        RichText::new(truncate_middle(&short, 44))
                                            .size(11.5)
                                            .monospace()
                                            .color(p.text_secondary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format_bytes(job.size_bytes))
                                                .size(11.5)
                                                .monospace()
                                                .strong()
                                                .color(p.accent),
                                        );
                                    });
                                });
                            }
                            if jobs.len() > 25 {
                                ui.label(
                                    RichText::new(format!("... and {} more", jobs.len() - 25))
                                        .size(11.5)
                                        .color(p.text_muted),
                                );
                            }
                        });
                    });

                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm_btn = egui::Button::new(
                        RichText::new("Delete Permanently")
                            .strong()
                            .color(p.on_danger()),
                    )
                    .fill(p.danger)
                    .stroke(Stroke::NONE)
                    .min_size(Vec2::new(146.0, 32.0));

                    if ui.add(confirm_btn).clicked() {
                        self.confirm_modal = None;
                        self.start_clean(ctx, jobs);
                    }

                    if ui
                        .add(egui::Button::new("Cancel").min_size(Vec2::new(84.0, 32.0)))
                        .clicked()
                    {
                        self.confirm_modal = None;
                    }
                });
            });
    }
}

impl eframe::App for RustSweeperApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.auto_started {
            self.auto_started = true;
            self.start_scan(ctx);
        }

        self.handle_shortcuts(ctx);
        self.poll_events();

        if self.is_scanning || self.is_cleaning {
            ctx.request_repaint_after(Duration::from_millis(80));
        } else {
            // Gentle keepalive tick ensures the Wayland event loop stays responsive to compositor pings
            ctx.request_repaint_after(Duration::from_millis(1000));
        }

        let p = self.palette();

        egui::TopBottomPanel::top("header_panel")
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                self.render_header(ui, ctx);
            });

        egui::TopBottomPanel::bottom("footer_panel")
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                self.render_footer(ui);
            });

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.bg_canvas)
                    .inner_margin(Margin::symmetric(16, 14)),
            )
            .show(ctx, |ui| {
                self.render_summary_strip(ui);
                ui.add_space(12.0);
                self.render_toolbar(ui);
                ui.add_space(10.0);
                self.render_table(ui);
            });

        self.render_confirm_modal(ctx);
    }
}

fn paint_brand_mark(painter: &egui::Painter, rect: Rect, p: &Palette) {
    painter.rect_filled(rect, CornerRadius::same(8), p.accent_soft);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, p.accent),
        StrokeKind::Inside,
    );

    let c = rect.center();
    let r = rect.width() * 0.28;
    let pts: Vec<Pos2> = (0..6)
        .map(|i| {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_6;
            Pos2::new(c.x + r * angle.cos(), c.y + r * angle.sin())
        })
        .collect();
    painter.add(egui::Shape::closed_line(
        pts,
        Stroke::new(1.8_f32, p.accent),
    ));
    painter.circle_filled(c, 2.6, p.accent);
}

fn segmented_btn<'a>(text: &'a str, active: bool, p: &Palette) -> egui::Button<'a> {
    egui::Button::new(RichText::new(text).size(12.0).color(if active {
        p.text_primary
    } else {
        p.text_muted
    }))
    .fill(if active {
        p.bg_elevated
    } else {
        Color32::TRANSPARENT
    })
    .stroke(if active {
        Stroke::new(1.0_f32, p.border_strong)
    } else {
        Stroke::NONE
    })
    .corner_radius(CornerRadius::same(5))
    .min_size(Vec2::new(0.0, 24.0))
}

#[allow(clippy::too_many_arguments)]
fn centered_text_input(
    ui: &mut Ui,
    p: &Palette,
    value: &mut String,
    width: f32,
    height: f32,
    hint: &str,
    monospace: bool,
    enabled: bool,
    enter_pressed: &mut bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(7), p.bg_input);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, p.border_hairline),
        StrokeKind::Inside,
    );

    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + 10.0, rect.center().y - 9.0),
        Pos2::new(rect.right() - 10.0, rect.center().y + 10.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );

    let mut edit = TextEdit::singleline(value)
        .frame(false)
        .hint_text(RichText::new(hint).color(p.text_muted))
        .desired_width(inner.width());
    if monospace {
        edit = edit.font(FontId::new(12.5, FontFamily::Monospace));
    }
    let resp = child.add_enabled(enabled, edit);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.2_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        *enter_pressed = true;
    }
}

fn summary_stat(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    value: &str,
    sub: &str,
    value_color: Color32,
    left_divider: bool,
) {
    let start_rect = ui.available_rect_before_wrap();
    if left_divider {
        ui.painter().vline(
            start_rect.left() - 4.0,
            start_rect.top() + 4.0..=start_rect.top() + 52.0,
            Stroke::new(1.0_f32, p.border_hairline),
        );
    }

    Frame::new()
        .inner_margin(Margin {
            left: if left_divider { 10 } else { 0 },
            right: 4,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(label).size(11.5).color(p.text_muted));
                ui.label(
                    RichText::new(value)
                        .size(20.0)
                        .strong()
                        .monospace()
                        .color(value_color),
                );
                ui.label(RichText::new(sub).size(11.5).color(p.text_secondary));
            });
        });
}

fn filter_pill(
    ui: &mut Ui,
    p: &Palette,
    text: &str,
    active: bool,
    color: Color32,
    on_click: impl FnOnce(),
) {
    let fill = if active {
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            if p.dark { 46 } else { 32 },
        )
    } else {
        p.bg_surface
    };
    let stroke = Stroke::new(1.0_f32, if active { color } else { p.border_hairline });
    let text_color = if active {
        if p.dark { p.text_primary } else { color }
    } else {
        p.text_secondary
    };

    let btn = egui::Button::new(RichText::new(text).size(12.0).color(text_color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(14))
        .min_size(Vec2::new(0.0, 26.0));

    if ui.add(btn).clicked() {
        on_click();
    }
}

fn paint_custom_checkbox(
    ui: &mut Ui,
    cell_rect: Rect,
    p: &Palette,
    checked: bool,
    enabled: bool,
    item_id: usize,
) -> bool {
    let box_rect = Rect::from_center_size(cell_rect.center(), Vec2::splat(16.0));
    let resp = ui.interact(
        cell_rect,
        egui::Id::new(("row_cb", item_id)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let painter = ui.painter();

    if checked {
        painter.rect_filled(box_rect, CornerRadius::same(4), p.accent);
        let ink = p.on_accent();
        let c = box_rect.center();
        let pts = [
            Pos2::new(c.x - 4.0, c.y + 0.2),
            Pos2::new(c.x - 1.1, c.y + 3.2),
            Pos2::new(c.x + 4.2, c.y - 3.0),
        ];
        painter.line_segment([pts[0], pts[1]], Stroke::new(1.8_f32, ink));
        painter.line_segment([pts[1], pts[2]], Stroke::new(1.8_f32, ink));
    } else {
        painter.rect_filled(box_rect, CornerRadius::same(4), p.bg_input);
        let border = if resp.hovered() && enabled {
            p.accent
        } else {
            p.border_strong
        };
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(4),
            Stroke::new(1.4_f32, border),
            StrokeKind::Inside,
        );
    }

    resp.clicked() && enabled
}

fn paint_category_badge(painter: &egui::Painter, rect: Rect, p: &Palette, kind: ArtifactKind) {
    let color = p.kind_color(kind);
    let bg = Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        if p.dark { 28 } else { 22 },
    );
    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 120),
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        kind.label(),
        FontId::new(10.0, FontFamily::Monospace),
        color,
    );
}
