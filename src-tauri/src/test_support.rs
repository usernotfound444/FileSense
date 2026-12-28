pub fn tempdir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".filesense-test-sandbox"),
        b"test fixtures only",
    )
    .unwrap();
    dir
}
