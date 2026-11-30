//! The result ids recent searches handed to the UI.
//!
//! `run_result` only accepts an id from this set, so a UI that makes up an
//! id (say `file:/some/path`) cannot run anything the core did not offer.
//! The set is bounded: the oldest ids are forgotten first, and an id that
//! is issued again counts as new.

use std::collections::{HashMap, VecDeque};

/// Enough for the last few dozen searches of up to `MAX_RESULTS` rows.
pub const CAPACITY: usize = 2048;

#[derive(Debug)]
pub struct IssuedIds {
    capacity: usize,
    /// Id → the sequence number of its latest issue.
    latest: HashMap<String, u64>,
    /// Issues in order, oldest first; stale entries are skipped on eviction.
    order: VecDeque<(String, u64)>,
    next: u64,
}

impl Default for IssuedIds {
    fn default() -> Self {
        Self::with_capacity(CAPACITY)
    }
}

impl IssuedIds {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            latest: HashMap::new(),
            order: VecDeque::new(),
            next: 0,
        }
    }

    pub fn issue(&mut self, id: &str) {
        self.next += 1;
        self.latest.insert(id.to_owned(), self.next);
        self.order.push_back((id.to_owned(), self.next));
        while self.latest.len() > self.capacity {
            self.evict_oldest();
        }
        // Re-issued ids leave stale entries behind; keep the queue bounded.
        if self.order.len() > self.capacity * 2 {
            self.order
                .retain(|(id, sequence)| self.latest.get(id) == Some(sequence));
        }
    }

    fn evict_oldest(&mut self) {
        while let Some((id, sequence)) = self.order.pop_front() {
            if self.latest.get(&id) == Some(&sequence) {
                self.latest.remove(&id);
                return;
            }
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.latest.contains_key(id)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.latest.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_only_issued_ids() {
        let mut issued = IssuedIds::default();
        issued.issue("app:/Applications/Safari.app");
        assert!(issued.contains("app:/Applications/Safari.app"));
        assert!(!issued.contains("file:/etc/passwd"));
    }

    #[test]
    fn forgets_the_oldest_ids_first() {
        let mut issued = IssuedIds::with_capacity(3);
        for id in ["a:1", "a:2", "a:3", "a:4"] {
            issued.issue(id);
        }
        assert!(!issued.contains("a:1"));
        assert!(issued.contains("a:2") && issued.contains("a:4"));
        assert_eq!(issued.len(), 3);
    }

    #[test]
    fn issuing_again_refreshes_an_id() {
        let mut issued = IssuedIds::with_capacity(2);
        issued.issue("a:1");
        issued.issue("a:2");
        issued.issue("a:1");
        issued.issue("a:3");
        assert!(issued.contains("a:1"));
        assert!(!issued.contains("a:2"));
    }

    #[test]
    fn stays_bounded_when_the_same_ids_repeat() {
        let mut issued = IssuedIds::with_capacity(4);
        for _ in 0..1000 {
            for id in ["a:1", "a:2"] {
                issued.issue(id);
            }
        }
        assert_eq!(issued.len(), 2);
        assert!(issued.order.len() <= 8);
    }
}
