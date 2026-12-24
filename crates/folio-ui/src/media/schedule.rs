//! Work for the window that is done on other threads: what is needed now goes first, no more
//! than a few at once; the results are kept while there is room. Everything here has a limit
//! ([`Limits`]). It knows nothing of what is made: a key says what for, a variant how (a width, a
//! palette, a version of a file).

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// A piece of work for another thread.
pub type Job = Box<dyn FnOnce() + Send>;

/// Who runs the work: threads ([`Threads`]), or a test that lets each job go when it wants.
pub trait Jobs: Send + Sync {
    /// Runs `job` later or elsewhere, never before it returns.
    fn start(&self, job: Job);
}

/// A thread for each job; there are never more of them than [`Limits::running`].
pub struct Threads;

impl Jobs for Threads {
    fn start(&self, job: Job) {
        // With no thread to have the job is dropped, and that is its answer.
        let _ = std::thread::Builder::new()
            .name("folio-media".into())
            .stack_size(8 << 20)
            .spawn(job);
    }
}

/// How much is done and kept at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Jobs at one time.
    pub running: usize,
    /// Jobs that wait. What does not fit is asked for again when something is done.
    pub queued: usize,
    /// Results kept, and their bytes.
    pub kept: usize,
    pub bytes: usize,
}

/// A result, as much as the schedule asks about it.
pub trait Made: Send + 'static {
    /// The memory it takes.
    fn bytes(&self) -> usize;
    /// The result of a job that broke.
    fn broken() -> Self;
    /// It shows the same as `old`: the page need not be drawn again for it.
    fn same(&self, old: &Self) -> bool;
}

pub type Work<T> = Box<dyn FnOnce() -> T + Send>;

struct Running<K, V> {
    key: K,
    variant: V,
    number: u64,
    /// Another variant was needed since: what it makes is for nobody.
    stale: bool,
}

/// The answer of a job, also of one that broke or that no thread took.
struct Answer<T: Made> {
    send: Sender<(u64, T)>,
    wake: Arc<dyn Fn() + Send + Sync>,
    number: u64,
    made: Option<T>,
}

impl<T: Made> Drop for Answer<T> {
    fn drop(&mut self) {
        // The window may be closed by now.
        let _ = self
            .send
            .send((self.number, self.made.take().unwrap_or_else(T::broken)));
        (self.wake)();
    }
}

struct Kept<V, T> {
    variant: V,
    made: Arc<T>,
    /// The number of the job that made it; a later one that made the same changes only the variant.
    number: u64,
    /// False from the time it was kept because nobody needed it any more until the next
    /// [`Schedule::show`]: a page that moves must not change.
    seen: bool,
    /// The turn that needed it last.
    used: u64,
}

pub struct Schedule<K, V, T> {
    limits: Limits,
    jobs: Arc<dyn Jobs>,
    queue: VecDeque<(K, V, Work<T>)>,
    running: Vec<Running<K, V>>,
    kept: HashMap<K, Kept<V, T>>,
    /// Done and needed, not shown yet ([`Schedule::show`]).
    done: Vec<(K, V, Arc<T>, u64)>,
    /// Needed now, and in which variant.
    wanted: HashMap<K, V>,
    /// Made and too much for the limit: not made again while it is needed all the time.
    dropped: HashSet<K>,
    turn: u64,
    number: u64,
    send: Sender<(u64, T)>,
    results: Receiver<(u64, T)>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl<K: Clone + Eq + Hash, V: Clone + PartialEq, T: Made> Schedule<K, V, T> {
    pub fn new(limits: Limits, jobs: Arc<dyn Jobs>) -> Self {
        let (send, results) = channel();
        Schedule {
            limits,
            jobs,
            queue: VecDeque::new(),
            running: Vec::new(),
            kept: HashMap::new(),
            done: Vec::new(),
            wanted: HashMap::new(),
            dropped: HashSet::new(),
            turn: 0,
            number: 0,
            send,
            results,
            wake: Arc::new(|| {}),
        }
    }

    /// `wake` is called on the job's thread when it is done.
    pub fn wake_with(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.wake = wake;
    }

    /// Runs the jobs from now on with `jobs`.
    pub fn run_with(&mut self, jobs: Arc<dyn Jobs>) {
        self.jobs = jobs;
    }

    /// What is needed now, the most needed first. What waits and is not in it is dropped; what is
    /// there already in this variant is not made again.
    pub fn need(&mut self, needs: Vec<(K, V)>, work: impl Fn(&K, &V) -> Work<T>) {
        self.turn += 1;
        self.queue.clear();
        self.wanted = needs.iter().cloned().collect();
        self.dropped.retain(|k| self.wanted.contains_key(k));
        // Of a key that is not needed now the last variant that was counts.
        for r in &mut self.running {
            r.stale = self.wanted.get(&r.key).map_or(r.stale, |v| *v != r.variant);
        }
        let wanted = &self.wanted;
        self.done.retain(|(k, v, ..)| wanted.get(k).is_none_or(|w| w == v));
        self.put_by();
        let room = self.limits.queued + self.limits.running.saturating_sub(self.running.len());
        for (key, variant) in needs {
            if let Some(k) = self.kept.get_mut(&key) {
                k.used = self.turn;
                if k.variant == variant {
                    continue;
                }
            }
            let same = |k: &K, v: &V| *k == key && *v == variant;
            let made = self.running.iter().any(|r| same(&r.key, &r.variant))
                || self.done.iter().any(|(k, v, ..)| same(k, v))
                || self.queue.iter().any(|(k, v, _)| same(k, v))
                || self.dropped.contains(&key);
            if !made && self.queue.len() < room {
                let work = work(&key, &variant);
                self.queue.push_back((key, variant, work));
            }
        }
        self.pump();
    }

    fn pump(&mut self) {
        // While the page moves nothing is shown: what waits for that has the same limit.
        let full = self.waiting_bytes() >= self.limits.bytes;
        while !full
            && self.running.len() < self.limits.running
            && let Some((key, variant, work)) = self.queue.pop_front()
        {
            self.number += 1;
            let number = self.number;
            self.running.push(Running {
                key,
                variant,
                number,
                stale: false,
            });
            let mut answer = Answer {
                send: self.send.clone(),
                wake: self.wake.clone(),
                number,
                made: None,
            };
            self.jobs.start(Box::new(move || {
                answer.made = catch_unwind(AssertUnwindSafe(work)).ok();
                drop(answer);
            }));
        }
    }

    /// Takes the results that came and starts the next jobs. A result of another variant than the
    /// one needed last goes away, in whatever order they come. True when any came.
    pub fn take(&mut self) -> bool {
        let mut any = false;
        while let Ok((number, made)) = self.results.try_recv() {
            any = true;
            let Some(at) = self.running.iter().position(|r| r.number == number) else {
                continue;
            };
            let r = self.running.remove(at);
            if r.stale {
                continue;
            }
            match self.kept.get_mut(&r.key).filter(|k| made.same(&k.made)) {
                Some(k) => k.variant = r.variant,
                None => self.done.push((r.key, r.variant, Arc::new(made), r.number)),
            }
        }
        self.put_by();
        self.pump();
        any
    }

    /// Keeps what is done and no longer needed, so that a long scroll gathers no more than the
    /// limits.
    fn put_by(&mut self) {
        let done = std::mem::take(&mut self.done);
        let (needed, rest): (Vec<_>, Vec<_>) = done.into_iter().partition(|(k, ..)| self.wanted.contains_key(k));
        self.done = needed;
        rest.into_iter().for_each(|r| self.keep(r, false));
        self.trim();
    }

    fn keep(&mut self, (key, variant, made, number): (K, V, Arc<T>, u64), seen: bool) {
        let used = self.turn;
        self.kept.insert(
            key,
            Kept {
                variant,
                made,
                number,
                seen,
                used,
            },
        );
    }

    /// Something waits for [`Schedule::show`].
    pub fn ready(&self) -> bool {
        !self.done.is_empty() || self.kept.values().any(|k| !k.seen)
    }

    /// Makes the results taken so far the ones [`Schedule::get`] gives. True when there were any.
    pub fn show(&mut self) -> bool {
        let done = std::mem::take(&mut self.done);
        let mut any = !done.is_empty();
        done.into_iter().for_each(|d| self.keep(d, true));
        for k in self.kept.values_mut().filter(|k| !k.seen) {
            (k.seen, any) = (true, true);
        }
        self.trim();
        any
    }

    /// Drops the results used longest ago until the rest fits.
    fn trim(&mut self) {
        while self.kept.len() > self.limits.kept || self.bytes() > self.limits.bytes {
            let oldest = |(k, e): &(&K, &Kept<V, T>)| (self.wanted.contains_key(*k), e.used);
            let Some(key) = self.kept.iter().min_by_key(oldest).map(|(k, _)| k.clone()) else {
                return;
            };
            self.kept.remove(&key);
            if self.wanted.contains_key(&key) {
                self.dropped.insert(key);
            }
        }
    }

    /// The last result for `key`, maybe of another variant than is needed now.
    pub fn get(&self, key: &K) -> Option<(&V, &Arc<T>)> {
        let kept = self.kept.get(key).filter(|e| e.seen);
        kept.map(|e| (&e.variant, &e.made))
    }

    /// A number of the result [`Schedule::get`] gives: another result has another one.
    pub fn shown(&self, key: &K) -> Option<u64> {
        self.kept.get(key).filter(|e| e.seen).map(|e| e.number)
    }

    /// The last result for `key`, shown or not.
    pub fn latest(&self, key: &K) -> Option<Arc<T>> {
        let done = self.done.iter().find(|(k, ..)| k == key).map(|(_, _, m, _)| m);
        done.or_else(|| self.kept.get(key).map(|e| &e.made)).cloned()
    }

    /// The newest variant of `key` that `fits` and is being made, or is done and not shown yet.
    pub fn coming(&self, key: &K, fits: impl Fn(&V) -> bool) -> Option<&V> {
        let running = self.running.iter().rev().map(|r| (&r.key, &r.variant));
        let mut all = running.chain(self.done.iter().map(|(k, v, ..)| (k, v)));
        all.find(|(k, v)| *k == key && fits(v)).map(|(_, v)| v)
    }

    fn waiting_bytes(&self) -> usize {
        self.done.iter().map(|(_, _, m, _)| m.bytes()).sum()
    }

    pub fn bytes(&self) -> usize {
        self.kept.values().map(|e| e.made.bytes()).sum::<usize>() + self.waiting_bytes()
    }

    /// Jobs that run, jobs that wait, results kept.
    pub fn counts(&self) -> [usize; 3] {
        [self.running.len(), self.queue.len(), self.kept.len()]
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Jobs that wait until the test lets them go.
    #[derive(Default)]
    struct Held(Mutex<VecDeque<Job>>);

    impl Jobs for Held {
        fn start(&self, job: Job) {
            self.0.lock().unwrap().push_back(job);
        }
    }

    impl Held {
        fn len(&self) -> usize {
            self.0.lock().unwrap().len()
        }

        /// Lets job `i` of those that wait go.
        fn go(&self, i: usize) {
            let job = self.0.lock().unwrap().remove(i).unwrap();
            job();
        }
    }

    impl Made for &'static str {
        fn bytes(&self) -> usize {
            self.len()
        }

        fn broken() -> Self {
            "broken"
        }

        fn same(&self, old: &Self) -> bool {
            self == old
        }
    }

    const LIMITS: Limits = Limits {
        running: 2,
        queued: 3,
        kept: 3,
        bytes: 12,
    };

    type Small = Schedule<u32, u32, &'static str>;

    fn small() -> (Small, Arc<Held>) {
        let held = Arc::new(Held::default());
        (Schedule::new(LIMITS, held.clone()), held)
    }

    fn need(s: &mut Small, keys: &[(u32, u32)]) {
        s.need(keys.to_vec(), |_, v| {
            let made = ["zero", "one", "two", "long result"][*v as usize];
            Box::new(move || made)
        });
    }

    fn shown(s: &mut Small, key: u32) -> Option<&'static str> {
        s.take();
        s.show();
        s.get(&key).map(|(_, m)| **m)
    }

    #[test]
    fn no_more_than_the_limits_run_and_wait() {
        let (mut s, held) = small();
        need(&mut s, &(0..20).map(|k| (k, 1)).collect::<Vec<_>>());
        assert_eq!((s.counts(), held.len()), ([2, 3, 0], 2));
        held.go(0);
        s.take();
        assert_eq!((s.counts(), held.len()), ([2, 2, 0], 2), "the next one starts");
    }

    #[test]
    fn the_most_needed_starts_first_and_what_nobody_needs_is_dropped() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 0), (2, 0), (3, 0), (4, 0)]);
        need(&mut s, &[(9, 1), (4, 0)]);
        held.go(0);
        held.go(0);
        s.take();
        held.go(0);
        held.go(0);
        assert_eq!(shown(&mut s, 9), Some("one"));
        assert_eq!(shown(&mut s, 3), None, "it waited and is not needed any more");
        assert_eq!(held.len(), 0);
    }

    #[test]
    fn a_result_is_made_once_and_again_for_another_variant() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        need(&mut s, &[(1, 1)]);
        assert_eq!(held.len(), 1);
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("one"));
        need(&mut s, &[(1, 1)]);
        assert_eq!(held.len(), 0, "it is kept");
        need(&mut s, &[(1, 2)]);
        assert_eq!(held.len(), 1);
        assert_eq!(shown(&mut s, 1), Some("one"), "the old one shows until then");
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("two"));
    }

    #[test]
    fn a_result_that_came_after_a_newer_order_is_ignored() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        need(&mut s, &[(1, 2)]);
        held.go(1);
        assert_eq!(shown(&mut s, 1), Some("two"));
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("two"));
        // The old one comes first: it does not show for a moment either.
        need(&mut s, &[(1, 0)]);
        need(&mut s, &[(1, 1)]);
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("two"));
    }

    #[test]
    fn a_result_nobody_needs_any_more_never_covers_the_one_that_was_kept() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("one"));
        let number = s.shown(&1);
        need(&mut s, &[(1, 2)]);
        need(&mut s, &[(1, 1)]);
        held.go(0);
        assert!(s.take() && !s.ready());
        assert_eq!((shown(&mut s, 1), s.shown(&1)), (Some("one"), number));
        need(&mut s, &[(1, 1)]);
        assert_eq!(held.len(), 0, "the kept one is used");
    }

    #[rstest::rstest]
    #[case::the_old_order_first([0, 0])]
    #[case::the_new_order_first([1, 0])]
    fn the_variant_needed_last_shows_whichever_ends_first(#[case] order: [usize; 2]) {
        let (mut s, held) = small();
        for v in [1, 2, 1] {
            need(&mut s, &[(1, v)]);
        }
        assert_eq!(held.len(), 2, "the first job makes what is needed again");
        for i in order {
            held.go(i);
            assert_ne!(shown(&mut s, 1), Some("two"));
        }
        assert_eq!(shown(&mut s, 1), Some("one"));
    }

    #[test]
    fn an_earlier_job_that_is_needed_again_covers_a_later_one() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        need(&mut s, &[(1, 2)]);
        held.go(1);
        assert_eq!(shown(&mut s, 1), Some("two"));
        need(&mut s, &[(1, 1)]);
        assert_eq!(held.len(), 1, "it is still being made");
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("one"));
    }

    #[test]
    fn a_result_that_waits_to_be_shown_goes_when_another_variant_is_needed() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        held.go(0);
        shown(&mut s, 1);
        need(&mut s, &[(1, 2)]);
        held.go(0);
        s.take();
        need(&mut s, &[(1, 1)]);
        assert_eq!(shown(&mut s, 1), Some("one"));
    }

    #[test]
    fn what_is_not_needed_now_keeps_the_variant_needed_last() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 1)]);
        held.go(0);
        shown(&mut s, 1);
        need(&mut s, &[(1, 2)]);
        need(&mut s, &[(1, 1)]);
        need(&mut s, &[]);
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("one"));
        // And the one it was needed in last, when that was the newer one.
        need(&mut s, &[(1, 2)]);
        need(&mut s, &[]);
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("two"));
    }

    #[test]
    fn the_results_used_longest_ago_go_first() {
        let (mut s, held) = small();
        for k in 1..=4 {
            need(&mut s, &[(k, 1)]);
            held.go(0);
            shown(&mut s, k);
        }
        assert_eq!(s.get(&1), None);
        assert_eq!(s.counts(), [0, 0, 3]);
        need(&mut s, &[(2, 1), (5, 3)]);
        held.go(0);
        shown(&mut s, 5);
        assert!(s.bytes() <= LIMITS.bytes);
    }

    #[test]
    fn a_result_over_the_limit_is_not_made_again_and_again() {
        let (mut s, held) = small();
        need(&mut s, &[(1, 3), (2, 3)]);
        held.go(0);
        held.go(0);
        shown(&mut s, 1);
        assert!(s.bytes() <= LIMITS.bytes);
        need(&mut s, &[(1, 3), (2, 3)]);
        assert_eq!(held.len(), 0);
        need(&mut s, &[]);
        need(&mut s, &[(1, 3), (2, 3)]);
        assert_eq!(held.len(), 1, "it is tried when it is needed anew");
    }

    #[test]
    fn work_that_breaks_is_a_result_too() {
        let (mut s, held) = small();
        s.need(vec![(1, 0)], |_, _| Box::new(|| panic!("a test of a broken job")));
        held.go(0);
        assert_eq!(shown(&mut s, 1), Some("broken"));
    }
}
