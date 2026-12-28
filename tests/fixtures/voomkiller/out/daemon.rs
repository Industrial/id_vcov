// The oomkiller as an id_effect program: one check (`tick`) over the
// capabilities in `ports.vlt`, repeated on a fixed Schedule. Nothing here
// touches the machine, so every path is tested with fakes on virtual time.
// The decisions are `policy.vlt`'s, and the real capabilities are `live.vlt`'s.

use std::time::Duration;

use id_effect::{Effect, Need, Schedule, fail, need, succeed};

use crate::policy::{Line, ProcessInfo, Reading, Tick, journal, pick_victim, threshold_exceeded};

use crate::ports::{DaemonEnv, DaemonError, Kill, Log, Memory, Owner, Processes};

// `do` over Effect: one class and one instance, which `candidates`, `tick`,
// `step` and `fail_loudly` use. The chains over `Need<..>` bind a different
// type than the Effect they return, so they stay `.flat_map`.

// Seconds between memory checks. A check only refreshes memory totals (one
// read of /proc/meminfo); the process table is walked only past the threshold.
// At 5 seconds a parallel link or a large backtest could take a 61 GiB host
// from 80% to exhaustion between two checks.
pub const INTERVAL_SECS: u64 = 1;

fn reading() -> Effect<Reading, DaemonError, DaemonEnv> {
    let memory: Need<Memory> = need();
    memory.flat_map(|m| m.inner.read().widen().any_env())
}

// SIGKILL the victim. A refused kill is an outcome to report, not a failure
// of the check.
fn kill_victim(r: Reading, victim: ProcessInfo) -> Effect<Tick, DaemonError, DaemonEnv> {
    let killer: Need<Kill> = need();
    let pid = victim.pid;
    let kept = victim.clone();
    killer.flat_map(move |k| k
        .inner
        .kill(pid)
        .map(move |_| Tick::Killed(r, victim))
        .catch(move |e| succeed(Tick::KillFailed(r, kept, e.reason)))
        .any_env())
}

fn act(r: Reading, victim: Option<ProcessInfo>) -> Effect<Tick, DaemonError, DaemonEnv> {
    match victim {
        None => succeed(Tick::NoVictim(r)),
        Some(p) => kill_victim(r, p),
    }
}

// Past the threshold: walk the process table and act on the largest process
// the owner has.
fn reap(r: Reading) -> Effect<Tick, DaemonError, DaemonEnv> {
    let owner: Need<Owner> = need();
    owner.flat_map(move |o| candidates(o.uid, r))
}

fn candidates(uid: u32, r: Reading) -> Effect<Tick, DaemonError, DaemonEnv> {
    let table: Need<Processes> = need();
    let listed = table.flat_map(|t| t.inner.snapshot().widen().any_env());
    listed.flat_map(move |ps| act(r, pick_victim(ps, uid)))
}

// One check. It fails only when the reading is unusable, which ends the daemon.
pub fn tick() -> Effect<Tick, DaemonError, DaemonEnv> {
    reading().flat_map(move |r| match threshold_exceeded(r.used, r.total) {
        Err(e) => fail(DaemonError::MemoryUnreadable(e)),
        Ok(exceeded) => {
            if exceeded {
                reap(r)
            } else {
                succeed(Tick::Idle)
            }
        }
    })
}

fn write(lines: Vec<Line>) -> Effect<(), DaemonError, DaemonEnv> {
    let log: Need<Log> = need();
    log.flat_map(move |l| l.inner.write(lines).widen().any_env())
}

// One check, journalled.
pub fn step() -> Effect<Tick, DaemonError, DaemonEnv> {
    tick().flat_map(move |t| write(journal(&t)).flat_map(move |_| succeed(t)))
}

// `step`, repeated on `schedule` until a check fails.
pub fn run_on<Out: Send + 'static>(schedule: Schedule<Out, Tick>) -> Effect<Out, DaemonError, DaemonEnv> {
    Effect::repeat(crate::daemon::step, schedule)
}

// Journal the reason before failing, as the daemon always has.
fn fail_loudly(e: DaemonError) -> Effect<u64, DaemonError, DaemonEnv> {
    let line = Line::Warn(e.to_string());
    write([line].to_vec()).flat_map(move |_| fail(e))
}

// The daemon: a check every INTERVAL_SECS, forever, until one fails.
pub fn daemon() -> Effect<u64, DaemonError, DaemonEnv> {
    run_on(Schedule::spaced(Duration::from_secs(INTERVAL_SECS))).catch(fail_loudly)
}

// Fakes: values behind the same traits, recording what they were asked to do.

#[cfg(test)]
use std::sync::{Arc, Mutex, PoisonError};

#[cfg(test)]
use id_effect::Never;

#[cfg(test)]
use id_effect::{Exit, assert_exit_success, expect_exit_failure, run_test, sync};

#[cfg(test)]
use crate::ports::{Journal, KillError, Killer, MemoryProbe, ProcessTable, env};

#[cfg(test)]
struct FixedMemory {
    reading: Reading,
}

#[cfg(test)]
impl MemoryProbe for FixedMemory {
    fn read(&self) -> Effect<Reading, Never> {
        succeed(self.reading)
    }
}

#[cfg(test)]
struct FixedTable {
    processes: Vec<ProcessInfo>,
}

#[cfg(test)]
impl ProcessTable for FixedTable {
    fn snapshot(&self) -> Effect<Vec<ProcessInfo>, Never> {
        succeed(self.processes.clone())
    }
}

#[cfg(test)]
struct RecordingKiller {
    killed: Arc<Mutex<Vec<u32>>>,
    refuse: bool,
}

#[cfg(test)]
impl Killer for RecordingKiller {
    fn kill(&self, pid: u32) -> Effect<(), KillError> {
        let killed = Arc::clone(&self.killed);
        let refuse = self.refuse;
        if refuse {
            fail(KillError {
                reason: "denied".to_string(),
            })
        } else {
            sync(move || killed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(pid))
        }
    }
}

#[cfg(test)]
struct RecordingJournal {
    lines: Arc<Mutex<Vec<Line>>>,
}

#[cfg(test)]
impl Journal for RecordingJournal {
    fn write(&self, lines: Vec<Line>) -> Effect<(), Never> {
        let kept = Arc::clone(&self.lines);
        sync(move || kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(lines))
    }
}

#[cfg(test)]
struct Fakes {
    env: DaemonEnv,
    killed: Arc<Mutex<Vec<u32>>>,
    lines: Arc<Mutex<Vec<Line>>>,
}

#[cfg(test)]
fn fakes(r: Reading, processes: Vec<ProcessInfo>, refuse: bool) -> Fakes {
    let killed = Arc::new(Mutex::new(Vec::new()));
    let lines = Arc::new(Mutex::new(Vec::new()));
    let memory = Memory {
        inner: Arc::new(FixedMemory { reading: r }),
    };
    let table = Processes {
        inner: Arc::new(FixedTable { processes }),
    };
    let killer = Kill {
        inner: Arc::new(RecordingKiller {
            killed: Arc::clone(&killed),
            refuse,
        }),
    };
    let log = Log {
        inner: Arc::new(RecordingJournal {
            lines: Arc::clone(&lines),
        }),
    };
    Fakes {
        env: env(memory, table, killer, log, Owner { uid: 1000 }),
        killed,
        lines,
    }
}

#[cfg(test)]
fn killed_of(f: &Fakes) -> Vec<u32> {
    f.killed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

#[cfg(test)]
fn lines_of(f: &Fakes) -> Vec<Line> {
    f.lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

#[cfg(test)]
fn proc(pid: u32, uid: u32, memory: u64) -> ProcessInfo {
    ProcessInfo {
        pid,
        uid,
        memory,
        name: "p".to_string(),
        cmdline: String::new(),
    }
}

#[cfg(test)]
fn crowd() -> Vec<ProcessInfo> {
    [proc(1, 0, 9000), proc(2, 1000, 300), proc(3, 1000, 20), proc(4, 1001, 8000)].to_vec()
}

#[cfg(test)]
fn full() -> Reading {
    Reading {
        used: 95,
        total: 100,
    }
}

#[cfg(test)]
mod __vlt_tests {
    use super::*;

    #[test]
    fn below_the_threshold_nothing_is_walked_or_killed() {
        let f = fakes(Reading {
            used: 50,
            total: 100,
        }, crowd(), false);
        let exit = run_test(tick().provide_all(f.env.clone()));
        assert_exit_success(&exit, &Tick::Idle);
        assert_eq!(killed_of(&f), Vec::new());
    }

    #[test]
    fn past_the_threshold_the_user_s_largest_process_is_killed() {
        let f = fakes(full(), crowd(), false);
        let exit = run_test(tick().provide_all(f.env.clone()));
        assert_exit_success(&exit, &Tick::Killed(full(), proc(2, 1000, 300)));
        assert_eq!(killed_of(&f), [2].to_vec());
    }

    #[test]
    fn a_refused_kill_is_an_outcome_not_a_failure() {
        let f = fakes(full(), crowd(), true);
        let exit = run_test(tick().provide_all(f.env.clone()));
        assert_exit_success(&exit, &Tick::KillFailed(full(), proc(2, 1000, 300), "denied".to_string()));
    }

    #[test]
    fn with_no_owned_process_there_is_no_victim() {
        let f = fakes(full(), [proc(1, 0, 9000)].to_vec(), false);
        let exit = run_test(tick().provide_all(f.env.clone()));
        assert_exit_success(&exit, &Tick::NoVictim(full()));
        assert_eq!(killed_of(&f), Vec::new());
    }

    #[test]
    fn a_zero_total_fails_the_check() {
        let f = fakes(Reading { used: 0, total: 0 }, crowd(), false);
        let e = expect_exit_failure(run_test(tick().provide_all(f.env.clone())));
        assert!(matches!(e, DaemonError::MemoryUnreadable(_)));
    }

    #[test]
    fn a_step_journals_what_the_check_did() {
        let f = fakes(full(), crowd(), false);
        let exit = run_test(step().provide_all(f.env.clone()));
        assert_exit_success(&exit, &Tick::Killed(full(), proc(2, 1000, 300)));
        assert_eq!(lines_of(&f), journal(&Tick::Killed(full(), proc(2, 1000, 300))));
    }

    #[test]
    fn the_schedule_repeats_the_check_on_virtual_time() {
        let f = fakes(full(), crowd(), false);
        let schedule = Schedule::spaced(Duration::from_secs(INTERVAL_SECS)).intersect(Schedule::recurs(2));
        let exit = run_test(run_on(schedule).provide_all(f.env.clone()));
        assert!(matches!(exit, Exit::Success(_)));
        assert_eq!(killed_of(&f), [2, 2, 2].to_vec());
    }

    #[test]
    fn the_daemon_stops_journalled_at_the_first_unusable_reading() {
        let f = fakes(Reading { used: 0, total: 0 }, crowd(), false);
        let e = expect_exit_failure(run_test(daemon().provide_all(f.env.clone())));
        assert!(matches!(e, DaemonError::MemoryUnreadable(_)));
        assert_eq!(lines_of(&f), [Line::Warn("Failed to read memory: Total memory is 0, cannot calculate usage percentage".to_string())].to_vec());
    }
}
