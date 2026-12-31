use xtstack_core::storage::write_log::last_writes;

#[test]
fn the_newest_writes_come_first_and_a_broken_line_is_skipped() {
    let file = std::env::temp_dir().join(format!("xtstack-core-log-{}.jsonl", std::process::id()));
    let line = |at: &str, target: &str, result: &str| {
        format!(
            "{{\"at\":\"{at}\",\"places\":[{{\"org\":\"contoso\",\"project\":\"Alpha\",\"account\":\"work@example.com\"}}],\"target\":\"{target}\",\"what\":[\"System.State\"],\"result\":{result}}}"
        )
    };
    let text = [
        line("1", "item 7", "\"done\""),
        "not json".into(),
        line("2", "item 8", "{\"failed\":\"403\"}"),
        line("3", "item 9", "{\"failed\":\"no reply\",\"unsure\":true}"),
    ]
    .join("\n");
    std::fs::write(&file, text).unwrap();
    let rows: Vec<(String, String, String)> = last_writes(&file, 10).into_iter().map(|w| (w.at, w.target, w.result)).collect();
    let row = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(rows, [row("3", "item 9", "not sure: no reply"), row("2", "item 8", "failed: 403"), row("1", "item 7", "done")]);
    let one = &last_writes(&file, 1)[0];
    assert_eq!((one.who.as_str(), one.what.as_str()), ("work@example.com on contoso", "System.State"));
    std::fs::remove_file(&file).unwrap();
    assert!(last_writes(&file, 10).is_empty());
}
