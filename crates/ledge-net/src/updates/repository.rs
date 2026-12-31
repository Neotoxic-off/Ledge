//! The GitHub repository that publishes the releases.

use crate::{Error, Result};

const MAX_NAME_BYTES: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    owner: String,
    name: String,
}

impl Repository {
    /// # Errors
    /// When a part has characters that GitHub does not allow, which would change the request.
    pub fn new(owner: &str, name: &str) -> Result<Self> {
        if is_valid(owner) && is_valid(name) {
            Ok(Self {
                owner: owner.to_owned(),
                name: name.to_owned(),
            })
        } else {
            Err(Error::InvalidInput("the repository name is not valid"))
        }
    }

    /// The path of the repository in the GitHub API.
    pub(super) fn path(&self) -> String {
        format!("/repos/{}/{}", self.owner, self.name)
    }
}

fn is_valid(part: &str) -> bool {
    let has_valid_length = (1..=MAX_NAME_BYTES).contains(&part.len());
    let has_valid_characters = part
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
    has_valid_length && has_valid_characters && !matches!(part, "." | "..")
}

#[cfg(test)]
mod tests {
    use super::Repository;

    #[test]
    fn names_cannot_change_the_request_path() {
        assert!(Repository::new("some-one", "my.repo_1").is_ok());
        for refused in ["", ".", "..", "a/b", "a?b", "a b", "é"] {
            assert!(Repository::new(refused, "name").is_err(), "{refused}");
            assert!(Repository::new("owner", refused).is_err(), "{refused}");
        }
    }
}
