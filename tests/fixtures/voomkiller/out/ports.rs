// The oomkiller's capabilities: every way it touches the machine, as a trait
// whose methods return an Effect, behind a newtype that is the capability's
// identity in the environment. `live.vlt` holds the real implementations;
// the tests in `daemon.vlt` provide fakes through the same traits.

use std::sync::Arc;

use id_effect::{Effect, HCons, HNil, Never, caps};

use crate::policy::{Line, ProcessInfo, Reading};

// The daemon's one failure boundary. Both variants have the same caller
// response, which is to stop with exit 1; they stay apart because they tell
// the operator different things.
//
// A plain enum with a hand-written Display rather than an `errors` block,
// whose generated Display names its fields `_0`, which trips
// clippy::just_underscores_and_digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DaemonError {
    MemoryUnreadable(String),
    OwnerUnknown(String),
}
#[allow(unused_imports)]
use DaemonError::*;

impl std::fmt::Display for DaemonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DaemonError::MemoryUnreadable(reason) => write!(f, "Failed to read memory: {reason}"),
            DaemonError::OwnerUnknown(reason) => {
                write!(f, "Failed to get current process metadata: {reason}")
            }
        }
    }
}

// Used and total memory. Reading is infallible; whether a reading is usable
// is `policy.vlt`'s decision.
pub trait MemoryProbe {
    fn read(&self) -> Effect<Reading, Never>;
}

// Every process the table can name an owner for. Expensive, so the daemon asks
// only once memory is past the threshold.
pub trait ProcessTable {
    fn snapshot(&self) -> Effect<Vec<ProcessInfo>, Never>;
}

// Why a kill failed: kill(1)'s stderr, or why it could not run. A failed kill
// is reported and the daemon carries on, so this is the whole error.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct KillError {
    pub reason: String,
}

// SIGKILL one pid.
pub trait Killer {
    fn kill(&self, __vlt_a1: u32) -> Effect<(), KillError>;
}

// Where the daemon's lines go: stdout and stderr, which systemd sends to the journal.
pub trait Journal {
    fn write(&self, __vlt_a1: Vec<Line>) -> Effect<(), Never>;
}

#[derive(Clone)]
#[repr(transparent)]
pub struct Memory {
    pub inner: Arc<dyn MemoryProbe + Send + Sync>,
}

#[derive(Clone)]
#[repr(transparent)]
pub struct Processes {
    pub inner: Arc<dyn ProcessTable + Send + Sync>,
}

#[derive(Clone)]
#[repr(transparent)]
pub struct Kill {
    pub inner: Arc<dyn Killer + Send + Sync>,
}

#[derive(Clone)]
#[repr(transparent)]
pub struct Log {
    pub inner: Arc<dyn Journal + Send + Sync>,
}

// Whose processes may die: the uid the daemon runs as. A plain value, read
// once when the environment is built.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub struct Owner {
    pub uid: u32,
}

pub type DaemonEnv = caps!(Memory, Processes, Kill, Log, Owner);

pub fn env(memory: Memory, processes: Processes, kill: Kill, log: Log, owner: Owner) -> DaemonEnv {
    HCons(Arc::new(memory), HCons(Arc::new(processes), HCons(Arc::new(kill), HCons(Arc::new(log), HCons(Arc::new(owner), HNil)))))
}
