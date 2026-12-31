//! Asks for the application that the user registered with Discord.

use ledge_net::{Secret, discord::ClientId};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Calls, view::CallAction};
use crate::ui::{Gesture, Rows, Slot, TextField, Ui};

const HELP: f32 = 92.0;
const CAPTION: f32 = 18.0;
const FIELD: f32 = 40.0;
const MESSAGE: f32 = 20.0;
const GAP: f32 = 8.0;
pub const HEIGHT: f32 = HELP + 2.0 * (CAPTION + FIELD) + MESSAGE + 2.0 * FIELD + 8.0 * GAP;

pub struct SetupPage {
    application: TextField,
    secret: TextField,
    message: &'static str,
}

impl SetupPage {
    pub fn new(calls: &Calls) -> Self {
        let settings = calls.settings.get();
        Self {
            application: TextField::new(settings.application.as_deref().unwrap_or_default()),
            secret: TextField::masked(),
            message: "",
        }
    }

    pub fn draw(&mut self, ui: &mut Ui<'_, '_, CallAction>, area: Rect) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        let help = "Ledge controls the call through your own Discord application. Create one, add http://localhost as a redirect in its OAuth2 page, then copy its id and its secret here. Windows keeps the secret.";
        ui.paragraph(help, rows.row(HELP))?;
        ui.note("Application id", rows.row(CAPTION), Align::Left)?;
        let application = Slot {
            area: rows.row(FIELD),
            name: "Application id",
            action: CallAction::EditApplication,
        };
        ui.field(application, &mut self.application, "Digits only")?;
        ui.note("Client secret", rows.row(CAPTION), Align::Left)?;
        let secret = Slot {
            area: rows.row(FIELD),
            name: "Client secret",
            action: CallAction::EditSecret,
        };
        ui.field(secret, &mut self.secret, "From the OAuth2 page")?;
        ui.note(self.message, rows.row(MESSAGE), Align::Left)?;
        let page = [("Open the Discord page", CallAction::OpenDeveloperPage)];
        ui.buttons(rows.row(FIELD), &page)?;
        ui.main_button(Slot {
            area: rows.row(FIELD),
            name: "Save",
            action: CallAction::SaveApplication,
        })
    }

    pub fn edit(&mut self, action: CallAction, gesture: Gesture) -> bool {
        match action {
            CallAction::EditApplication => self.application.apply(gesture),
            CallAction::EditSecret => self.secret.apply(gesture),
            _ => false,
        }
    }

    /// Returns true when the application was saved.
    pub fn save(&mut self, calls: &Calls) -> bool {
        let Ok(client) = ClientId::parse(self.application.text().trim()) else {
            self.message = "The application id is a long number.";
            return false;
        };
        let secret = self.secret.text().trim();
        if secret.is_empty() {
            self.message = "The secret is missing.";
            return false;
        }
        if let Err(error) = calls.set_application(&client, &Secret::new(secret)) {
            eprintln!("ledge: cannot keep the secret: {error}");
            self.message = "Windows could not keep the secret.";
            return false;
        }
        true
    }
}
