//! What the user can ask of a download, and what becomes of it.

use std::time::{Duration, Instant};

use ledge_core::downloads::{Download, DownloadId};
use ledge_net::{Order, TransferState};

/// How long a source may take to answer, and how long a row tells that it failed.
const PATIENCE: Duration = Duration::from_secs(10);

/// A download as the panel shows it.
#[derive(Debug, Clone)]
pub struct Row {
    pub download: Download,
    /// What the source can do with it now.
    pub offers: &'static [Order],
    /// The last order, until the download obeys.
    pub errand: Option<Errand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Errand {
    pub order: Order,
    pub stage: Stage,
    since: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Sent,
    /// The source agreed, and its next list will show it.
    Accepted,
    Refused,
    NoAnswer,
}

impl Row {
    /// Returns whether the order may leave: the source can do it, and is not already doing it.
    pub fn start(&mut self, order: Order, now: Instant) -> bool {
        let is_busy = self.errand.is_some_and(|errand| {
            errand.order == order && matches!(errand.stage, Stage::Sent | Stage::Accepted)
        });
        if is_busy || !self.offers.contains(&order) {
            return false;
        }
        self.errand = Some(Errand {
            order,
            stage: Stage::Sent,
            since: now,
        });
        true
    }

    /// Takes the answer to an order, unless the user has given another one since.
    pub fn answer(&mut self, order: Order, stage: Stage, now: Instant) {
        if let Some(errand) = self.errand.as_mut().filter(|errand| errand.order == order) {
            errand.stage = stage;
            errand.since = now;
        }
    }

    /// Forgets an order that the download obeyed, or whose outcome was shown long enough.
    pub fn settle(&mut self, now: Instant) {
        self.errand = self
            .errand
            .filter(|errand| self.offers.contains(&errand.order))
            .and_then(|errand| errand.after(now));
    }
}

impl Errand {
    fn after(self, now: Instant) -> Option<Self> {
        if now.duration_since(self.since) < PATIENCE {
            return Some(self);
        }
        (self.stage == Stage::Sent).then_some(Self {
            stage: Stage::NoAnswer,
            since: now,
            ..self
        })
    }
}

/// The orders that change a download in this state. A download that ended has none.
pub const fn offers_in(state: TransferState) -> &'static [Order] {
    match state {
        TransferState::Downloading | TransferState::Queued => &[Order::Pause, Order::Cancel],
        TransferState::Paused => &[Order::Resume, Order::Cancel],
        TransferState::Completed | TransferState::Failed => &[],
    }
}

/// The download that the user may cancel with a second click.
#[derive(Debug, Default)]
pub struct Question(Option<DownloadId>);

impl Question {
    pub fn ask(&mut self, id: DownloadId) {
        self.0 = Some(id);
    }

    pub fn is_about(&self, id: &DownloadId) -> bool {
        self.0.as_ref() == Some(id)
    }

    /// Returns whether there was a question to close.
    pub fn close(&mut self) -> bool {
        self.0.take().is_some()
    }

    /// Closes the question. A cancellation passes only when the question was about this download.
    pub fn allows(&mut self, id: &DownloadId, order: Order) -> bool {
        let is_confirmed = self.is_about(id);
        self.close();
        order != Order::Cancel || is_confirmed
    }
}

#[cfg(test)]
mod tests {
    use ledge_core::downloads::ByteCount;

    use super::*;

    fn row(now: Instant) -> Row {
        let id = DownloadId("a".to_owned());
        Row {
            download: Download::new(id, "file".to_owned(), None, ByteCount(1), now),
            offers: offers_in(TransferState::Downloading),
            errand: None,
        }
    }

    fn stage(row: &Row) -> Option<Stage> {
        row.errand.map(|errand| errand.stage)
    }

    #[test]
    fn an_order_leaves_once_and_only_when_it_is_offered() {
        let now = Instant::now();
        let mut row = row(now);
        assert!(!row.start(Order::Resume, now));
        assert!(row.start(Order::Pause, now));
        assert!(!row.start(Order::Pause, now));
        // A download that does not pause can still be cancelled.
        assert!(row.start(Order::Cancel, now));
        row.answer(Order::Pause, Stage::Refused, now);
        assert_eq!(stage(&row), Some(Stage::Sent));
        row.answer(Order::Cancel, Stage::Refused, now);
        assert!(row.start(Order::Cancel, now));
    }

    #[test]
    fn silence_becomes_an_error_that_leaves_in_turn() {
        let start = Instant::now();
        let mut row = row(start);
        row.start(Order::Pause, start);
        row.settle(start + PATIENCE / 2);
        assert_eq!(stage(&row), Some(Stage::Sent));
        row.settle(start + PATIENCE);
        assert_eq!(stage(&row), Some(Stage::NoAnswer));
        row.settle(start + 2 * PATIENCE);
        assert_eq!(stage(&row), None);
    }

    #[test]
    fn an_order_is_over_when_the_download_obeys() {
        let now = Instant::now();
        let mut row = row(now);
        row.start(Order::Pause, now);
        row.answer(Order::Pause, Stage::Accepted, now);
        row.settle(now);
        assert_eq!(stage(&row), Some(Stage::Accepted));
        row.offers = offers_in(TransferState::Paused);
        row.settle(now);
        assert_eq!(stage(&row), None);
    }

    #[test]
    fn a_cancellation_needs_a_question_about_the_same_download() {
        let [first, second] = ["a", "b"].map(|id| DownloadId(id.to_owned()));
        let mut question = Question::default();
        assert!(!question.allows(&first, Order::Cancel));
        question.ask(first.clone());
        assert!(!question.allows(&second, Order::Cancel));
        assert!(!question.allows(&first, Order::Cancel));
        question.ask(first.clone());
        assert!(question.allows(&first, Order::Cancel));
        assert!(question.allows(&first, Order::Pause));
    }
}
