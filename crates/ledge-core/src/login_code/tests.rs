//! Tests of the login code detection.

use proptest::prelude::*;

use super::*;

const CODES: &[(&str, &str)] = &[
    ("Your verification code is 482913.", "482913"),
    ("482913 is your Facebook code", "482913"),
    ("G-482913 is your Google verification code.", "482913"),
    ("Use 482 913 to verify your account", "482913"),
    ("Your code: 482-913. Don't share it.", "482913"),
    ("code:482913", "482913"),
    ("PIN 4829", "4829"),
    ("Your code is 2024", "2024"),
    ("Your Steam Guard code is 5K2PX", "5K2PX"),
    ("Your one-time password is 48291375", "48291375"),
    ("Votre code de vérification est 482913", "482913"),
    (
        "Your Microsoft account code for ne**@mail.com is: 482913",
        "482913",
    ),
    (
        "Enter this code to sign in. It expires in 10 minutes.\n\n482913\n\nOrder 111222",
        "482913",
    ),
    (
        "Thanks for your order. 482913 is your code. Call 0800 123 456 for help.",
        "482913",
    ),
    ("Your account code is 482913 (valid 5 minutes)", "482913"),
];

const OTHER_TEXTS: &[&str] = &[
    "",
    "Meeting at 1500 in room 4821",
    "482913",
    "Your order 482913 has shipped, use the code sent by mail",
    "Order number: 482913. Verify the address.",
    "Use promo code SAVE20 for 20% off",
    "Your discount code is 482913",
    "Zip code 90210",
    "Code postal 75011",
    "Your code expires on 14/01/2027 at 15:30",
    "Verify the payment of 1500 EUR",
    "Verify the payment of $1500 or €2000",
    "Verify: 12,500.00",
    "Your code was used. Call +33 6 12 34 56 78 or 0800 123 456",
    "Verify your phone +33612345678",
    "The code of the year 2024 was better",
    "Your code expires in 1000 seconds",
    "Verify your card ending in 4821",
    "New verification rules from 20270114",
    "Error code 482913",
    "Your code has expired. We have 125000 members",
    "See https://a.com/verify?code=482913",
];

fn found(text: &str) -> Option<String> {
    extract(text).map(|code| code.as_str().to_owned())
}

#[test]
fn extract_finds_codes() {
    for (text, code) in CODES {
        assert_eq!(found(text).as_deref(), Some(*code), "{text}");
    }
}

#[test]
fn extract_ignores_other_numbers() {
    for text in OTHER_TEXTS {
        assert_eq!(found(text), None, "{text}");
    }
}

#[test]
fn debug_hides_the_code() {
    let shown = format!("{:?}", extract("Your code is 482913"));
    assert_eq!(shown, "Some(LoginCode(hidden))");
}

proptest! {
    #[test]
    fn extract_never_panics_and_returns_short_codes(
        noise in any::<String>(),
        tail in "(code|is|12|345|678|[.:\n ]){0,20}",
    ) {
        if let Some(code) = extract(&format!("{noise} code {tail}")) {
            prop_assert!((4..=8).contains(&code.as_str().len()));
        }
    }
}
