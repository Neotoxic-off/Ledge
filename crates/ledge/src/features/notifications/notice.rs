//! A notification made safe to show.

use std::time::SystemTime;

use jiff::{Timestamp, tz::TimeZone};
use ledge_core::{
    login_code::{self, LoginCode},
    text::{CharLimit, sanitize, sanitize_multiline},
};
use ledge_win::{
    apps::AppId,
    notifications::{Toast, ToastId},
};

const APP_LIMIT: CharLimit = CharLimit(40);
const TITLE_LIMIT: CharLimit = CharLimit(120);
const BODY_LIMIT: CharLimit = CharLimit(300);
const UNKNOWN_APP: &str = "Unknown app";

/// It has no `Debug`, so that its content cannot be logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: ToastId,
    pub app_name: String,
    pub app: Option<AppId>,
    pub title: String,
    pub body: String,
    pub time: SystemTime,
    pub code: Option<LoginCode>,
}

impl From<Toast> for Notice {
    fn from(toast: Toast) -> Self {
        let app_name = sanitize(&toast.app_name, APP_LIMIT);
        Self {
            id: toast.id,
            app_name: if app_name.is_empty() {
                UNKNOWN_APP.to_owned()
            } else {
                app_name
            },
            app: toast.app,
            code: login_code::extract(&format!("{}\n{}", toast.title, toast.body)),
            title: sanitize(&toast.title, TITLE_LIMIT),
            body: sanitize_multiline(&toast.body, BODY_LIMIT),
            time: toast.time,
        }
    }
}

impl Notice {
    /// What screen readers call it. Any program can read that, so a login code is never in it.
    pub fn heading(&self) -> String {
        if self.code.is_some() {
            format!("{}: login code", self.app_name)
        } else {
            format!("{}: {}", self.app_name, self.title)
        }
    }

    /// The hour it came, such as "14:05".
    pub fn hour(&self) -> String {
        Timestamp::try_from(self.time).map_or_else(
            |_| String::new(),
            |time| {
                time.to_zoned_datetime(TimeZone::system())
                    .strftime("%H:%M")
                    .to_string()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(app_name: &str, title: &str, body: &str) -> Toast {
        Toast {
            id: ToastId(1),
            app_name: app_name.to_owned(),
            app: None,
            title: title.to_owned(),
            body: body.to_owned(),
            time: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn texts_are_cleaned_and_a_missing_name_is_replaced() {
        let notice = Notice::from(toast("", "Hello\u{202E}", "One\nTwo"));
        assert_eq!(notice.app_name, UNKNOWN_APP);
        assert_eq!(
            (notice.title.as_str(), notice.body.as_str()),
            ("Hello", "One\nTwo")
        );
        assert!(notice.code.is_none());
    }

    #[test]
    fn login_code_is_found_in_the_body() {
        let notice = Notice::from(toast("Mail", "Sign in", "Your verification code is 482913"));
        let code = notice.code.as_ref().map(LoginCode::as_str);
        assert_eq!(code, Some("482913"));
        assert_eq!(notice.heading(), "Mail: login code");
    }
}
