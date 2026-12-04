# tiny_http 0.12.0, vendored with one fix

The stand-in Hearth (crates/standin) serves on tiny_http. Its thread
pool (src/util/task_pool.rs, `TaskPool::spawn`) queued a new connection
for an idle thread whenever any thread was counted as waiting. A thread
stays counted until it wakes, so two connections arriving together both
went to the one idle thread: it took the first, whose loop then waited on
that kept-alive connection, and the second was not read until a thread
came free. A client saw a call unanswered until its own timeout (the
core's 60 s: Notes' four joined section lists).

The fix: a task gets a thread of its own unless more threads are waiting
than tasks are queued. Everything else is the published 0.12.0 (its
benches, examples and tests left out). Reproduced and checked by
crates/standin/tests/server.rs. Upstream has no newer release.
