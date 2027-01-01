#[path = "support/jira_site.rs"]
mod jira;
mod support;

use jira::{doc, issue, place, reference, said, site, writes};
use serde_json::{Value, json};
use std::time::SystemTime;
use support::{Fake, json as ok, status};
use xtstack_core::ado_http::client::Method;
use xtstack_core::connectors::connector::Connector;
use xtstack_core::connectors::jira::Jira;
use xtstack_core::data::read_dispatch::{Data, Read};
use xtstack_core::data::write_dispatch::Write;
use xtstack_core::data::write_edits::{FieldEdit, ItemPatch, field};
use xtstack_core::data::write_errors::WriteError;

fn shown(body: &Value) -> String {
    let web = site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({"description": body})))));
    let Data::Form(form) = Jira.read(&web, jira::found(), &Read::Form(reference(12))).unwrap() else { panic!() };
    form.item.description_html
}

/// Saves the text over `before` and returns the document that Jira gets. `None`: nothing was sent.
fn saved(before: &Value, html: &str) -> Result<Option<Value>, WriteError> {
    let web = site(Fake::default().on(Method::Get, "/issue/KEY-12?", ok(issue(12, json!({"description": before})))).on(
        Method::Put,
        "/issue/KEY-12",
        status(204),
    ));
    let edits = vec![FieldEdit::html(field::DESCRIPTION, html)];
    let patch = ItemPatch { place: place(), id: 12, rev: jira::REV, edits, links: Vec::new() };
    Jira.write(&web, &jira::found(), &Write::Update(patch), SystemTime::now())?;
    Ok(writes(&web).first().map(|w| w.2["fields"]["description"].clone()))
}

fn words(text: &str, marks: Value) -> Value {
    json!({"type": "text", "text": text, "marks": marks})
}

fn paragraph(content: Value) -> Value {
    json!({"type": "paragraph", "content": content})
}

fn rich() -> Value {
    doc(json!([
        {"type": "heading", "attrs": {"level": 2}, "content": [{"type": "text", "text": "Goal"}]},
        paragraph(json!([
            {"type": "text", "text": "Pay "},
            words("fast", json!([{"type": "strong"}])),
            {"type": "text", "text": " & "},
            words("here", json!([{"type": "link", "attrs": {"href": "https://example.com/a?b=1&c=2"}}])),
            {"type": "hardBreak"},
            words("x < y", json!([{"type": "code"}])),
            {"type": "mention", "attrs": {"id": "712020:bob", "text": "@Bob"}},
        ])),
        {"type": "bulletList", "content": [
            {"type": "listItem", "content": [paragraph(json!([{"type": "text", "text": "one"}])), {"type": "orderedList", "content": [
                {"type": "listItem", "content": [paragraph(json!([{"type": "text", "text": "deep"}]))]},
            ]}]},
        ]},
        {"type": "codeBlock", "content": [{"type": "text", "text": "let a = 1;\nlet b = 2;"}]},
        {"type": "blockquote", "content": [paragraph(json!([{"type": "text", "text": "said"}]))]},
        {"type": "rule"},
    ]))
}

#[test]
fn a_document_shows_as_html_and_comes_back_the_same() {
    let html = shown(&rich());
    for part in [
        "<h2>Goal</h2>",
        "<strong>fast</strong> &amp; ",
        "<br><code>x &lt; y</code>",
        "<li>one<ol><li>deep</li></ol></li>",
        "<pre><code>let a = 1;\nlet b = 2;</code></pre>",
        "<blockquote><p>said</p></blockquote><hr>",
    ] {
        assert!(html.contains(part), "{part} is not in {html}");
    }
    assert!(!html.contains("data-adf"), "{html}");
    assert_eq!(saved(&rich(), &html), Ok(None), "the same text is no change");

    let new = saved(&rich(), &html.replace("Goal", "Aim")).unwrap().unwrap();
    let mut wanted = rich();
    wanted["content"][0]["content"][0]["text"] = json!("Aim");
    assert_eq!(new["content"].as_array().unwrap().len(), 6);
    assert_eq!(new["content"][0], wanted["content"][0]);
    assert_eq!(new["content"][3], wanted["content"][3]);
    assert_eq!(new["content"][1]["content"], wanted["content"][1]["content"]);
}

#[test]
fn a_block_that_html_cannot_hold_comes_back_as_it_was() {
    let panel =
        json!({"type": "panel", "attrs": {"panelType": "warning"}, "content": [paragraph(json!([{"type": "text", "text": "Careful"}]))]});
    let picture = json!({"type": "mediaSingle", "attrs": {"layout": "center"}, "content": [
        {"type": "media", "attrs": {"type": "file", "id": "abc", "collection": "", "alt": "shot.png"}},
    ]});
    let before = doc(json!([paragraph(json!([{"type": "text", "text": "Top"}])), panel, picture]));
    let html = shown(&before);
    assert!(html.contains("data-adf=\"1\"") && html.contains("data-adf=\"2\""), "{html}");
    assert!(html.contains("Careful") && html.contains("shot.png"), "{html}");

    let new = saved(&before, &html.replace("Top", "New top")).unwrap().unwrap();
    assert_eq!(new["content"][0]["content"][0]["text"], "New top");
    assert_eq!((&new["content"][1], &new["content"][2]), (&panel, &picture));
}

#[test]
fn what_jira_cannot_save_is_refused_with_a_reason() {
    for (html, why) in [
        ("<p><img src=\"https://example.com/a.png\"></p>", "picture"),
        ("<p><b><code>x</code></b></p>", "code"),
        ("<p data-adf=\"9\">x</p>", "another issue"),
    ] {
        match saved(&said("Old text"), html) {
            Err(WriteError::Setup(reason)) => assert!(reason.contains(why), "{reason}"),
            other => panic!("{html}: {other:?}"),
        }
    }
}

#[test]
fn an_empty_description_can_get_a_text_and_lose_it_again() {
    assert_eq!(shown(&Value::Null), "");
    let new = saved(&Value::Null, "<p>Hello</p>").unwrap().unwrap();
    assert_eq!(new, said("Hello"));
    assert_eq!(saved(&said("Hello"), ""), Ok(Some(Value::Null)));
}

#[test]
fn a_card_stays_a_card_when_the_text_around_it_changes() {
    let card = json!({"type": "inlineCard", "attrs": {"url": "https://example.com/a?b=1&c=2"}});
    let before = doc(json!([paragraph(json!([{"type": "text", "text": "See "}, card]))]));
    let new = saved(&before, &shown(&before).replace("See", "Read")).unwrap().unwrap();
    assert_eq!(new["content"][0]["content"], json!([{"type": "text", "text": "Read "}, card]));
}
