//! At most so many reports an hour from one sender, kept in memory only.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

use super::sender::Sender;

const REPORTS_AN_HOUR: usize = 300;
const MOST_SENDERS: usize = 100_000;
const WINDOW_SECONDS: u32 = 60 * 60;

/// Times are how long the program has run, in whole seconds: small, as there
/// may be 300 for each of 100,000 senders.
#[derive(Default)]
pub struct RateLimiter {
    senders: HashMap<Sender, Recent>,
    /// The senders in the order they were last heard from, by turn.
    by_turn: BTreeMap<u64, Sender>,
    next_turn: u64,
}

struct Recent {
    turn: u64,
    last_heard: u32,
    taken: VecDeque<u32>,
}

impl RateLimiter {
    /// Whether to take another report from `sender`, which then counts.
    /// `now` is how long the program has run.
    pub fn allows(&mut self, sender: Sender, now: Duration) -> bool {
        let now = u32::try_from(now.as_secs()).unwrap_or(u32::MAX);
        self.forget_silent_senders(now);

        let turn = self.next_turn;
        self.next_turn += 1;
        self.by_turn.insert(turn, sender);
        let recent = match self.senders.entry(sender) {
            std::collections::hash_map::Entry::Occupied(known) => {
                let recent = known.into_mut();
                self.by_turn.remove(&recent.turn);
                recent.turn = turn;
                recent.last_heard = now;
                recent
            }
            std::collections::hash_map::Entry::Vacant(new) => {
                new.insert(Recent { turn, last_heard: now, taken: VecDeque::new() })
            }
        };
        let allowed = recent.take(now);
        if self.senders.len() > MOST_SENDERS {
            self.forget_oldest_sender();
        }
        allowed
    }

    fn forget_silent_senders(&mut self, now: u32) {
        while let Some(oldest) = self.by_turn.values().next()
            && has_passed(self.senders[oldest].last_heard, now)
        {
            self.forget_oldest_sender();
        }
    }

    fn forget_oldest_sender(&mut self) {
        if let Some((_, oldest)) = self.by_turn.pop_first() {
            self.senders.remove(&oldest);
        }
    }
}

impl Recent {
    fn take(&mut self, now: u32) -> bool {
        while self.taken.front().is_some_and(|time| has_passed(*time, now)) {
            self.taken.pop_front();
        }
        let allowed = self.taken.len() < REPORTS_AN_HOUR;
        if allowed {
            self.taken.push_back(now);
        }
        allowed
    }
}

fn has_passed(time: u32, now: u32) -> bool {
    now.saturating_sub(time) >= WINDOW_SECONDS
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    fn sender(number: u32) -> Sender {
        Sender::V4(Ipv4Addr::from_bits(number))
    }

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn the_301st_report_in_an_hour_is_refused() {
        let mut limiter = RateLimiter::default();
        assert!((0..300).all(|second| limiter.allows(sender(1), at(second))));
        assert!(!limiter.allows(sender(1), at(300)));
        assert!(limiter.allows(sender(2), at(300)));
    }

    #[test]
    fn each_report_stops_counting_after_an_hour() {
        let mut limiter = RateLimiter::default();
        assert!(limiter.allows(sender(1), at(0)));
        assert!((0..299).all(|_| limiter.allows(sender(1), at(1800))));
        assert!(!limiter.allows(sender(1), at(3599)));
        assert!(limiter.allows(sender(1), at(3600)));
        assert!(!limiter.allows(sender(1), at(3600)));
    }

    #[test]
    fn a_silent_sender_is_forgotten_after_an_hour() {
        let mut limiter = RateLimiter::default();
        limiter.allows(sender(1), at(0));
        limiter.allows(sender(2), at(10));
        limiter.allows(sender(1), at(20));
        limiter.allows(sender(3), at(3610));
        assert!(limiter.senders.contains_key(&sender(1)));
        assert!(!limiter.senders.contains_key(&sender(2)));
        limiter.allows(sender(3), at(3620));
        assert!(!limiter.senders.contains_key(&sender(1)));
        assert_eq!((limiter.senders.len(), limiter.by_turn.len()), (1, 1));
    }

    #[test]
    fn past_the_bound_the_sender_heard_longest_ago_is_dropped() {
        let mut limiter = RateLimiter::default();
        let most = MOST_SENDERS as u32;
        for number in 0..most {
            limiter.allows(sender(number), at(0));
        }
        limiter.allows(sender(0), at(1));
        limiter.allows(sender(most), at(2));
        assert_eq!((limiter.senders.len(), limiter.by_turn.len()), (MOST_SENDERS, MOST_SENDERS));
        assert!(limiter.senders.contains_key(&sender(0)));
        assert!(!limiter.senders.contains_key(&sender(1)));
    }
}
