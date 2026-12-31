//! What the PC works on: the busiest programs, read only while their panel is open.

#[cfg(test)]
mod pictures;
mod programs;
pub mod view;

use std::{
    cell::{Cell, Ref, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::Receiver,
    time::Duration,
};

use ledge_core::text::{CharLimit, sanitize};
use ledge_win::{
    desktop::{self, WindowsTool},
    load::{self, ProcessorTimes},
    programs::{self as running, description, has_icon, is_part_of_windows},
    shell::Waker,
};

pub use programs::Program;
use programs::{Times, busiest, group, keep_busiest};
pub use view::{ActivityView, Load};

use super::{devices::Devices, meters::Meters};
use crate::worker::{Reporter, Wake, Worker, wait};

/// How many programs the panel lists.
pub const LISTED: usize = 6;
const PERIOD: Duration = Duration::from_secs(1);
/// A share needs two readings: the second one comes soon after the panel opens.
const FIRST_PERIOD: Duration = Duration::from_millis(250);
const NAME_LIMIT: CharLimit = CharLimit(80);

/// A part of the PC that can be busy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Processor,
    Memory,
}

/// What the thread found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Findings {
    /// The busiest ones, in no order. Empty before the first reading.
    pub programs: Vec<Program>,
    pub processes: usize,
}

enum Request {
    Watch,
    Rest,
    End(PathBuf),
    OpenTool(WindowsTool),
}

enum Update {
    Found(Findings),
    /// Windows did not end this program.
    Refused(PathBuf),
}

pub struct Activity {
    pub meters: Meters,
    pub devices: Rc<Devices>,
    worker: Worker<Request, Update>,
    /// The panels that show the programs. One opens before the one it replaces is gone.
    watchers: Cell<usize>,
    findings: RefCell<Findings>,
    refused: RefCell<Option<PathBuf>>,
    /// Counts what the thread reported, so that the panel knows when to draw again.
    revision: Cell<u64>,
}

impl Activity {
    pub fn start(waker: Waker) -> Self {
        Self {
            meters: Meters::default(),
            devices: Rc::new(Devices::start(waker)),
            worker: Worker::start("activity", waker, work),
            watchers: Cell::default(),
            findings: RefCell::default(),
            refused: RefCell::default(),
            revision: Cell::default(),
        }
    }

    pub fn poll(&self) {
        self.devices.poll();
        for update in self.worker.updates() {
            match update {
                Update::Found(findings) => *self.findings.borrow_mut() = findings,
                Update::Refused(program) => *self.refused.borrow_mut() = Some(program),
            }
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    pub fn findings(&self) -> Ref<'_, Findings> {
        self.findings.borrow()
    }

    /// The program that could not be ended, until the next try.
    pub fn refused(&self) -> Option<PathBuf> {
        self.refused.borrow().clone()
    }

    pub const fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// Reads the programs again and again.
    pub fn watch(&self) {
        self.watchers.set(self.watchers.get() + 1);
        self.worker.request(Request::Watch);
    }

    /// A panel closed. The reading stops with the last one.
    pub fn rest(&self) {
        self.watchers.set(self.watchers.get().saturating_sub(1));
        if self.watchers.get() > 0 {
            return;
        }
        self.worker.request(Request::Rest);
        self.findings.take();
        self.refused.take();
    }

    pub fn end(&self, program: PathBuf) {
        self.refused.take();
        self.worker.request(Request::End(program));
    }

    pub fn open_tool(&self, tool: WindowsTool) {
        self.worker.request(Request::OpenTool(tool));
    }
}

fn work(requests: &Receiver<Request>, reporter: &Reporter<Update>) {
    let mut reader = Reader::default();
    let mut period = None;
    loop {
        match wait(requests, period) {
            Wake::Request(Request::Watch) => {
                reader = Reader::default();
                period = Some(FIRST_PERIOD);
            }
            Wake::Request(Request::Rest) => {
                period = None;
                continue;
            }
            Wake::Request(Request::End(program)) => {
                if !end(program, reporter) {
                    return;
                }
            }
            Wake::Request(Request::OpenTool(tool)) => {
                if let Err(error) = desktop::open_tool(tool) {
                    eprintln!("ledge: cannot open the Task Manager: {error}");
                }
                continue;
            }
            Wake::Timeout => period = Some(PERIOD),
            Wake::Closed => return,
        }
        match reader.read() {
            Ok(findings) => {
                if !reporter.report(Update::Found(findings)) {
                    return;
                }
            }
            Err(error) => eprintln!("ledge: cannot list the programs: {error}"),
        }
    }
}

/// Returns false when nobody listens any more.
fn end(program: PathBuf, reporter: &Reporter<Update>) -> bool {
    match running::end(&program) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("ledge: cannot end a program: {error}");
            reporter.report(Update::Refused(program))
        }
    }
}

/// What must be known from one reading to the next.
#[derive(Default)]
struct Reader {
    times: Times,
    clock: Option<ProcessorTimes>,
    /// What each program says of itself, which does not change.
    known: HashMap<PathBuf, Description>,
}

impl Reader {
    fn read(&mut self) -> ledge_win::Result<Findings> {
        let processes = running::running()?;
        let clock = load::processor_times()?;
        let elapsed = self.clock.map_or(0, |earlier| clock.since(earlier).1);
        let grouped = group(&processes, &self.times, elapsed);
        self.times = Times::of(&processes);
        self.clock = Some(clock);
        let mut programs = keep_busiest(grouped, LISTED);
        for program in &mut programs {
            let known = self.known.entry(program.path.clone());
            let told = known.or_insert_with(|| describe(&program.path));
            program.name.clone_from(&told.name);
            program.can_end = told.can_end;
            program.has_icon = told.has_icon;
        }
        Ok(Findings {
            programs,
            processes: processes.len(),
        })
    }
}

struct Description {
    name: String,
    can_end: bool,
    has_icon: bool,
}

fn describe(program: &Path) -> Description {
    let stem = || {
        let stem = program.file_stem().unwrap_or(program.as_os_str());
        stem.to_string_lossy().into_owned()
    };
    let name = description(program).unwrap_or_else(stem);
    let is_ledge = std::env::current_exe().is_ok_and(|own| own == program);
    let can_end = !is_ledge && !is_part_of_windows(program);
    Description {
        name: sanitize(&name, NAME_LIMIT),
        can_end,
        has_icon: has_icon(program),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_reading_names_the_busiest_programs() -> ledge_win::Result<()> {
        let mut reader = Reader::default();
        reader.read()?;
        let findings = reader.read()?;
        assert!(findings.processes >= findings.programs.len());
        assert!(!findings.programs.is_empty() && findings.programs.len() <= 2 * LISTED);
        assert!(findings.programs.iter().all(|one| !one.name.is_empty()));
        Ok(())
    }

    #[test]
    fn ledge_cannot_be_ended_from_its_own_panel() -> std::io::Result<()> {
        assert!(!describe(&std::env::current_exe()?).can_end);
        let tool = describe(Path::new(r"D:\none\tool.exe"));
        assert_eq!(
            (tool.name.as_str(), tool.can_end, tool.has_icon),
            ("tool", true, false)
        );
        Ok(())
    }
}
