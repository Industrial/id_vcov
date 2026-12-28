// The real capabilities: sysinfo for memory and the process table, /proc for
// ownership, kill(1) for the kill, and stdout/stderr for the journal. Plus the
// program edge: one layer that builds them, and `run_main`, which owns the exit
// code (0 success, 1 typed failure, 101 defect, 130 interrupted).
//
// This is the only file that touches the machine. Its tests run against the
// real machine; every decision is tested against fakes in `daemon.vlt`.

use std::os::unix::fs::MetadataExt;

use std::process::ExitCode;

use std::sync::{Arc, Mutex, PoisonError};

#[cfg(test)]
use id_effect::Exit;

use id_effect::{Effect, HNil, Layer, Never, fail, succeed, suspend, sync};

use id_effect_cli::{RunMainConfig, run_main};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::daemon::daemon;

use crate::policy::{Line, ProcessInfo, Reading};

use crate::ports::{DaemonEnv, DaemonError, Journal, Kill, KillError, Killer, Log, Memory, MemoryProbe, Owner, ProcessTable, Processes, env};

// The uid owning /proc/<pid>, or None once the process is gone or unreadable.
fn proc_uid(pid: u32) -> Option<u32> {
    std::fs::metadata(format!("/proc/{pid}"))
        .ok()
        .map(|m| m.uid())
}

// The daemon's own uid: the user whose processes it may kill.
fn current_uid() -> Result<u32, DaemonError> {
    std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .map_err(|e| DaemonError::OwnerUnknown(e.to_string()))
}

fn cmdline_of(process: &sysinfo::Process) -> String {
    let parts: Vec<String> = process
        .cmd()
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    parts.join(" ")
}

// Every process sysinfo last saw whose owner /proc can still name.
fn listed(system: &System) -> Vec<ProcessInfo> {
    let mut out: Vec<ProcessInfo> = Vec::new();
    for entry in system.processes() {
        let n = entry.0.as_u32();
        let process = entry.1;
        if let Some(uid) = proc_uid(n) {
            let name = process.name().to_string_lossy().into_owned();
            out.push(ProcessInfo {
                pid: n,
                uid,
                memory: process.memory(),
                name,
                cmdline: cmdline_of(process),
            });
        }
    }
    out
}

// One sysinfo System, shared by the memory probe and the process table:
// building it scans the whole machine, so it is built once.
struct LiveMemory {
    system: Arc<Mutex<System>>,
}

impl MemoryProbe for LiveMemory {
    fn read(&self) -> Effect<Reading, Never> {
        let system = Arc::clone(&self.system);
        sync(move || measured(&system))
    }
}

fn measured(system: &Mutex<System>) -> Reading {
    let mut locked = system.lock().unwrap_or_else(PoisonError::into_inner);
    locked.refresh_memory();
    Reading {
        used: locked.used_memory(),
        total: locked.total_memory(),
    }
}

struct LiveTable {
    system: Arc<Mutex<System>>,
}

impl ProcessTable for LiveTable {
    fn snapshot(&self) -> Effect<Vec<ProcessInfo>, Never> {
        let system = Arc::clone(&self.system);
        sync(move || refreshed(&system))
    }
}

// Every process refreshed, and the dead ones dropped. Said explicitly because
// sysinfo 0.33's refresh_all keeps dead processes in the table. The refresh
// names what the log needs: memory, and the command line (read once per
// process). A plain refresh_processes leaves the command line empty, so every
// kill was logged as `cmdline=(no cmdline)` (#2).
fn refreshed(system: &Mutex<System>) -> Vec<ProcessInfo> {
    let mut locked = system.lock().unwrap_or_else(PoisonError::into_inner);
    let kind = ProcessRefreshKind::nothing()
        .with_memory()
        .with_cmd(UpdateKind::OnlyIfNotSet);
    let _updated = locked.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    listed(&locked)
}

// The unit value, for `succeed UNIT`: a literal `()` argument reads as a
// zero-argument call.
const UNIT: () = ();

// SIGKILL through kill(1), as the daemon always has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct LiveKiller;

impl Killer for LiveKiller {
    fn kill(&self, pid: u32) -> Effect<(), KillError> {
        suspend(move || killed(pid))
    }
}

fn killed(pid: u32) -> Effect<(), KillError> {
    let output = std::process::Command::new("kill")
        .arg("-9")
        .arg(pid.to_string())
        .output();
    match output {
        Err(e) => fail(KillError {
            reason: format!("Failed to execute kill command: {e}"),
        }),
        Ok(out) => {
            if out.status.success() {
                succeed(UNIT)
            } else {
                fail(KillError {
                    reason: String::from_utf8_lossy(&out.stderr).into_owned(),
                })
            }
        }
    }
}

// stdout for Info and stderr for Warn: systemd sends both to the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct StdJournal;

impl Journal for StdJournal {
    fn write(&self, lines: Vec<Line>) -> Effect<(), Never> {
        sync(move || emit(lines))
    }
}

fn emit(lines: Vec<Line>) {
    for line in lines {
        match line {
            Line::Info(s) => println!("{s}"),
            Line::Warn(s) => eprintln!("{s}"),
        };
    }
}

// The live environment. It fails only when the daemon cannot tell whose
// processes it may kill.
fn live_env() -> Effect<DaemonEnv, DaemonError> {
    suspend(|| built(current_uid()))
}

fn built(uid: Result<u32, DaemonError>) -> Effect<DaemonEnv, DaemonError> {
    match uid {
        Err(e) => fail(e),
        Ok(uid) => {
            let system = Arc::new(Mutex::new(System::new_all()));
            let memory = Memory {
                inner: Arc::new(LiveMemory {
                    system: Arc::clone(&system),
                }),
            };
            let table = Processes {
                inner: Arc::new(LiveTable { system }),
            };
            let killer = Kill {
                inner: Arc::new(LiveKiller),
            };
            let log = Log {
                inner: Arc::new(StdJournal),
            };
            succeed(env(memory, table, killer, log, Owner { uid }))
        }
    }
}

pub fn layer() -> Layer<DaemonEnv, DaemonError> {
    Layer::effect(crate::live::live_env)
}

// The program: the daemon on the live environment, run by run_main.
pub fn start() -> ExitCode {
    run_main(daemon().provide_layer(layer()), HNil, RunMainConfig::minimal())
}

#[cfg(test)]
mod __vlt_tests {
    use super::*;

    #[test]
    fn this_process_belongs_to_this_daemon_s_uid() {
        assert_eq!(proc_uid(std::process::id()), current_uid().ok());
    }

    #[test]
    fn a_pid_that_does_not_exist_has_no_owner() {
        assert_eq!(proc_uid(999999999), None);
    }

    #[test]
    fn the_live_memory_probe_reads_a_total() {
        let system = Arc::new(Mutex::new(System::new_all()));
        let exit = (LiveMemory { system }).read().block_on();
        let total_read = match exit {
            Exit::Success(r) => r.total > 0,
            _ => false,
        };
        assert!(total_read);
    }

    #[test]
    fn the_live_process_table_sees_this_process() {
        let system = Arc::new(Mutex::new(System::new_all()));
        let me = std::process::id();
        let exit = (LiveTable { system }).snapshot().block_on();
        let saw_me = match exit {
            Exit::Success(ps) => ps.iter().any(|p| p.pid == me),
            _ => false,
        };
        assert!(saw_me);
    }

    #[test]
    fn killing_a_pid_that_does_not_exist_fails() {
        let exit = LiveKiller.kill(999999999).block_on();
        assert!(matches!(exit, id_effect::Exit::Failure(_)));
    }
}
