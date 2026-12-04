/// Undo and redo over whole-state snapshots. iced's text editor keeps no history of its own, and
/// for files this small a snapshot per step is cheaper than diffing; the cap bounds the memory.
pub struct History<T> {
    past: Vec<T>,
    future: Vec<T>,
    cap: usize,
}

impl<T> History<T> {
    pub fn new(cap: usize) -> History<T> {
        History {
            past: Vec::new(),
            future: Vec::new(),
            cap,
        }
    }

    /// Remembers `state`, the one just before a change; a change discards whatever could be redone.
    pub fn record(&mut self, state: T) {
        self.future.clear();
        self.past.push(state);
        if self.past.len() > self.cap {
            self.past.remove(0);
        }
    }

    /// The state to go back to, given the `current` one, which becomes redoable.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let previous = self.past.pop()?;
        self.future.push(current);
        Some(previous)
    }

    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.future.pop()?;
        self.past.push(current);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_returns_the_recorded_state_and_redo_the_one_left() {
        let mut h = History::new(10);
        h.record("a");
        assert_eq!(h.undo("ab"), Some("a"));
        assert_eq!(h.redo("a"), Some("ab"));
        assert_eq!(h.redo("ab"), None);
    }

    #[test]
    fn undo_with_nothing_recorded_is_none() {
        assert_eq!(History::<&str>::new(10).undo("x"), None);
    }

    #[test]
    fn a_new_change_discards_the_redo_stack() {
        let mut h = History::new(10);
        h.record("a");
        h.undo("ab");
        h.record("a");
        assert_eq!(h.redo("ac"), None);
    }

    #[test]
    fn the_cap_drops_the_oldest_state() {
        let mut h = History::new(2);
        for s in ["a", "b", "c"] {
            h.record(s);
        }
        assert_eq!(h.undo("d"), Some("c"));
        assert_eq!(h.undo("c"), Some("b"));
        assert_eq!(h.undo("b"), None);
    }
}
