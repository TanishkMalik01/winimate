use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use crate::effect::WindowRect;

/// Captured RGBA8 window snapshot stored for close/minimize playback.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub rect: WindowRect,
    pub captured_at: Instant,
}

impl Snapshot {
    pub fn byte_len(&self) -> usize {
        self.pixels.len()
    }

    /// Returns true if the buffer has valid RGBA dimensions and contains non-uniform content
    /// (rejects blank, transparent, solid-black, and unpainted solid-white frames).
    pub fn is_usable(&self) -> bool {
        let expected = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        if self.width < 16 || self.height < 16 || self.pixels.len() != expected {
            return false;
        }
        let step_x = (self.width / 16).max(1) as usize;
        let step_y = (self.height / 16).max(1) as usize;
        let w = self.width as usize;
        let mut visible = 0usize;
        let mut lit = 0usize;
        let mut min_lum = u16::MAX;
        let mut max_lum = 0u16;
        let mut y = 0usize;
        while y < self.height as usize {
            let mut x = 0usize;
            while x < w {
                let idx = (y * w + x) * 4;
                let r = self.pixels[idx] as u16;
                let g = self.pixels[idx + 1] as u16;
                let b = self.pixels[idx + 2] as u16;
                let a = self.pixels[idx + 3];
                if a > 16 {
                    visible += 1;
                    let lum = (r * 3 + g * 4 + b) / 8;
                    min_lum = min_lum.min(lum);
                    max_lum = max_lum.max(lum);
                    if r > 4 || g > 4 || b > 4 {
                        lit += 1;
                    }
                }
                x += step_x;
            }
            y += step_y;
        }
        // Require non-zero visible pixels and luminance variation so unpainted
        // solid-white / solid-black window shells are never animated.
        visible >= 4 && lit > 0 && max_lum.saturating_sub(min_lum) > 4
    }
}

/// Bounded LRU snapshot cache keyed by native window handle (`HWND as isize`).
#[derive(Debug)]
pub struct SnapshotCache {
    max_bytes: usize,
    used_bytes: usize,
    entries: HashMap<isize, Snapshot>,
    order: VecDeque<isize>,
}

impl SnapshotCache {
    pub fn new(max_mb: u32) -> Self {
        Self {
            max_bytes: (max_mb.clamp(16, 1024) as usize) * 1024 * 1024,
            used_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn set_budget_mb(&mut self, max_mb: u32) {
        self.max_bytes = (max_mb.clamp(16, 1024) as usize) * 1024 * 1024;
        self.evict_if_needed();
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn insert(&mut self, key: isize, snapshot: Snapshot) {
        if snapshot.byte_len() > self.max_bytes {
            self.remove(key);
            return;
        }
        self.remove(key);
        self.used_bytes += snapshot.byte_len();
        self.entries.insert(key, snapshot);
        self.order.push_back(key);
        self.evict_if_needed();
    }

    pub fn get(&mut self, key: isize) -> Option<&Snapshot> {
        if self.entries.contains_key(&key) {
            self.order.retain(|k| *k != key);
            self.order.push_back(key);
            self.entries.get(&key)
        } else {
            None
        }
    }

    pub fn remove(&mut self, key: isize) -> Option<Snapshot> {
        self.order.retain(|k| *k != key);
        let removed = self.entries.remove(&key)?;
        self.used_bytes = self.used_bytes.saturating_sub(removed.byte_len());
        Some(removed)
    }

    fn evict_if_needed(&mut self) {
        while self.used_bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.used_bytes = self.used_bytes.saturating_sub(removed.byte_len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_snap(w: u32, h: u32, value: u8) -> Snapshot {
        Snapshot {
            width: w,
            height: h,
            pixels: vec![value; (w * h * 4) as usize],
            rect: WindowRect::new(0.0, 0.0, w as f32, h as f32, 1.0),
            captured_at: Instant::now(),
        }
    }

    #[test]
    fn usability_rejects_blank_and_tiny_captures() {
        assert!(!make_snap(8, 8, 255).is_usable());
        assert!(!make_snap(64, 64, 0).is_usable());
        assert!(!make_snap(64, 64, 255).is_usable());
        let mut valid = make_snap(64, 64, 240);
        // Paint a dark title bar across the top so it resembles a real window.
        for px in valid.pixels[..64 * 12 * 4].as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[30, 30, 34, 255]);
        }
        assert!(valid.is_usable());
    }

    #[test]
    fn lru_evicts_oldest_over_budget() {
        let mut cache = SnapshotCache::new(16);
        let single_bytes = 2048 * 1024 * 4; // 8 MiB
        assert_eq!(single_bytes, 8 * 1024 * 1024);
        cache.insert(1, make_snap(2048, 1024, 120));
        cache.insert(2, make_snap(2048, 1024, 140));
        assert_eq!(cache.len(), 2);
        // Touch key 1 so key 2 becomes oldest.
        assert!(cache.get(1).is_some());
        cache.insert(3, make_snap(2048, 1024, 160));
        assert!(cache.get(2).is_none());
        assert!(cache.get(1).is_some());
        assert!(cache.get(3).is_some());
        assert!(cache.used_bytes() <= 16 * 1024 * 1024);
    }
}
