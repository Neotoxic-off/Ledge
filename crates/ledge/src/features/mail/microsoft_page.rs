//! Connects a Microsoft mailbox: the user's own application first, then a code to type.

use ledge_net::microsoft::{ApplicationId, Prompt};
use ledge_win::{Result, canvas::Align};

use super::{
    Mail, MailState,
    account::{MailAccount, MailAddress, MailServer},
    connect_page::{draw_ends, status},
    sign_in::MicrosoftLink,
    view::MailAction,
};
use crate::ui::{Rows, Slot, TextField, TextRole, Ui};

const CAPTION: f32 = 18.0;
const STEP: f32 = 40.0;
const FIELD: f32 = 40.0;
const TEXT: f32 = 56.0;
const CODE: f32 = 48.0;

const STEPS: [&str; 5] = [
    "1. Create a free Azure account. Microsoft may ask for a card to check who you are.",
    "2. In App registrations, choose New registration, any name, and Personal accounts only.",
    "3. In Authentication, turn on Allow public client flows, then save.",
    "4. Copy the Application (client) ID of the Overview page here. It is not a secret.",
    "5. In Outlook.com, Settings, Mail, Forwarding and IMAP, turn on IMAP.",
];

pub struct MicrosoftPage {
    address: MailAddress,
    pub application: TextField,
    message: Option<&'static str>,
}

impl MicrosoftPage {
    pub fn new(address: MailAddress, mail: &Mail) -> Self {
        let settings = mail.settings.get();
        let state = mail.state.borrow();
        let begun = state.sign_in.as_ref();
        let application = begun
            .and_then(|sign_in| sign_in.account.server.application())
            .or_else(|| settings.application());
        Self {
            address,
            application: TextField::new(application.unwrap_or_default()),
            message: None,
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_, '_, MailAction>,
        rows: &mut Rows,
        state: &MailState,
    ) -> Result<()> {
        ui.note(self.address.as_str(), rows.row(CAPTION), Align::Left)?;
        let begun = state.sign_in.as_ref().filter(|_| state.sign_in_waits());
        let prompt = begun.and_then(|sign_in| sign_in.prompt.as_ref());
        match prompt {
            Some(prompt) => draw_prompt(ui, rows, prompt)?,
            None => self.draw_setup(ui, rows)?,
        }
        let checking = match prompt {
            Some(_) => "Waiting until you have signed in.",
            None => "Asking Microsoft for a code.",
        };
        let status = status(self.message, state.connection, checking);
        ui.canvas.alert(status);
        ui.paragraph(status, rows.row(TEXT))?;
        if prompt.is_some() {
            ui.button(Slot {
                area: rows.row(FIELD),
                name: "Cancel",
                action: MailAction::ShowInbox,
            })
        } else {
            draw_ends(ui, rows.row(FIELD), "Sign in")
        }
    }

    fn draw_setup(&mut self, ui: &mut Ui<'_, '_, MailAction>, rows: &mut Rows) -> Result<()> {
        for step in STEPS {
            ui.paragraph(step, rows.row(STEP))?;
        }
        let pages = [
            (
                "Azure account",
                MailAction::OpenMicrosoft(MicrosoftLink::Azure),
            ),
            (
                "App registrations",
                MailAction::OpenMicrosoft(MicrosoftLink::Registration),
            ),
        ];
        ui.buttons(rows.row(FIELD), &pages)?;
        ui.note("Application (client) ID", rows.row(CAPTION), Align::Left)?;
        let slot = Slot {
            area: rows.row(FIELD),
            name: "Application (client) ID",
            action: MailAction::EditApplication,
        };
        ui.field(
            slot,
            &mut self.application,
            "00000000-0000-0000-0000-000000000000",
        )
    }

    pub fn advance(&mut self, mail: &Mail) {
        let application = self.application.text().trim();
        if ApplicationId::parse(application).is_err() {
            self.message = Some("The application id has 32 digits and letters in five groups.");
            return;
        }
        self.message = None;
        mail.sign_in(MailAccount {
            address: self.address.clone(),
            server: MailServer::Outlook(application.to_owned()),
        });
    }
}

fn draw_prompt(ui: &mut Ui<'_, '_, MailAction>, rows: &mut Rows, prompt: &Prompt) -> Result<()> {
    let help = "Type this code in the Microsoft page, then sign in with the address above.";
    ui.paragraph(help, rows.row(TEXT))?;
    ui.text(prompt.code(), rows.row(CODE), TextRole::Figure)?;
    ui.main_button(Slot {
        area: rows.row(FIELD),
        name: "Copy the code and open the page",
        action: MailAction::OpenMicrosoft(MicrosoftLink::SignIn),
    })
}
