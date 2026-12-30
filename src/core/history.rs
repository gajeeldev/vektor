//! Deshacer y rehacer por instantáneas. Los píxeles se comparten, no se copian.

const LIMIT: usize = 100;

pub struct History<T> {
    past: Vec<(u64, T)>,
    now: (u64, T),
    future: Vec<(u64, T)>,
    next: u64,
}

impl<T> History<T> {
    pub fn new(first: T) -> Self { History { past: vec![], now: (0, first), future: vec![], next: 1 } }

    pub fn now(&self) -> &T { &self.now.1 }

    /// Identifica el estado actual: volver a él con deshacer da el mismo número.
    pub fn rev(&self) -> u64 { self.now.0 }

    pub fn push(&mut self, value: T) {
        let old = std::mem::replace(&mut self.now, (self.next, value));
        self.next += 1;
        self.past.push(old);
        if self.past.len() > LIMIT {
            self.past.remove(0);
        }
        self.future.clear();
    }

    pub fn undo(&mut self) -> bool { Self::shift(&mut self.past, &mut self.now, &mut self.future) }

    pub fn redo(&mut self) -> bool { Self::shift(&mut self.future, &mut self.now, &mut self.past) }

    pub fn can_undo(&self) -> bool { !self.past.is_empty() }

    pub fn can_redo(&self) -> bool { !self.future.is_empty() }

    fn shift(from: &mut Vec<(u64, T)>, now: &mut (u64, T), to: &mut Vec<(u64, T)>) -> bool {
        let Some(value) = from.pop() else { return false };
        to.push(std::mem::replace(now, value));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_branching() {
        let mut h = History::new('a');
        h.push('b');
        h.push('c');
        let c = h.rev();
        assert!(h.undo() && h.undo() && !h.undo());
        assert_eq!((*h.now(), h.rev()), ('a', 0));
        assert!(h.redo() && h.redo() && !h.redo());
        assert_eq!((*h.now(), h.rev()), ('c', c));
        h.undo();
        h.push('d');
        assert!(!h.can_redo() && h.rev() != c);
    }
}
