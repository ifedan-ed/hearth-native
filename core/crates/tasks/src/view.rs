//! What a Tasks screen shows, worked out from the device's rows alone
//! (the web's tapi.ts, shared here so every app draws the same lists):
//! which tasks a view holds, their tree of subtasks in order, the
//! headings they fall under (Overdue and the days, a list's sections),
//! and the counts beside each view. Pure: the rows, the lists and the
//! clock come in.

use crate::dates::{self, Due};
use hearth_core_store::{TaskListRow, TaskRecord};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// A view of the tasks, as Todoist's side bar has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Every task of the lists not hidden.
    All,
    /// Due today or earlier.
    Today,
    /// Everything with a due, by day.
    Upcoming,
    /// High priority (p1).
    Important,
    /// One list, by its sections.
    List(i64),
}

/// The order of tasks under a heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// The person's own order (dragged), then oldest first.
    Manual,
    /// Soonest due first.
    Due,
    /// Highest priority first.
    Priority,
    /// By title.
    Title,
}

/// One row: a task, how deep under others, and its subtasks' counts.
#[derive(Debug, Clone)]
pub struct Node<'a> {
    /// The task.
    pub task: &'a TaskRecord,
    /// 0 at the top, 1 for a subtask, and so on.
    pub depth: u32,
    /// Its subtasks.
    pub children: u32,
    /// Those still open.
    pub open_children: u32,
}

/// What a heading is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupKind {
    /// No heading (the view's rows as they are; a list's tasks in no
    /// section).
    Plain,
    /// Overdue.
    Overdue,
    /// A day (days since 1970-01-01).
    Day(i64),
    /// A section of the list.
    Section(String),
}

/// A heading and its rows.
#[derive(Debug, Clone)]
pub struct Group<'a> {
    /// What it is.
    pub kind: GroupKind,
    /// The rows under it.
    pub rows: Vec<Node<'a>>,
}

/// The clock a view is read at: now, and the person's offset from UTC.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    /// Unix milliseconds.
    pub now_ms: i64,
    /// Minutes east of UTC.
    pub offset_min: i32,
}

impl Clock {
    /// Today (days since 1970-01-01).
    pub fn today(&self) -> i64 {
        dates::day_of_ms(self.now_ms, self.offset_min)
    }

    /// A task's due, read.
    pub fn due(&self, t: &TaskRecord) -> Option<Due> {
        dates::due_of(&t.due, self.offset_min)
    }
}

/// Completed or cancelled.
pub fn is_done(t: &TaskRecord) -> bool {
    t.status == "COMPLETED" || t.status == "CANCELLED"
}

/// RFC 5545's 1 to 9 in Todoist's three: 1 high (1-4), 2 medium (5), 3
/// low (6-9); 0 none.
pub fn priority_level(p: i64) -> u8 {
    match p {
        1..=4 => 1,
        5 => 2,
        6.. => 3,
        _ => 0,
    }
}

/// Whether `t` is in `view`; `visible` holds the lists not hidden.
pub fn in_view(t: &TaskRecord, view: View, visible: &HashSet<i64>, clock: &Clock) -> bool {
    match view {
        View::List(id) => t.list == id,
        View::All => visible.contains(&t.list),
        View::Today => visible.contains(&t.list) && clock.due(t).is_some_and(|d| d.day <= clock.today()),
        View::Upcoming => visible.contains(&t.list) && clock.due(t).is_some(),
        View::Important => visible.contains(&t.list) && priority_level(t.priority) == 1,
    }
}

/// The lists not hidden.
pub fn visible(lists: &[TaskListRow]) -> HashSet<i64> {
    lists.iter().filter(|l| !l.hidden).map(|l| l.id).collect()
}

/// Orders two siblings.
fn compare(a: &TaskRecord, b: &TaskRecord, sort: Sort, clock: &Clock) -> Ordering {
    let by_due = || {
        let d = |t: &TaskRecord| clock.due(t).map(|d| d.deadline_ms(clock.offset_min)).unwrap_or(i64::MAX);
        d(a).cmp(&d(b))
    };
    let by_prio = || {
        let p = |t: &TaskRecord| if t.priority > 0 { t.priority } else { 10 };
        p(a).cmp(&p(b))
    };
    let by_order = || a.order.unwrap_or(i64::MAX).cmp(&b.order.unwrap_or(i64::MAX));
    let by_created = || a.created.cmp(&b.created);
    let by_title = || a.summary.to_lowercase().cmp(&b.summary.to_lowercase());
    let steps: &[&dyn Fn() -> Ordering] = match sort {
        Sort::Due => &[&by_due, &by_prio, &by_created],
        Sort::Priority => &[&by_prio, &by_due, &by_created],
        Sort::Title => &[&by_title],
        Sort::Manual => &[&by_order, &by_created],
    };
    steps.iter().map(|f| f()).find(|o| o.is_ne()).unwrap_or_else(|| a.summary.cmp(&b.summary))
}

/// Lays tasks out as rows: each parent followed by its subtasks, any
/// depth, siblings sorted. A subtask whose parent is not among them is a
/// top-level row. With `hide_done`, finished tasks are left out unless
/// they still have open subtasks (those keep their place).
pub fn tree<'a>(tasks: &[&'a TaskRecord], sort: Sort, hide_done: bool, clock: &Clock) -> Vec<Node<'a>> {
    let key = |t: &TaskRecord, uid: &str| format!("{}/{uid}", t.list);
    let by_uid: HashSet<String> = tasks.iter().filter(|t| !t.uid.is_empty()).map(|t| key(t, &t.uid)).collect();
    let mut kids: HashMap<String, Vec<&'a TaskRecord>> = HashMap::new();
    let mut roots = Vec::new();
    for &t in tasks {
        let p = key(t, &t.parent);
        if !t.parent.is_empty() && by_uid.contains(&p) && t.parent != t.uid {
            kids.entry(p).or_default().push(t);
        } else {
            roots.push(t);
        }
    }
    // Whether a task has open subtasks anywhere below it.
    fn open_below(
        k: &str,
        kids: &HashMap<String, Vec<&TaskRecord>>,
        seen: &mut HashSet<String>,
        memo: &mut HashMap<String, bool>,
    ) -> bool {
        if let Some(&r) = memo.get(k) {
            return r;
        }
        if !seen.insert(k.to_string()) {
            return false;
        }
        let r = kids.get(k).is_some_and(|ks| {
            ks.iter().any(|c| !is_done(c) || open_below(&format!("{}/{}", c.list, c.uid), kids, seen, memo))
        });
        memo.insert(k.to_string(), r);
        r
    }
    let mut memo = HashMap::new();
    let mut out = Vec::new();
    // Depth first, each level sorted; `path` guards against a cycle of
    // parents (a broken file must not hang the screen).
    roots.sort_by(|a, b| compare(a, b, sort, clock));
    walk(&roots, 0, &HashSet::new(), &kids, sort, hide_done, clock, &mut memo, &mut out);
    #[allow(clippy::too_many_arguments)]
    fn walk<'a>(
        level: &[&'a TaskRecord],
        depth: u32,
        path: &HashSet<String>,
        kids: &HashMap<String, Vec<&'a TaskRecord>>,
        sort: Sort,
        hide_done: bool,
        clock: &Clock,
        memo: &mut HashMap<String, bool>,
        out: &mut Vec<Node<'a>>,
    ) {
        for &t in level {
            let k = format!("{}/{}", t.list, t.uid);
            if !t.uid.is_empty() && path.contains(&k) {
                continue;
            }
            if hide_done && is_done(t) && !open_below(&k, kids, &mut HashSet::new(), memo) {
                continue;
            }
            let ch: Vec<&'a TaskRecord> =
                if t.uid.is_empty() { Vec::new() } else { kids.get(&k).cloned().unwrap_or_default() };
            out.push(Node {
                task: t,
                depth,
                children: ch.len() as u32,
                open_children: ch.iter().filter(|c| !is_done(c)).count() as u32,
            });
            let mut ch = ch;
            ch.sort_by(|a, b| compare(a, b, sort, clock));
            let mut below = path.clone();
            below.insert(k);
            walk(&ch, depth + 1, &below, kids, sort, hide_done, clock, memo, out);
        }
    }
    out
}

/// A list's sections: the list's own order, then any a task names that
/// the list does not have yet.
pub fn sections_of(list: &[String], tasks: &[&TaskRecord]) -> Vec<String> {
    let mut out = list.to_vec();
    for t in tasks {
        if !t.section.is_empty() && !out.contains(&t.section) {
            out.push(t.section.clone());
        }
    }
    out
}

/// The headings a view's rows go under: Today has Overdue and the rest
/// (headed only when something is overdue), Upcoming a day each (Overdue
/// first), a list its sections (tasks in none first, unheaded; every
/// section shown, empty ones too, so tasks can be added and moved into
/// them), the others one plain group. Each top-level row goes to its
/// group with its subtasks.
pub fn groups<'a>(view: View, rows: Vec<Node<'a>>, sections: &[String], clock: &Clock) -> Vec<Group<'a>> {
    let today = clock.today();
    match view {
        View::Today | View::Upcoming => {
            let day_of = |t: &TaskRecord| clock.due(t).map(|d| d.day).unwrap_or(today);
            let key = |t: &TaskRecord| {
                let d = day_of(t);
                if d < today {
                    GroupKind::Overdue
                } else if view == View::Today {
                    GroupKind::Day(today)
                } else {
                    GroupKind::Day(d)
                }
            };
            let mut out = gather(rows, key, vec![GroupKind::Overdue, GroupKind::Day(today)]);
            out.retain(|g| !g.rows.is_empty());
            if view == View::Today && !out.iter().any(|g| g.kind == GroupKind::Overdue) {
                for g in &mut out {
                    g.kind = GroupKind::Plain;
                }
            }
            out
        }
        View::List(_) => {
            let mut order = vec![GroupKind::Plain];
            order.extend(sections.iter().map(|s| GroupKind::Section(s.clone())));
            let key = |t: &TaskRecord| {
                if t.section.is_empty() { GroupKind::Plain } else { GroupKind::Section(t.section.clone()) }
            };
            let mut out = gather(rows, key, order);
            out.retain(|g| g.kind != GroupKind::Plain || !g.rows.is_empty());
            out
        }
        View::All | View::Important => {
            if rows.is_empty() {
                Vec::new()
            } else {
                vec![Group { kind: GroupKind::Plain, rows }]
            }
        }
    }
}

/// Puts rows under headings: each top-level row goes to the group `key`
/// names, its subtasks with it. Groups come in `order` (others after, in
/// the order met).
fn gather<'a>(rows: Vec<Node<'a>>, key: impl Fn(&TaskRecord) -> GroupKind, order: Vec<GroupKind>) -> Vec<Group<'a>> {
    let mut out: Vec<Group<'a>> = order.into_iter().map(|kind| Group { kind, rows: Vec::new() }).collect();
    let mut cur = 0;
    for n in rows {
        if n.depth == 0 {
            let k = key(n.task);
            cur = match out.iter().position(|g| g.kind == k) {
                Some(i) => i,
                None => {
                    out.push(Group { kind: k, rows: Vec::new() });
                    out.len() - 1
                }
            };
        }
        if let Some(g) = out.get_mut(cur) {
            g.rows.push(n);
        }
    }
    out
}

/// How many open tasks each view and list holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    /// Today (with what is overdue).
    pub today: u32,
    /// Upcoming.
    pub upcoming: u32,
    /// Important.
    pub important: u32,
    /// All tasks.
    pub all: u32,
    /// Finished today, of the lists not hidden: with `today`, how far the
    /// day has come.
    pub done_today: u32,
    /// Each list's, by id.
    pub lists: HashMap<i64, u32>,
}

/// The counts of open tasks, and of those finished today.
pub fn counts(tasks: &[TaskRecord], lists: &[TaskListRow], clock: &Clock) -> Counts {
    let visible = visible(lists);
    let mut c = Counts::default();
    let finished_today =
        |t: &TaskRecord| dates::due_of(&t.completed, clock.offset_min).is_some_and(|d| d.day == clock.today());
    c.done_today = tasks
        .iter()
        .filter(|t| t.status == "COMPLETED" && visible.contains(&t.list) && finished_today(t))
        .count() as u32;
    for t in tasks.iter().filter(|t| !is_done(t)) {
        *c.lists.entry(t.list).or_default() += 1;
        let n = |v: View| u32::from(in_view(t, v, &visible, clock));
        c.today += n(View::Today);
        c.upcoming += n(View::Upcoming);
        c.important += n(View::Important);
        c.all += n(View::All);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(uid: &str, summary: &str) -> TaskRecord {
        TaskRecord {
            id: format!("1/{uid}.ics"),
            list: 1,
            srv_list: 1,
            uri: format!("{uid}.ics"),
            uid: uid.into(),
            summary: summary.into(),
            status: "NEEDS-ACTION".into(),
            ..TaskRecord::default()
        }
    }

    fn clock() -> Clock {
        // 2026-12-03 12:00 UTC.
        Clock { now_ms: 20_790 * 86_400_000 + 43_200_000, offset_min: 0 }
    }

    fn names(rows: &[Node<'_>]) -> Vec<(String, u32)> {
        rows.iter().map(|n| (n.task.summary.clone(), n.depth)).collect()
    }

    #[test]
    fn subtasks_follow_their_parent_in_order() {
        let mut a = task("a", "Pack");
        a.order = Some(2048);
        let mut b = task("b", "Book");
        b.order = Some(1024);
        let mut s1 = task("s1", "Socks");
        s1.parent = "a".into();
        s1.order = Some(2);
        let mut s2 = task("s2", "Shirts");
        s2.parent = "a".into();
        s2.order = Some(1);
        let all = [&a, &b, &s1, &s2];
        let rows = tree(&all, Sort::Manual, true, &clock());
        assert_eq!(names(&rows), [("Book".into(), 0), ("Pack".into(), 0), ("Shirts".into(), 1), ("Socks".into(), 1)]);
        assert_eq!((rows[1].children, rows[1].open_children), (2, 2));
    }

    #[test]
    fn done_tasks_hide_unless_something_below_is_open() {
        let mut p = task("p", "Parent");
        p.status = "COMPLETED".into();
        let mut c = task("c", "Child");
        c.parent = "p".into();
        let mut d = task("d", "Done");
        d.status = "COMPLETED".into();
        let all = [&p, &c, &d];
        assert_eq!(names(&tree(&all, Sort::Title, true, &clock())), [("Parent".into(), 0), ("Child".into(), 1)]);
        assert_eq!(tree(&all, Sort::Title, false, &clock()).len(), 3);
    }

    #[test]
    fn a_cycle_of_parents_does_not_hang() {
        let mut a = task("a", "A");
        a.parent = "b".into();
        let mut b = task("b", "B");
        b.parent = "a".into();
        // Neither is a root: both are left out (as the web leaves them)
        // rather than looping.
        assert!(tree(&[&a, &b], Sort::Title, false, &clock()).is_empty());
    }

    #[test]
    fn today_heads_overdue_and_upcoming_goes_by_day() {
        let mut late = task("l", "Late");
        late.due = "2026-12-01".into();
        let mut now = task("n", "Now");
        now.due = "2026-12-03T15:00:00Z".into();
        let mut later = task("x", "Later");
        later.due = "2026-12-05".into();
        let none = task("o", "Whenever");
        let lists = [TaskListRow {
            id: 1,
            name: "Inbox".into(),
            color: String::new(),
            owner: String::new(),
            owned: true,
            writable: true,
            hidden: false,
            sections: vec![],
        }];
        let vis = visible(&lists);
        let c = clock();
        let all = [&late, &now, &later, &none];
        let today: Vec<&TaskRecord> = all.iter().copied().filter(|t| in_view(t, View::Today, &vis, &c)).collect();
        let g = groups(View::Today, tree(&today, Sort::Due, true, &c), &[], &c);
        assert_eq!(g.iter().map(|g| g.kind.clone()).collect::<Vec<_>>(), [GroupKind::Overdue, GroupKind::Day(20_790)]);
        let up: Vec<&TaskRecord> = all.iter().copied().filter(|t| in_view(t, View::Upcoming, &vis, &c)).collect();
        let g = groups(View::Upcoming, tree(&up, Sort::Due, true, &c), &[], &c);
        assert_eq!(
            g.iter().map(|g| g.kind.clone()).collect::<Vec<_>>(),
            [GroupKind::Overdue, GroupKind::Day(20_790), GroupKind::Day(20_792)]
        );
        // Nothing overdue: Today is one plain group.
        let g = groups(View::Today, tree(&[&now], Sort::Due, true, &c), &[], &c);
        assert_eq!(g[0].kind, GroupKind::Plain);
        // Finished today, and the day before: only the first is the day's.
        let done = |uid: &str, at: &str| TaskRecord {
            status: "COMPLETED".into(),
            completed: at.into(),
            ..task(uid, "Finished")
        };
        let all = [late, now, later, none, done("d", "2026-12-03T08:00:00Z"), done("e", "2026-12-02T23:59:00Z")];
        let counts = counts(&all, &lists, &c);
        assert_eq!((counts.today, counts.upcoming, counts.all, counts.done_today), (2, 3, 4, 1));
    }

    #[test]
    fn a_list_shows_its_sections_even_empty() {
        let a = task("a", "Loose");
        let mut b = task("b", "Milk");
        b.section = "Shop".into();
        let mut c = task("c", "Call");
        c.section = "Phone".into();
        let all = [&a, &b, &c];
        let secs = sections_of(&["Shop".into(), "Later".into()], &all);
        assert_eq!(secs, ["Shop", "Later", "Phone"]);
        let g = groups(View::List(1), tree(&all, Sort::Manual, true, &clock()), &secs, &clock());
        let kinds: Vec<GroupKind> = g.iter().map(|g| g.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                GroupKind::Plain,
                GroupKind::Section("Shop".into()),
                GroupKind::Section("Later".into()),
                GroupKind::Section("Phone".into())
            ]
        );
        assert!(g[2].rows.is_empty());
    }
}
