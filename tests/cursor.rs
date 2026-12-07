use lychgate::cursor;

#[test]
fn the_cursor_theme_is_one_clear_pixel_where_cage_looks() {
    let dir = std::env::temp_dir().join(format!("lychgate-cursor-test-{}", std::process::id()));
    cursor::write(&dir).unwrap();
    let file = std::fs::read(dir.join("default/cursors/default")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let word = |i: usize| u32::from_le_bytes(file[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!(&file[..4], b"Xcur");
    let image = word(6) as usize / 4;
    assert_eq!((word(image + 4), word(image + 5)), (1, 1), "1x1");
    assert_eq!(file.len(), (image + 9 + 1) * 4);
    assert_eq!(word(image + 9), 0, "transparent");
}
