//! The programs that take the most from the PC, out of all the processes.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use ledge_win::{process::ProcessId, programs::ProcessUse};

use super::Part;

/// All the processes of one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    pub name: String,
    pub processes: usize,
    /// The part of the processors that it uses, in thousandths.
    pub share: u64,
    /// In bytes.
    pub memory: u64,
    /// False for a part of Windows, and for Ledge.
    pub can_end: bool,
    /// Without one, Windows shows the same empty window for every program.
    pub has_icon: bool,
}

impl Program {
    /// What it takes of a part of the PC.
    pub const fn load(&self, part: Part) -> u64 {
        match part {
            Part::Processor => self.share,
            Part::Memory => self.memory,
        }
    }
}

/// The processor time of each process when it was last read.
#[derive(Debug, Default)]
pub struct Times(HashMap<ProcessId, u64>);

impl Times {
    pub fn of(processes: &[ProcessUse]) -> Self {
        Self(processes.iter().map(|one| (one.id, one.time)).collect())
    }

    /// The time spent since then. A process that was not there counts from the next reading on.
    fn spent_by(&self, process: &ProcessUse) -> u64 {
        let before = self.0.get(&process.id);
        before.map_or(0, |&before| process.time.saturating_sub(before))
    }
}

/// Adds up the processes of each program. `elapsed` is the time of all the processors together.
pub fn group(processes: &[ProcessUse], earlier: &Times, elapsed: u64) -> Vec<Program> {
    let mut programs: HashMap<&Path, Program> = HashMap::new();
    let mut spent: HashMap<&Path, u64> = HashMap::new();
    for process in processes {
        let Some(path) = process.program.as_deref() else {
            continue;
        };
        let program = programs.entry(path).or_insert_with(|| Program {
            path: path.to_owned(),
            name: String::new(),
            processes: 0,
            share: 0,
            memory: 0,
            can_end: false,
            has_icon: false,
        });
        program.processes += 1;
        program.memory = program.memory.saturating_add(process.memory);
        *spent.entry(path).or_default() += earlier.spent_by(process);
    }
    for (path, time) in spent {
        if let Some(program) = programs.get_mut(path) {
            let share = time.saturating_mul(1000).checked_div(elapsed);
            program.share = share.unwrap_or(0).min(1000);
        }
    }
    programs.into_values().collect()
}

/// Keeps the programs that take the most of either part, `count` for each.
pub fn keep_busiest(programs: Vec<Program>, count: usize) -> Vec<Program> {
    let kept: HashSet<PathBuf> = [Part::Processor, Part::Memory]
        .into_iter()
        .flat_map(|part| busiest(&programs, part, count))
        .map(|program| program.path.clone())
        .collect();
    programs
        .into_iter()
        .filter(|program| kept.contains(&program.path))
        .collect()
}

/// The programs that take the most of a part, the first one above. Equal ones keep a fixed order.
pub fn busiest(programs: &[Program], part: Part, count: usize) -> Vec<&Program> {
    let mut sorted: Vec<&Program> = programs.iter().collect();
    sorted.sort_by(|first, second| {
        let by_load = second.load(part).cmp(&first.load(part));
        by_load.then_with(|| first.path.cmp(&second.path))
    });
    sorted.truncate(count);
    sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(id: u32, program: Option<&str>, (time, memory): (u64, u64)) -> ProcessUse {
        ProcessUse {
            id: ProcessId(id),
            program: program.map(PathBuf::from),
            time,
            memory,
        }
    }

    fn named(programs: &[&Program]) -> Vec<String> {
        let path = |one: &&Program| one.path.to_string_lossy().into_owned();
        programs.iter().map(path).collect()
    }

    #[test]
    fn the_processes_of_a_program_are_one_row() {
        let before = Times::of(&[
            process(1, Some("web"), (100, 0)),
            process(2, Some("web"), (50, 0)),
        ]);
        let now = [
            process(1, Some("web"), (200, 10)),
            process(2, Some("web"), (200, 20)),
            process(3, Some("web"), (900, 30)),
            process(4, None, (900, 900)),
        ];
        let programs = group(&now, &before, 1000);
        assert_eq!(programs.len(), 1);
        let web = &programs[0];
        // The third process has just come: what it did before is not counted.
        assert_eq!((web.processes, web.share, web.memory), (3, 250, 60));
    }

    #[test]
    fn a_first_reading_and_a_number_used_again_give_no_share() {
        let now = [process(1, Some("web"), (200, 10))];
        assert_eq!(group(&now, &Times::default(), 0)[0].share, 0);
        let other = Times::of(&[process(1, Some("old"), (900, 0))]);
        assert_eq!(group(&now, &other, 1000)[0].share, 0);
    }

    #[test]
    fn each_part_has_its_own_order() {
        let before = Times::of(&[
            process(1, Some("a"), (0, 0)),
            process(2, Some("b"), (0, 0)),
            process(3, Some("c"), (0, 0)),
        ]);
        let now = [
            process(1, Some("a"), (500, 1)),
            process(2, Some("b"), (100, 9)),
            process(3, Some("c"), (100, 5)),
        ];
        let programs = group(&now, &before, 1000);
        assert_eq!(
            named(&busiest(&programs, Part::Processor, 9)),
            ["a", "b", "c"]
        );
        assert_eq!(named(&busiest(&programs, Part::Memory, 2)), ["b", "c"]);
        let kept = keep_busiest(programs, 1);
        assert_eq!(named(&busiest(&kept, Part::Memory, 9)), ["b", "a"]);
    }
}
