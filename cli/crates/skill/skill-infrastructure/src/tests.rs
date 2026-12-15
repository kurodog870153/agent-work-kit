use super::*;

#[test]
fn only_missing_metadata_is_treated_as_absence() {
    let path = Path::new("shared/modules");
    assert!(
        metadata_if_present(path, Err(io::ErrorKind::NotFound.into()))
            .unwrap()
            .is_none()
    );
    for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::Other] {
        let error = metadata_if_present(path, Err(kind.into())).unwrap_err();
        assert_eq!(error.reason, Reason::Unreadable);
        assert!(error.message.contains("shared/modules"));
    }
}

#[test]
fn a_failed_installation_entry_cannot_disappear_from_the_inventory() {
    let store = FsStore {
        install: PathBuf::from("install"),
    };
    let error = store
        .scan_skills([Err(io::ErrorKind::PermissionDenied.into())])
        .unwrap_err();
    assert_eq!(error.reason, Reason::Unreadable);
    assert!(error.message.contains("install"));
}
