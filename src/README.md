# src

The program. Deciding is kept apart from doing: `report` (what is a report, in
each shape the app has sent), `collect/rate_limit` and `collect/sender` (who
may send one now) and `totals` (what the reports add up to) read no clock,
network or store. `collect.rs` serves reports, and `store` keeps them behind
one interface: Firestore, or memory in tests.
