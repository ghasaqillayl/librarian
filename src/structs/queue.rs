//! Hand-written FIFO queue using two stacks (amortised O(1) enqueue/dequeue).
//!
//! `push` appends to the back stack. `pop` reverses the back stack into the
//! front stack only when the front is empty, so each element is moved at most
//! once and every operation is O(1) amortised with O(n) worst-case space.

#[derive(Debug, Default)]
pub struct Queue<T> {
    front: Vec<T>,
    back: Vec<T>,
}

impl<T> Queue<T> {
    pub fn new() -> Self {
        Self {
            front: Vec::new(),
            back: Vec::new(),
        }
    }

    pub fn push(&mut self, value: T) {
        self.back.push(value);
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.front.is_empty() {
            while let Some(value) = self.back.pop() {
                self.front.push(value);
            }
        }
        self.front.pop()
    }

    pub fn is_empty(&self) -> bool {
        self.front.is_empty() && self.back.is_empty()
    }

    pub fn len(&self) -> usize {
        self.front.len() + self.back.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_order_is_preserved_across_stack_transfers() {
        let mut q = Queue::new();
        assert!(q.is_empty());
        q.push(1);
        q.push(2);
        q.push(3);
        assert_eq!(q.len(), 3);
        assert_eq!(q.pop(), Some(1));
        q.push(4);
        assert_eq!(q.pop(), Some(2));
        assert_eq!(q.pop(), Some(3));
        assert_eq!(q.pop(), Some(4));
        assert!(q.is_empty());
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn repeated_drain_and_refill_stays_in_order() {
        let mut q = Queue::new();
        for round in 0..10 {
            for i in 0..5 {
                q.push(round * 5 + i);
            }
            for i in 0..5 {
                assert_eq!(q.pop(), Some(round * 5 + i));
            }
            assert!(q.is_empty());
        }
    }
}
