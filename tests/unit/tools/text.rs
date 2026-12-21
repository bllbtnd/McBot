use crate::tools::text::{normalize_message, normalize_username};

#[test]
fn message_replaces_newlines_and_collapses_whitespace() {
    assert_eq!(
        normalize_message("  Hello\n Minecraft\t!  "),
        "Hello Minecraft !"
    );
}

#[test]
fn message_containing_only_whitespace_becomes_empty() {
    assert_eq!(normalize_message(" \n\t "), "");
}

#[test]
fn username_trims_and_removes_control_characters() {
    assert_eq!(normalize_username("  Alex\nTheBuilder  "), "AlexTheBuilder");
}

#[test]
fn username_is_limited_to_32_characters() {
    assert_eq!(normalize_username(&"a".repeat(40)).chars().count(), 32);
}

#[test]
fn username_without_visible_characters_becomes_empty() {
    assert_eq!(normalize_username("\n\t"), "");
}
