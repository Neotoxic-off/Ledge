//! Which browsers and programs the downloads are read from.

use ledge_core::switch::Switch;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    credentials::{self, Credential},
    native_host::Browser,
};

use super::{
    Downloads, LoginChange, browsers,
    poller::Problem,
    settings::{Port, TorrentProgram, TorrentSource},
    torrent_login,
    view::{DownloadAction, GAP},
};
use crate::ui::{Gesture, Rows, Slot, TextField, TextRole, Ui};

const TITLE: f32 = 28.0;
const CAPTION: f32 = 20.0;
const HELP: f32 = 40.0;
const ROW: f32 = 40.0;
const LABEL: f32 = 110.0;
const PROGRAMS: [Option<TorrentProgram>; 3] = [
    None,
    Some(TorrentProgram::QBittorrent),
    Some(TorrentProgram::Transmission),
];

/// The torrent program is a form: nothing changes before it is saved.
pub struct SourcesPage {
    program: Option<TorrentProgram>,
    port: TextField,
    user: TextField,
    password: TextField,
    /// The user name of the stored login, empty without one.
    stored_user: String,
    message: Option<&'static str>,
}

impl SourcesPage {
    pub fn new(downloads: &Downloads) -> Self {
        let torrents = downloads.settings.get().torrents;
        let port = torrents.map(|source| source.port.0.to_string());
        let stored = credentials::read(&torrent_login()).ok().flatten();
        let stored_user = stored.map_or(String::new(), |login| login.user);
        Self {
            program: torrents.map(|source| source.program),
            port: TextField::new(&port.unwrap_or_default()),
            user: TextField::new(&stored_user),
            password: TextField::masked(),
            stored_user,
            message: None,
        }
    }

    pub fn height(&self) -> f32 {
        let fixed = [
            TITLE, CAPTION, ROW, ROW, ROW, HELP, ROW, CAPTION, ROW, HELP, ROW,
        ];
        let form = [ROW; 3];
        let fields: &[f32] = if self.program.is_some() { &form } else { &[] };
        fixed.iter().chain(fields).map(|height| height + GAP).sum()
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, DownloadAction>,
        area: Rect,
        downloads: &Downloads,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        ui.text("Sources", rows.row(TITLE), TextRole::BodyStrong)?;
        ui.note("Browsers", rows.row(CAPTION), Align::Left)?;
        let registered = downloads.state.borrow().browsers.clone();
        for browser in Browser::ALL {
            let slot = Slot {
                area: rows.row(ROW),
                name: browsers::name(browser),
                action: DownloadAction::ToggleBrowser(browser),
            };
            ui.toggle(slot, registered.contains(&browser))?;
        }
        let help =
            "A browser also needs the Ledge extension. It sends names and progress, only to Ledge.";
        ui.paragraph(help, rows.row(HELP))?;
        let steam = Slot {
            area: rows.row(ROW),
            name: "Steam",
            action: DownloadAction::ToggleSteam,
        };
        ui.toggle(steam, downloads.settings.get().steam.is_on())?;
        ui.note(
            "Torrent program on this computer",
            rows.row(CAPTION),
            Align::Left,
        )?;
        self.draw_programs(ui, rows.row(ROW))?;
        if self.program.is_some() {
            self.draw_form(ui, &mut rows)?;
        }
        let status = self.status(downloads);
        ui.canvas.alert(status);
        ui.paragraph(status, rows.row(HELP))?;
        draw_end(ui, rows.row(ROW))
    }

    fn draw_programs(&self, ui: &mut Ui<'_, '_, DownloadAction>, row: Rect) -> Result<()> {
        let width = row.width / 3.0;
        let mut left = row.x;
        for program in PROGRAMS {
            let slot = Slot {
                area: Rect::new(left, row.y, width, row.height),
                name: program.map_or("None", TorrentProgram::name),
                action: DownloadAction::Choose(program),
            };
            ui.segment(slot, program == self.program)?;
            left += width;
        }
        Ok(())
    }

    fn draw_form(&mut self, ui: &mut Ui<'_, '_, DownloadAction>, rows: &mut Rows) -> Result<()> {
        let fields = [
            (
                "Port",
                &mut self.port,
                DownloadAction::EditPort,
                "Port of its web interface",
            ),
            (
                "User name",
                &mut self.user,
                DownloadAction::EditUser,
                "Empty without a login",
            ),
            (
                "Password",
                &mut self.password,
                DownloadAction::EditPassword,
                "Empty to keep the stored one",
            ),
        ];
        for (name, field, action, hint) in fields {
            let row = rows.row(ROW);
            let label = Rect::new(row.x, row.y, LABEL, row.height);
            ui.text(name, label, TextRole::Label)?;
            let area = Rect::new(label.right(), row.y, row.width - LABEL, row.height);
            ui.field(Slot { area, name, action }, field, hint)?;
        }
        Ok(())
    }

    fn status(&self, downloads: &Downloads) -> &'static str {
        if let Some(message) = self.message {
            return message;
        }
        match downloads.state.borrow().problem {
            Some(Problem::NoAnswer(_)) => {
                "The torrent program does not answer. Start it and turn on its web interface."
            }
            Some(Problem::LoginRefused(_)) => {
                "The torrent program refused the user name or the password."
            }
            Some(Problem::NotUnderstood(_)) => "Another program answers on this port.",
            None => "",
        }
    }

    /// Returns true when the page must be drawn again.
    pub fn edit(&mut self, action: DownloadAction, gesture: Gesture) -> bool {
        match action {
            DownloadAction::EditPort => self.port.apply(gesture),
            DownloadAction::EditUser => self.user.apply(gesture),
            DownloadAction::EditPassword => self.password.apply(gesture),
            _ => false,
        }
    }

    pub fn choose(&mut self, action: DownloadAction, downloads: &Downloads) {
        match action {
            DownloadAction::ToggleBrowser(browser) => {
                let is_registered = downloads.state.borrow().browsers.contains(&browser);
                downloads.set_browser(browser, Switch::from(!is_registered));
            }
            DownloadAction::ToggleSteam => {
                let steam = downloads.settings.get().steam;
                downloads.set_steam(steam.toggled());
            }
            DownloadAction::Choose(program) => {
                self.program = program;
                let port = program.map(|program| program.usual_port().0.to_string());
                self.port = TextField::new(&port.unwrap_or_default());
            }
            _ => {}
        }
    }

    /// Returns true when the torrent program was saved.
    pub fn save(&mut self, downloads: &Downloads) -> bool {
        let source = match self.program {
            Some(program) => {
                let Ok(port) = self.port.text().trim().parse() else {
                    self.message = Some("The port is a number between 1 and 65535.");
                    return false;
                };
                Some(TorrentSource {
                    program,
                    port: Port(port),
                })
            }
            None => None,
        };
        let login = if source.is_some() {
            self.login()
        } else {
            LoginChange::Remove
        };
        match downloads.set_torrents(source, &login) {
            Ok(()) => true,
            Err(error) => {
                eprintln!("ledge: cannot keep the password: {error}");
                self.message = Some("Windows could not keep the password.");
                false
            }
        }
    }

    fn login(&self) -> LoginChange {
        let (user, password) = (self.user.text().trim(), self.password.text());
        if user.is_empty() {
            LoginChange::Remove
        } else if password.is_empty() && user == self.stored_user {
            LoginChange::Keep
        } else {
            LoginChange::Replace(Credential {
                user: user.to_owned(),
                secret: password.to_owned(),
            })
        }
    }
}

fn draw_end(ui: &mut Ui<'_, '_, DownloadAction>, row: Rect) -> Result<()> {
    let width = (row.width - GAP) / 2.0;
    ui.button(Slot {
        area: Rect::new(row.x, row.y, width, row.height),
        name: "Back",
        action: DownloadAction::ShowList,
    })?;
    ui.main_button(Slot {
        area: Rect::new(row.x + width + GAP, row.y, width, row.height),
        name: "Save",
        action: DownloadAction::SaveTorrents,
    })
}
