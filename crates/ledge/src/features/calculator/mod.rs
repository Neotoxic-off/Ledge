//! The calculator and its tape.

mod view;

use std::{cell::RefCell, path::Path};

use ledge_core::{
    calculator::{CalcError, Number, Tape, TapeEntry},
    store::{load_json, save_json},
};
use ledge_win::shell::Waker;

use super::document::Document;
pub use view::CalculatorView;

const TAPE_FILE: &str = "calculator.json";

pub struct Calculator {
    tape: RefCell<Tape>,
    document: Document<Tape>,
}

impl Calculator {
    pub fn open(folder: &Path, waker: Waker) -> Self {
        let path = folder.join(TAPE_FILE);
        let (tape, document) = Document::open(&path, waker, (load_json, save_json));
        Self {
            tape: RefCell::new(tape),
            document,
        }
    }

    /// Computes a line and keeps it on the tape.
    fn compute(&self, line: &str) -> Result<Number, CalcError> {
        let result = self.tape.borrow_mut().push(line)?;
        self.document.save(self.tape.borrow().clone());
        Ok(result)
    }

    /// The result of a line that is still being typed.
    fn preview(&self, line: &str) -> Option<Number> {
        self.tape.borrow().clone().push(line).ok()
    }

    /// A past calculation, 0 being the last one.
    fn entry(&self, age: usize) -> Option<TapeEntry> {
        self.tape.borrow().entries().rev().nth(age).cloned()
    }
}
