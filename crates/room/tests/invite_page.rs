#[test]
fn russian_invitation_labels_are_valid_utf8() {
    let page = ymsync_room::INVITE_PAGE;
    for label in [
        "Приглашение в ym-sync",
        "Вас пригласили слушать вместе",
        "Открыть в ym-sync",
        "Скачать ym-sync с GitHub",
    ] {
        assert!(page.contains(label), "missing invitation label: {label}");
    }
    assert!(!page.contains('\u{fffd}'), "replacement characters in the page");
}
