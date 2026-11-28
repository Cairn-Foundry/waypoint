// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The name a new local workspace gives its first person: the full name of the system account.

/// The full name of the account that runs the program, else its login name; empty when the system
/// gives neither, and the core names the person then. Only the application and the CLI read it, behind
/// the `account` feature: a server never seeds its people from the machine.
#[cfg(feature = "account")]
pub fn person_name() -> String {
    let login = whoami::username()
        .ok()
        .or_else(|| std::env::var("USER").ok())
        .or_else(|| std::env::var("USERNAME").ok());
    choose_name(whoami::realname().ok(), login)
}

/// The real name when the account has one worth showing, the login name otherwise.
pub fn choose_name(real_name: Option<String>, login: Option<String>) -> String {
    // A Unix account with no full name repeats its login, or leaves GECOS fields empty.
    let real = real_name
        .map(|name| name.split(',').next().unwrap_or_default().trim().to_owned())
        .filter(|name| !name.is_empty());
    let login = login.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
    real.or(login).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::choose_name;

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn the_full_name_wins_over_the_login() {
        assert_eq!(choose_name(some("Sam Example"), some("sam")), "Sam Example");
        assert_eq!(choose_name(some("Sam Example,Room 4,,"), some("sam")), "Sam Example");
    }

    #[test]
    fn the_login_stands_in_for_a_missing_or_blank_full_name() {
        assert_eq!(choose_name(None, some("sam")), "sam");
        assert_eq!(choose_name(some("  "), some("sam")), "sam");
        assert_eq!(choose_name(some(",,,"), some(" sam ")), "sam");
        assert_eq!(choose_name(None, None), "");
        assert_eq!(choose_name(some(""), some("")), "");
    }
}
