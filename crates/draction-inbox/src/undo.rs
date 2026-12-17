use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::VecDeque;

#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub event_id: String,
    pub src_path: String,
    pub dst_path: String,
    pub is_copy: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Copy, Debug)]
pub struct UndoLimits {
    pub depth: usize,
    pub ttl_secs: i64,
}

impl Default for UndoLimits {
    fn default() -> Self {
        Self { depth: 5, ttl_secs: 10 }
    }
}

pub struct UndoStack {
    entries: VecDeque<UndoEntry>,
    limits: UndoLimits,
}

impl UndoStack {
    pub fn new() -> Self {
        Self::with_limits(UndoLimits::default())
    }

    pub fn with_limits(limits: UndoLimits) -> Self {
        let mut stack = Self {
            entries: VecDeque::new(),
            limits,
        };
        stack.trim_to_depth();
        stack
    }

    /// Apply per-stack limits. Entries over the new depth are dropped.
    pub fn set_limits(&mut self, depth: usize, ttl_secs: i64) {
        self.limits = UndoLimits { depth, ttl_secs };
        self.trim_to_depth();
    }

    pub fn limits(&self) -> UndoLimits {
        self.limits
    }

    pub fn push(&mut self, entry: UndoEntry) {
        if self.limits.depth == 0 {
            return;
        }
        if self.entries.len() >= self.limits.depth {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Point the entry for `event_id` at the file's current location.
    /// Returns false when no entry matches.
    pub fn update_dst(&mut self, event_id: &str, new_dst: &str) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.event_id == event_id) {
            entry.dst_path = new_dst.to_string();
            return true;
        }
        false
    }

    /// Mark the entry for `event_id` as a copy (undo removes the copy, not the
    /// original). Returns false when no entry matches.
    pub fn set_is_copy(&mut self, event_id: &str, is_copy: bool) -> bool {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.event_id == event_id) {
            entry.is_copy = is_copy;
            return true;
        }
        false
    }

    /// The newest entry still inside its own undo window, without consuming it.
    pub fn latest(&self) -> Option<UndoEntry> {
        self.entries
            .back()
            .filter(|entry| !self.is_expired(entry))
            .cloned()
    }

    pub fn try_undo(&mut self, event_id: &str) -> Result<Option<UndoEntry>> {
        let now = Utc::now();
        if let Some(pos) = self.entries.iter().position(|e| e.event_id == event_id) {
            let entry = &self.entries[pos];
            let elapsed = (now - entry.created_at).num_seconds();
            if elapsed > self.limits.ttl_secs {
                return Ok(None); // expired
            }
            Ok(Some(self.entries.remove(pos).unwrap()))
        } else {
            Ok(None)
        }
    }

    /// Invalidate undo for an event (e.g., workflow started).
    pub fn invalidate(&mut self, event_id: &str) {
        self.entries.retain(|e| e.event_id != event_id);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn is_expired(&self, entry: &UndoEntry) -> bool {
        (Utc::now() - entry.created_at).num_seconds() > self.limits.ttl_secs
    }

    fn trim_to_depth(&mut self) {
        while self.entries.len() > self.limits.depth {
            self.entries.pop_front();
        }
    }
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(event_id: &str, age_secs: i64) -> UndoEntry {
        UndoEntry {
            event_id: event_id.to_string(),
            src_path: format!("/src/{event_id}.txt"),
            dst_path: format!("/inbox/{event_id}.txt"),
            is_copy: true,
            created_at: Utc::now() - chrono::Duration::seconds(age_secs),
        }
    }

    #[test]
    fn defaults_keep_five_entries_and_ten_seconds() {
        let stack = UndoStack::new();
        assert_eq!(stack.limits().depth, 5);
        assert_eq!(stack.limits().ttl_secs, 10);
    }

    #[test]
    fn push_drops_oldest_beyond_depth() {
        let mut stack = UndoStack::new();
        for i in 0..7 {
            stack.push(entry(&format!("evt_{i}"), 0));
        }
        assert_eq!(stack.len(), 5);
        assert_eq!(stack.entries.front().map(|e| e.event_id.as_str()), Some("evt_2"));
    }

    #[test]
    fn set_limits_trims_existing_entries() {
        let mut stack = UndoStack::new();
        for i in 0..5 {
            stack.push(entry(&format!("evt_{i}"), 0));
        }
        stack.set_limits(2, 60);
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.entries.front().map(|e| e.event_id.as_str()), Some("evt_3"));
        assert!(stack.try_undo("evt_0").unwrap().is_none());
        assert!(stack.try_undo("evt_4").unwrap().is_some());
    }

    #[test]
    fn set_limits_applies_new_ttl() {
        let mut stack = UndoStack::new();
        stack.push(entry("evt_old", 30));
        assert!(stack.try_undo("evt_old").unwrap().is_none());

        stack.set_limits(5, 60);
        assert!(stack.try_undo("evt_old").unwrap().is_some());
    }

    #[test]
    fn latest_returns_newest_unexpired_entry() {
        let mut stack = UndoStack::new();
        stack.push(entry("evt_old", 30));
        stack.push(entry("evt_new", 0));
        let latest = stack.latest().expect("newest entry must be unexpired");
        assert_eq!(latest.event_id, "evt_new");
    }

    #[test]
    fn latest_is_none_when_every_entry_expired() {
        let mut stack = UndoStack::new();
        stack.push(entry("evt_gone", 30));
        assert!(stack.latest().is_none());
    }

    #[test]
    fn update_dst_rewrites_matching_entry_only() {
        let mut stack = UndoStack::new();
        stack.push(entry("evt_a", 0));
        stack.push(entry("evt_b", 0));

        assert!(stack.update_dst("evt_a", "/moved/a.txt"));
        assert!(!stack.update_dst("evt_missing", "/moved/x.txt"));

        let a = stack.try_undo("evt_a").unwrap().unwrap();
        assert_eq!(a.dst_path, "/moved/a.txt");
        let b = stack.try_undo("evt_b").unwrap().unwrap();
        assert_eq!(b.dst_path, "/inbox/evt_b.txt");
    }

    #[test]
    fn depth_zero_rejects_pushes() {
        let mut stack = UndoStack::new();
        stack.set_limits(0, 10);
        stack.push(entry("evt_x", 0));
        assert!(stack.is_empty());
    }
}
