use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualWindow {
    pub start_index: usize,
    pub end_index: usize,
    pub top_padding_px: usize,
    pub bottom_padding_px: usize,
    pub visible_count: usize,
}

pub struct VirtualTableMath {
    pub row_height_px: usize,
    pub overscan_buffer: usize,
}

impl VirtualTableMath {
    pub fn new(row_height_px: usize, overscan_buffer: usize) -> Self {
        Self {
            row_height_px,
            overscan_buffer,
        }
    }

    /// Computes the active virtual window in O(1) time
    pub fn compute_window(&self, total_items: usize, viewport_height_px: usize, scroll_top_px: usize) -> VirtualWindow {
        if total_items == 0 || self.row_height_px == 0 {
            return VirtualWindow {
                start_index: 0,
                end_index: 0,
                top_padding_px: 0,
                bottom_padding_px: 0,
                visible_count: 0,
            };
        }

        let first_visible = scroll_top_px / self.row_height_px;
        let visible_items = (viewport_height_px + self.row_height_px - 1) / self.row_height_px;

        let start_index = first_visible.saturating_sub(self.overscan_buffer);
        let end_index = (first_visible + visible_items + self.overscan_buffer).min(total_items);

        let top_padding_px = start_index * self.row_height_px;
        let bottom_padding_px = (total_items.saturating_sub(end_index)) * self.row_height_px;
        let visible_count = end_index.saturating_sub(start_index);

        VirtualWindow {
            start_index,
            end_index,
            top_padding_px,
            bottom_padding_px,
            visible_count,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandItem {
    pub id: String,
    pub title: String,
    pub category: String, // "action" | "track" | "playlist" | "eq_preset"
    pub shortcut: Option<String>,
}

pub struct CommandPaletteIndex {
    items: Vec<CommandItem>,
}

impl CommandPaletteIndex {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn add_item(&mut self, id: &str, title: &str, category: &str, shortcut: Option<&str>) {
        self.items.push(CommandItem {
            id: id.to_string(),
            title: title.to_string(),
            category: category.to_string(),
            shortcut: shortcut.map(|s| s.to_string()),
        });
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Fuzzy search ranking with prefix and word boundary bonuses
    pub fn search(&self, query: &str, limit: usize) -> Vec<(CommandItem, i32)> {
        if query.trim().is_empty() {
            return self.items.iter().take(limit).map(|item| (item.clone(), 0)).collect();
        }

        let q = query.to_lowercase();
        let mut scored: Vec<(CommandItem, i32)> = Vec::new();

        for item in &self.items {
            let t = item.title.to_lowercase();
            if let Some(pos) = t.find(&q) {
                let mut score = 100 - (pos as i32 * 2);
                if pos == 0 {
                    score += 50; // prefix bonus
                } else if t.as_bytes().get(pos - 1) == Some(&b' ') {
                    score += 30; // word boundary bonus
                }
                scored.push((item.clone(), score));
            } else {
                // Subsequence matching
                let mut q_chars = q.chars();
                let mut curr_target = q_chars.next();
                let mut matched_chars = 0;
                for ch in t.chars() {
                    if let Some(target) = curr_target {
                        if ch == target {
                            matched_chars += 1;
                            curr_target = q_chars.next();
                        }
                    }
                }
                if curr_target.is_none() {
                    let score = 20 + matched_chars as i32;
                    scored.push((item.clone(), score));
                }
            }
        }

        scored.sort_by(|a, b| b.1.cmp(&a.1));
        scored.truncate(limit);
        scored
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct MiniPlayerPhysics {
    pub snap_distance_px: i32,
    pub contracted_size: (i32, i32), // (260, 64)
    pub expanded_size: (i32, i32),   // (320, 128)
}

impl MiniPlayerPhysics {
    pub fn new() -> Self {
        Self {
            snap_distance_px: 24,
            contracted_size: (260, 64),
            expanded_size: (320, 128),
        }
    }

    /// Snaps window rect against work area boundaries if within 24px
    pub fn snap_position(&self, win: Rect, work_area: Rect) -> (i32, i32) {
        let mut snapped_x = win.x;
        let mut snapped_y = win.y;

        // Left edge
        let dist_left = (win.x - work_area.x).abs();
        if dist_left <= self.snap_distance_px {
            snapped_x = work_area.x;
        }

        // Right edge
        let win_right = win.x + win.width;
        let work_right = work_area.x + work_area.width;
        let dist_right = (work_right - win_right).abs();
        if dist_right <= self.snap_distance_px {
            snapped_x = work_right - win.width;
        }

        // Top edge
        let dist_top = (win.y - work_area.y).abs();
        if dist_top <= self.snap_distance_px {
            snapped_y = work_area.y;
        }

        // Bottom edge
        let win_bottom = win.y + win.height;
        let work_bottom = work_area.y + work_area.height;
        let dist_bottom = (work_bottom - win_bottom).abs();
        if dist_bottom <= self.snap_distance_px {
            snapped_y = work_bottom - win.height;
        }

        (snapped_x, snapped_y)
    }
}

pub struct ShaderTeardownTracker {
    pub active_buffers: usize,
    pub active_vaos: usize,
    pub active_shaders: usize,
    pub active_programs: usize,
    pub context_lost: bool,
}

impl ShaderTeardownTracker {
    pub fn new_active() -> Self {
        Self {
            active_buffers: 2,
            active_vaos: 1,
            active_shaders: 2,
            active_programs: 1,
            context_lost: false,
        }
    }

    pub fn destroy(&mut self) {
        self.active_buffers = 0;
        self.active_vaos = 0;
        self.active_shaders = 0;
        self.active_programs = 0;
        self.context_lost = true;
    }

    pub fn is_clean(&self) -> bool {
        self.active_buffers == 0
            && self.active_vaos == 0
            && self.active_shaders == 0
            && self.active_programs == 0
            && self.context_lost
    }
}
