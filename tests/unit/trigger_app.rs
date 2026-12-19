use super::AnnouncementRequest;

#[test]
fn announcement_request_omits_color_when_none_is_selected() {
    let request = AnnouncementRequest {
        username: "Alex",
        message: "Hello",
        color: None,
    };
    let value = serde_json::to_value(request).unwrap();

    assert_eq!(value["username"], "Alex");
    assert_eq!(value["message"], "Hello");
    assert!(value.get("color").is_none());
}
