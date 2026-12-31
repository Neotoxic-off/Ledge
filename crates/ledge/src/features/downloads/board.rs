//! Merges the lists that the sources send again and again into downloads with a history.

use std::time::Instant;

use ledge_core::downloads::{ByteCount, Download, DownloadId, State};
use ledge_net::{Order, Transfer, TransferId, TransferState, browser::OrderAnswer};

use super::orders::{Row, Stage, offers_in};

/// Finished downloads kept until the user clears them.
const MAX_FINISHED: usize = 50;

/// Who runs a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// One connection of a browser.
    Browser(u64),
    Steam,
    Torrents,
}

#[derive(Default)]
pub struct Board {
    entries: Vec<Entry>,
}

struct Entry {
    source: Source,
    /// The name of the download for its source.
    target: TransferId,
    row: Row,
}

impl Board {
    /// Takes the complete list of a source. What it no longer mentions is gone, except what
    /// ended while Ledge was looking.
    pub fn take(&mut self, source: Source, transfers: &[Transfer], now: Instant) {
        let ids: Vec<DownloadId> = transfers
            .iter()
            .map(|item| id_of(source, &item.id))
            .collect();
        self.entries.retain(|entry| {
            let download = &entry.row.download;
            entry.source != source || is_finished(download.state) || ids.contains(&download.id)
        });
        for (id, transfer) in ids.into_iter().zip(transfers) {
            self.update(source, id, transfer, now);
        }
        self.drop_oldest_finished();
        for entry in &mut self.entries {
            entry.row.settle(now);
        }
    }

    /// Marks an order as sent. Returns where it goes, or `None` when this download cannot do it.
    pub fn start(
        &mut self,
        id: &DownloadId,
        order: Order,
        now: Instant,
    ) -> Option<(Source, TransferId)> {
        let entry = self.find(id)?;
        entry
            .row
            .start(order, now)
            .then(|| (entry.source, entry.target.clone()))
    }

    pub fn answer(&mut self, id: &DownloadId, order: Order, stage: Stage, now: Instant) {
        if let Some(entry) = self.find(id) {
            entry.row.answer(order, stage, now);
        }
    }

    /// An answer can only be about a download of the browser that sends it.
    pub fn take_answer(&mut self, client: u64, answer: &OrderAnswer, now: Instant) {
        let id = id_of(Source::Browser(client), &answer.id);
        let stage = if answer.is_accepted {
            Stage::Accepted
        } else {
            Stage::Refused
        };
        self.answer(&id, answer.order, stage, now);
    }

    /// True while the outcome of an order is awaited or shown.
    pub fn has_errands(&self) -> bool {
        self.entries.iter().any(|entry| entry.row.errand.is_some())
    }

    pub fn clear_finished(&mut self) {
        self.entries
            .retain(|entry| !is_finished(entry.row.download.state));
    }

    pub fn rows(&self) -> Vec<Row> {
        self.entries.iter().map(|entry| entry.row.clone()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when a source that must be asked has something running.
    pub fn must_ask_often(&self) -> bool {
        self.entries.iter().any(|entry| {
            !matches!(entry.source, Source::Browser(_)) && entry.row.download.state == State::Active
        })
    }

    fn find(&mut self, id: &DownloadId) -> Option<&mut Entry> {
        let mut entries = self.entries.iter_mut();
        entries.find(|entry| entry.row.download.id == *id)
    }

    fn update(&mut self, source: Source, id: DownloadId, transfer: &Transfer, now: Instant) {
        let state = state_of(transfer.state);
        let received = ByteCount(transfer.received.0);
        let total = transfer.total.map(|total| ByteCount(total.0));
        let offers = match source {
            // Steam has no documented way to pause or cancel a download.
            Source::Steam => &[],
            Source::Browser(_) | Source::Torrents => offers_in(transfer.state),
        };
        if let Some(entry) = self.find(&id) {
            entry.row.offers = offers;
            let download = &mut entry.row.download;
            download.update(received, now);
            download.state = state;
            download.total = total;
        } else if !is_finished(state) || matches!(source, Source::Browser(_)) {
            // Torrent programs also list what ended long ago; a browser says it only once.
            let name = transfer.name.as_str().to_owned();
            let mut download = Download::new(id, name, total, received, now);
            download.state = state;
            self.entries.push(Entry {
                source,
                target: transfer.id.clone(),
                row: Row {
                    download,
                    offers,
                    errand: None,
                },
            });
        }
    }

    fn drop_oldest_finished(&mut self) {
        let is_done = |entry: &Entry| is_finished(entry.row.download.state);
        let finished = self.entries.iter().filter(|entry| is_done(entry)).count();
        let mut surplus = finished.saturating_sub(MAX_FINISHED);
        self.entries.retain(|entry| {
            let is_dropped = surplus > 0 && is_done(entry);
            surplus -= usize::from(is_dropped);
            !is_dropped
        });
    }
}

fn id_of(source: Source, target: &TransferId) -> DownloadId {
    let id = target.as_str();
    DownloadId(match source {
        Source::Browser(client) => format!("browser {client}/{id}"),
        Source::Steam => format!("steam/{id}"),
        Source::Torrents => format!("torrent/{id}"),
    })
}

const fn state_of(state: TransferState) -> State {
    match state {
        TransferState::Downloading => State::Active,
        TransferState::Queued => State::Queued,
        TransferState::Paused => State::Paused,
        TransferState::Completed => State::Done,
        TransferState::Failed => State::Failed,
    }
}

const fn is_finished(state: State) -> bool {
    matches!(state, State::Done | State::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transfer(id: &str, state: &str) -> serde_json::Result<Transfer> {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": "file.zip", "received": 5, "total": 10, "speed": 1, "state": state
        }))
    }

    #[test]
    fn a_download_that_ends_stays_until_it_is_cleared() -> serde_json::Result<()> {
        let mut board = Board::default();
        let now = Instant::now();
        board.take(Source::Torrents, &[transfer("a", "downloading")?], now);
        assert!(board.must_ask_often());
        board.take(Source::Torrents, &[transfer("a", "completed")?], now);
        assert!(!board.must_ask_often());
        board.take(Source::Torrents, &[], now);
        assert_eq!(board.rows().len(), 1);
        board.clear_finished();
        assert!(board.is_empty());
        Ok(())
    }

    #[test]
    fn an_order_goes_to_its_source_until_the_download_obeys() -> serde_json::Result<()> {
        let mut board = Board::default();
        let now = Instant::now();
        let source = Source::Browser(1);
        let running = transfer("7", "downloading")?;
        board.take(source, std::slice::from_ref(&running), now);
        let id = id_of(source, &running.id);
        let sent = board.start(&id, Order::Pause, now);
        assert_eq!(sent, Some((source, running.id.clone())));
        let answer = OrderAnswer {
            id: running.id,
            order: Order::Pause,
            is_accepted: false,
        };
        let stage = |current: &Board| current.rows()[0].errand.map(|errand| errand.stage);
        board.take_answer(2, &answer, now);
        assert_eq!(stage(&board), Some(Stage::Sent), "from another browser");
        board.take_answer(1, &answer, now);
        assert_eq!(stage(&board), Some(Stage::Refused));
        board.take(source, &[transfer("7", "paused")?], now);
        assert!(!board.has_errands());
        assert_eq!(board.rows()[0].offers, [Order::Resume, Order::Cancel]);
        Ok(())
    }

    #[test]
    fn steam_and_finished_downloads_take_no_order() -> serde_json::Result<()> {
        let mut board = Board::default();
        let now = Instant::now();
        board.take(Source::Steam, &[transfer("1", "downloading")?], now);
        board.take(Source::Browser(1), &[transfer("1", "completed")?], now);
        for row in board.rows() {
            assert_eq!(row.offers, []);
            assert_eq!(board.start(&row.download.id, Order::Cancel, now), None);
        }
        Ok(())
    }

    #[test]
    fn an_old_torrent_is_not_news() -> serde_json::Result<()> {
        let mut board = Board::default();
        board.take(
            Source::Torrents,
            &[transfer("a", "completed")?],
            Instant::now(),
        );
        assert!(board.is_empty());
        Ok(())
    }

    #[test]
    fn two_browsers_can_use_the_same_id() -> serde_json::Result<()> {
        let mut board = Board::default();
        let now = Instant::now();
        for client in [1, 2] {
            let running = [transfer("7", "downloading")?];
            board.take(Source::Browser(client), &running, now);
        }
        assert_eq!(board.rows().len(), 2);
        board.take(Source::Browser(1), &[], now);
        assert_eq!(board.rows().len(), 1);
        Ok(())
    }

    #[test]
    fn finished_downloads_have_a_limit() -> serde_json::Result<()> {
        let mut board = Board::default();
        for index in 0..MAX_FINISHED + 5 {
            let ended = [transfer(&index.to_string(), "completed")?];
            board.take(Source::Browser(1), &ended, Instant::now());
        }
        assert_eq!(board.rows().len(), MAX_FINISHED);
        Ok(())
    }
}
