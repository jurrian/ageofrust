//! Scheduled simulation events, so systems wake up when needed instead of polling every tick.

use std::collections::BTreeMap;

use crate::command::Tick;

/// Events ordered by the tick they are due, then by the order they were scheduled.
#[derive(Clone, Debug)]
pub struct TimerQueue<E> {
    events: BTreeMap<(Tick, u64), E>,
    next_seq: u64,
    now: Tick,
}

impl<E> TimerQueue<E> {
    /// Creates an empty queue at tick 0.
    pub fn new() -> TimerQueue<E> {
        TimerQueue {
            events: BTreeMap::new(),
            next_seq: 0,
            now: 0,
        }
    }

    /// Schedules `event` for tick `at`.
    ///
    /// # Panics
    /// If `at` is before the tick of the last `pop_due` call.
    pub fn schedule(&mut self, at: Tick, event: E) {
        assert!(
            at >= self.now,
            "event scheduled at tick {at} is in the past (now {})",
            self.now
        );
        self.events.insert((at, self.next_seq), event);
        self.next_seq += 1;
    }

    /// Removes and returns the earliest event due at or before `now`.
    pub fn pop_due(&mut self, now: Tick) -> Option<E> {
        self.now = self.now.max(now);
        let entry = self.events.first_entry()?;
        if entry.key().0 > now {
            return None;
        }
        Some(entry.remove())
    }
}

impl<E> Default for TimerQueue<E> {
    fn default() -> TimerQueue<E> {
        TimerQueue::new()
    }
}

#[cfg(test)]
mod tests {
    use super::TimerQueue;

    #[test]
    fn earlier_tick_pops_first() {
        let mut q = TimerQueue::new();
        q.schedule(5, "late");
        q.schedule(3, "early");
        assert_eq!(q.pop_due(10), Some("early"));
        assert_eq!(q.pop_due(10), Some("late"));
        assert_eq!(q.pop_due(10), None);
    }

    #[test]
    fn equal_ticks_pop_in_insertion_order() {
        let mut q = TimerQueue::new();
        q.schedule(4, 'a');
        q.schedule(4, 'b');
        q.schedule(4, 'c');
        assert_eq!(
            [q.pop_due(4), q.pop_due(4), q.pop_due(4)],
            [Some('a'), Some('b'), Some('c')]
        );
    }

    #[test]
    fn nothing_due_before_its_tick() {
        let mut q = TimerQueue::new();
        q.schedule(7, ());
        assert_eq!(q.pop_due(6), None);
        assert_eq!(q.pop_due(7), Some(()));
    }

    #[test]
    #[should_panic(expected = "in the past")]
    fn scheduling_in_the_past_panics() {
        let mut q = TimerQueue::new();
        q.pop_due(10);
        q.schedule(9, ());
    }

    #[test]
    fn scheduling_at_now_is_allowed() {
        let mut q = TimerQueue::new();
        q.pop_due(10);
        q.schedule(10, 1);
        assert_eq!(q.pop_due(10), Some(1));
    }
}
