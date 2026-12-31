use xtstack_core::connectors::dispatch::typed_markdown;
use xtstack_core::connectors::github_text::{editable, shown, to_markdown};
use xtstack_core::html::can_write;

#[test]
fn text_that_the_editor_knows_comes_back_the_same() {
    for text in [
        "",
        "Plain words",
        "One line\nand the next",
        "First.\n\nSecond with **bold**, *slanted*, ~~gone~~ and `a < b`.",
        "# Title\n\n## Part\n\nWords",
        "- one\n- two\n  - deeper\n- three",
        "1. one\n2. two",
        "> quoted\n> more",
        "```\nlet a = 1 < 2;\n\n  b();\n```",
        "[a page](https://example.test/a_b) and https://example.test/x_y",
        "Ask @bob-1 about it",
        "A mail to a@b.test and 2 * 3 * 4",
        "![shot](https://example.test/a.png)",
        "---",
        "Closes #12",
        "snake_case_name and 5 > 3 & 2 < 4",
    ] {
        let html = editable(text).unwrap_or_else(|| panic!("not editable: {text:?} -> {}", shown(text)));
        assert!(can_write(&html), "{html}");
        assert_eq!(editable(&to_markdown(&html).unwrap()).as_deref(), Some(html.as_str()), "{text:?}");
    }
}

#[test]
fn text_that_an_edit_would_change_is_only_shown() {
    for text in [
        "| a | b |\n|---|---|\n| 1 | 2 |",
        "```rust\nlet a = 1;\n```",
        "<details><summary>More</summary>x</details>",
        "Words <!-- a note --> here",
        "- [ref][1]\n\n[1]: https://example.test",
        "    indented code",
    ] {
        assert_eq!(editable(text), None, "{text:?}");
        assert!(!shown(text).contains("<details"), "{text:?}");
    }
}

#[test]
fn no_markup_of_the_text_becomes_html() {
    let html = shown("<script>alert(1)</script> <img src=x onerror=y> **b** [x](javascript:alert(1))");
    assert!(!html.contains("<script") && !html.contains("onerror"), "{html}");
    assert!(html.contains("<strong>b</strong>") && !html.contains("href"), "{html}");
}

#[test]
fn html_of_the_editor_becomes_markdown() {
    let pairs = [
        ("<div>One</div><div>Two</div>", "One\n\nTwo"),
        ("<p>a<b>b </b>c</p>", "a**b** c"),
        ("<ul><li>one<ol><li>in</li></ol></li><li>two</li></ul>", "- one\n  1. in\n- two"),
        ("<p><u>under</u></p>", "<ins>under</ins>"),
        ("<p>1. not a list</p>", "1\\. not a list"),
        ("<p># not a title</p>", "\\# not a title"),
        ("<p>a *star* here</p>", "a \\*star\\* here"),
        ("<p>use &lt;b&gt;</p>", "use \\<b\\>"),
        ("<p>5 &lt; 6 &amp; 7</p>", "5 < 6 & 7"),
        ("<p><a href=\"#\" data-vss-mention=\"version:2.0,bob\">@Bob</a> look</p>", "@bob look"),
        ("<h2>T</h2><p>x<br>y</p>", "## T\n\nx\ny"),
    ];
    for (html, wanted) in pairs {
        assert_eq!(to_markdown(html).as_deref(), Some(wanted), "{html}");
    }
    assert_eq!(to_markdown("<p><span style=\"color:red\">x</span></p>"), None);
}

#[test]
fn typed_markdown_keeps_its_formatting() {
    let text = "Words with **bold** and `code`.\n\n- one\n- two";
    let html = "<p>Words with <strong>bold</strong> and <code>code</code>.</p><ul><li>one</li><li>two</li></ul>";
    let github = typed_markdown("github:octo/web", text).unwrap().unwrap();
    assert_eq!(github, html);
    assert_eq!(to_markdown(&github).as_deref(), Some(text));
    assert_eq!(typed_markdown("gitlab:gitlab.com/group/web", text).unwrap().as_deref(), Some(html));
    for org in ["contoso", "jira:example.atlassian.net/KEY"] {
        assert_eq!(typed_markdown(org, text), Ok(None), "{org}");
    }
}

#[test]
fn typed_markdown_that_would_change_is_refused() {
    for org in ["github:octo/web", "gitlab:gitlab.com/group/web"] {
        for text in ["| a | b |\n|---|---|\n| 1 | 2 |", "```rust\nlet a = 1;\n```"] {
            assert!(typed_markdown(org, text).unwrap_err().contains("cannot send unchanged"), "{org} {text}");
        }
        assert_eq!(typed_markdown(org, ""), Ok(Some(String::new())), "{org}");
    }
}
