//! Connects a mailbox: the address first, then an app password or the sign-in of Microsoft.

use ledge_net::{Secret, imap::HostName};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    Connection, Mail, MailState,
    account::{Guess, MailAccount, MailAddress, MailServer},
    microsoft_page::MicrosoftPage,
    view::MailAction,
};
use crate::ui::{Gesture, Rows, Slot, TextField, TextRole, Ui};

const TITLE: f32 = 28.0;
const TEXT: f32 = 56.0;
const CAPTION: f32 = 18.0;
const FIELD: f32 = 40.0;
const GAP: f32 = 8.0;

pub struct ConnectPage {
    step: Step,
    address: TextField,
    host: TextField,
    password: TextField,
    message: Option<&'static str>,
}

enum Step {
    Address,
    /// `None` when the user has to name the server.
    Password(MailAddress, Option<MailServer>),
    Microsoft(MicrosoftPage),
}

impl ConnectPage {
    pub fn new() -> Self {
        Self {
            step: Step::Address,
            address: TextField::default(),
            host: TextField::default(),
            password: TextField::masked(),
            message: None,
        }
    }

    /// Starts at the sign-in of this Microsoft mailbox.
    pub fn microsoft(address: MailAddress, mail: &Mail) -> Self {
        Self {
            step: Step::Microsoft(MicrosoftPage::new(address, mail)),
            ..Self::new()
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, MailAction>,
        area: Rect,
        state: &MailState,
    ) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        ui.text("Connect a mailbox", rows.row(TITLE), TextRole::BodyStrong)?;
        let next = match &mut self.step {
            Step::Microsoft(page) => return page.draw(ui, &mut rows, state),
            Step::Address => {
                ui.note("Mail address", rows.row(CAPTION), Align::Left)?;
                let slot = field_slot(rows.row(FIELD), "Mail address", MailAction::EditAddress);
                ui.field(slot, &mut self.address, "name@example.com")?;
                "Continue"
            }
            Step::Password(address, server) => {
                ui.note(address.as_str(), rows.row(CAPTION), Align::Left)?;
                let page = server.as_ref().and_then(MailServer::password_page);
                if server.is_none() {
                    ui.note("Mail server", rows.row(CAPTION), Align::Left)?;
                    let slot = field_slot(rows.row(FIELD), "Mail server", MailAction::EditHost);
                    ui.field(slot, &mut self.host, "imap.example.com")?;
                }
                ui.note("App password", rows.row(CAPTION), Align::Left)?;
                let slot = field_slot(rows.row(FIELD), "App password", MailAction::EditPassword);
                ui.field(slot, &mut self.password, "Not your usual password")?;
                let help = "An app password works for one program and can be withdrawn alone. Windows keeps it in the Credential Manager.";
                ui.paragraph(help, rows.row(TEXT))?;
                if page.is_some() {
                    ui.button(Slot {
                        area: rows.row(FIELD),
                        name: "Create an app password",
                        action: MailAction::OpenPasswordPage,
                    })?;
                }
                "Connect"
            }
        };
        let status = status(self.message, state.connection, "Checking the mailbox.");
        ui.canvas.alert(status);
        ui.paragraph(status, rows.row(TEXT))?;
        draw_ends(ui, rows.row(FIELD), next)
    }

    /// Returns true when the page must be drawn again.
    pub fn edit(&mut self, action: MailAction, gesture: Gesture) -> bool {
        match action {
            MailAction::EditAddress => self.address.apply(gesture),
            MailAction::EditHost => self.host.apply(gesture),
            MailAction::EditPassword => self.password.apply(gesture),
            MailAction::EditApplication => match &mut self.step {
                Step::Microsoft(page) => page.application.apply(gesture),
                Step::Address | Step::Password(..) => false,
            },
            _ => false,
        }
    }

    pub fn advance(&mut self, mail: &Mail) {
        // A second sign-in would make the code on the screen useless.
        if mail.state.borrow().sign_in_waits() {
            return;
        }
        self.message = None;
        mail.set_connection(Connection::Idle);
        match &mut self.step {
            Step::Microsoft(page) => page.advance(mail),
            Step::Address => self.take_address(mail),
            Step::Password(address, server) => {
                match account(address, server.as_ref(), self.host.text()) {
                    Some(account) => {
                        let typed = self.password.text();
                        // Known providers show the password in groups separated by spaces.
                        let password = match server {
                            Some(_) => typed.split(' ').collect(),
                            None => typed.to_owned(),
                        };
                        mail.connect(account, Secret::new(password));
                    }
                    None => self.message = Some("The name of the server is not valid."),
                }
            }
        }
    }

    fn take_address(&mut self, mail: &Mail) {
        let Some(address) = MailAddress::parse(self.address.text()) else {
            self.message = Some("This is not a mail address.");
            return;
        };
        let server = match address.guess() {
            Guess::Known(server) => Some(server),
            Guess::Likely(host) => {
                self.host = TextField::new(&host);
                None
            }
            Guess::Microsoft => {
                self.step = Step::Microsoft(MicrosoftPage::new(address, mail));
                return;
            }
        };
        self.step = Step::Password(address, server);
    }

    pub fn password_page(&self) -> Option<&'static str> {
        match &self.step {
            Step::Password(_, server) => server.as_ref()?.password_page(),
            Step::Address | Step::Microsoft(_) => None,
        }
    }
}

/// `checking` says what Ledge is waiting for.
pub fn status(
    message: Option<&'static str>,
    connection: Connection,
    checking: &'static str,
) -> &'static str {
    match (message, connection) {
        (Some(message), _) => message,
        (None, Connection::Checking) => checking,
        (None, Connection::Failed(trouble)) => trouble.sentence(),
        (None, Connection::Idle | Connection::Done) => "",
    }
}

/// `name` is the one of the button that goes on.
pub fn draw_ends(ui: &mut Ui<'_, '_, MailAction>, row: Rect, name: &str) -> Result<()> {
    let width = (row.width - GAP) / 2.0;
    ui.button(Slot {
        area: Rect::new(row.x, row.y, width, row.height),
        name: "Cancel",
        action: MailAction::ShowInbox,
    })?;
    ui.main_button(Slot {
        area: Rect::new(row.x + width + GAP, row.y, width, row.height),
        name,
        action: MailAction::Continue,
    })
}

const fn field_slot(
    area: Rect,
    name: &'static str,
    action: MailAction,
) -> Slot<'static, MailAction> {
    Slot { area, name, action }
}

fn account(address: &MailAddress, server: Option<&MailServer>, host: &str) -> Option<MailAccount> {
    let server = if let Some(server) = server {
        server.clone()
    } else {
        let host = host.trim();
        HostName::parse(host).ok()?;
        MailServer::Other(host.to_owned())
    };
    Some(MailAccount {
        address: address.clone(),
        server,
    })
}
