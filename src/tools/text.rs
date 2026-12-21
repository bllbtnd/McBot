//! Shared text cleanup functions used before displaying or saving user input.

pub(crate) fn normalize_username(username: &str) -> String {
    username
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(32)
        .collect()
}

pub(crate) fn normalize_message(message: &str) -> String {
    let message = message
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();

    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn normalize_location_name(name: &str) -> String {
    name.split_whitespace()
        .map(|word| {
            let mut characters = word.chars();
            let Some(first_character) = characters.next() else {
                return String::new();
            };

            let mut normalized = first_character.to_uppercase().collect::<String>();
            normalized.push_str(&characters.as_str().to_lowercase());
            normalized
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "../../tests/unit/tools/text.rs"]
mod tests;
