use xtstack_core::accounts::credentials::parse;

#[test]
fn reads_tenants_map_and_normalises_org_urls() {
    let import = parse(
        r#"{"default":"b","tenants":{
            "a":{"org":"https://dev.azure.com/contoso/","project":"Alpha Project","auth":"pat","token":" tok-a\r\n"},
            "b":{"org":"fabrikam","project":"Beta","token":"tok-b"}
        }}"#,
    )
    .unwrap();
    let got: Vec<(&str, &str, &str)> = import.connections.iter().map(|c| (c.key.as_str(), c.org.as_str(), c.project.as_str())).collect();
    assert_eq!(got, [("a", "contoso", "Alpha Project"), ("b", "fabrikam", "Beta")]);
    assert!(import.problems.is_empty());
}

#[test]
fn reads_list_form() {
    let import = parse(r#"{"tenants":[{"org":"contoso","project":"Alpha","token":"t"}]}"#).unwrap();
    assert_eq!(import.connections.len(), 1);
    assert_eq!(import.connections[0].key, "tenant-1");
}

#[test]
fn skips_unusable_entries_and_says_why() {
    let import = parse(
        r#"{"tenants":{
            "bearer":{"org":"contoso","project":"Alpha","auth":"bearer","token":"t1"},
            "empty":{"org":"contoso","project":"Alpha","token":""},
            "badorg":{"org":"contoso.example.com/x","project":"Alpha","token":"t2"},
            "badproject":{"org":"contoso","project":"a/b","token":"t3"}
        }}"#,
    )
    .unwrap();
    assert!(import.connections.is_empty());
    assert_eq!(import.problems.len(), 4);
    let all = import.problems.join("\n");
    for secret in ["t1", "t2", "t3"] {
        assert!(!all.contains(&format!("\"{secret}\"")));
    }
}

#[test]
fn parse_error_and_debug_never_show_the_token() {
    let error = parse(r#"{"tenants":{"a":{"token":"sekret-value" BROKEN"#).unwrap_err();
    assert!(!error.contains("sekret-value"));
    let import = parse(r#"{"tenants":{"a":{"org":"o","project":"p","token":"sekret-value"}}}"#).unwrap();
    assert!(!format!("{:?}", import.connections).contains("sekret-value"));
}

#[test]
fn missing_file_is_an_error() {
    assert!(xtstack_core::accounts::credentials::import(std::path::Path::new("/nonexistent/creds.json")).is_err());
}
