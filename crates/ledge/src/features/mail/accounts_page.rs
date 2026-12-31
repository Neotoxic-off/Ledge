//! The mailboxes that are connected.

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{
    Mail,
    account::MailAccount,
    inbox::{Inbox, Trouble},
    view::MailAction,
};
use crate::ui::{Rows, Slot, TextRole, Ui};

const TITLE: f32 = 28.0;
const ROW: f32 = 44.0;
const REMOVE: f32 = 96.0;
const BUTTON: f32 = 40.0;
const TROUBLE: f32 = 40.0;
const GAP: f32 = 8.0;

pub fn draw(ui: &mut Ui<'_, '_, MailAction>, area: Rect, mail: &Mail) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    ui.text("Mailboxes", rows.row(TITLE), TextRole::BodyStrong)?;
    let settings = mail.settings.get();
    for (index, account) in settings.accounts.iter().enumerate() {
        draw_account(ui, rows.row(ROW), index, account)?;
    }
    ui.main_button(connect_slot(rows.row(BUTTON)))?;
    ui.button(Slot {
        area: rows.row(BUTTON),
        name: "Back",
        action: MailAction::ShowInbox,
    })
}

/// Tells which mailboxes do not answer, above their messages.
pub fn draw_troubles(
    ui: &mut Ui<'_, '_, MailAction>,
    rows: &mut Rows,
    inboxes: &[Inbox],
) -> Result<()> {
    for (index, inbox) in inboxes.iter().enumerate() {
        let Some(trouble) = inbox.trouble else {
            continue;
        };
        let address = inbox.address.as_str();
        let text = format!("{address}: {}", trouble.sentence());
        ui.paragraph(&text, rows.row(TROUBLE))?;
        if trouble == Trouble::SignInAgain {
            ui.button(Slot {
                area: rows.row(BUTTON),
                name: &format!("Sign in to {address}"),
                action: MailAction::SignInAgain(index),
            })?;
        }
    }
    Ok(())
}

pub const fn connect_slot(area: Rect) -> Slot<'static, MailAction> {
    Slot {
        area,
        name: "Connect a mailbox",
        action: MailAction::ShowConnect,
    }
}

fn draw_account(
    ui: &mut Ui<'_, '_, MailAction>,
    row: Rect,
    index: usize,
    account: &MailAccount,
) -> Result<()> {
    let address = account.address.as_str();
    let text = Rect::new(row.x, row.y, row.width - REMOVE - GAP, row.height);
    ui.text(address, text, TextRole::Label)?;
    let button = Rect::new(text.right() + GAP, row.y, REMOVE, row.height);
    ui.canvas
        .stroke(button, ui.theme.control_radius, 1.0, ui.theme.edge);
    ui.region(Slot {
        area: button,
        name: &format!("Remove {address}"),
        action: MailAction::RemoveAccount(index),
    });
    ui.note("Remove", button, Align::Center)
}
