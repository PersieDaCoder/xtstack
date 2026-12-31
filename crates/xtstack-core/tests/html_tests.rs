use xtstack_core::html::{resolve_attachments, round_trip_issues, round_trip_safe, sanitize, to_text};

#[test]
fn sanitize_drops_script_handlers_and_foreign_images() {
    let clean = sanitize(concat!(
        "<p onclick=\"x()\">Hi<script>alert(1)</script><a href=\"javascript:alert(1)\">a</a></p>",
        "<img src=\"https://tracker.example.com/p.png\">",
        "<img src=\"https://dev.azure.com/contoso/_apis/wit/attachments/abc\">",
        "<iframe src=\"https://example.com\"></iframe><table><tr><td>c</td></tr></table>"
    ));
    for gone in ["onclick", "script", "alert", "javascript", "tracker.example.com", "iframe"] {
        assert!(!clean.contains(gone), "{gone} in {clean}");
    }
    assert!(clean.contains("dev.azure.com/contoso/_apis/wit/attachments/abc"));
    assert!(clean.contains("<td>c</td>"));
}

#[test]
fn comment_attachment_placeholders_become_absolute_urls() {
    const ID: &str = "0f0f0f0f-0000-1111-2222-333333333333";
    let rendered = format!("<p>Evidence:</p><img src=\"\u{0006}/{ID}?fileName=shot.png\">");
    let resolved = resolve_attachments(&rendered, "contoso", "Alpha One");
    assert_eq!(
        resolved,
        format!("<p>Evidence:</p><img src=\"https://dev.azure.com/contoso/Alpha%20One/_apis/wit/attachments/{ID}?fileName=shot.png\">")
    );
    let absolute = format!("<img src=\"https://dev.azure.com/contoso/Alpha/_apis/wit/attachments/{ID}?fileName=shot.png\">");
    assert_eq!(resolve_attachments(&absolute, "contoso", "Alpha"), absolute);
}

#[test]
fn to_text_keeps_structure_and_decodes_entities_once() {
    let text = to_text("<div>A &amp;lt; B</div><ul><li>one</li><li>two</li></ul><p>x<br>y</p><style>p{}</style>");
    assert_eq!(text, "A &lt; B\n- one\n- two\nx\ny");
    assert_eq!(to_text("<p>a</p>\n\n<p></p><p></p><p></p><p>b   c</p>"), "a\nb c");
    assert_eq!(to_text("<pre>  k = 1\n  j</pre>"), "k = 1\n  j");
}

#[test]
fn editor_subset_is_round_trip_safe() {
    for html in [
        "",
        "plain text",
        "<div><b>Goal</b></div><div><br></div><ul><li>a<ul><li>b</li></ul></li></ul>",
        "<p><strong>x</strong> <em>y</em> <u>z</u> <s>w</s> <code>c</code></p>",
        "<h2>Title</h2><ol><li><p>only one</p></li></ol><hr>",
        "<pre><code>let a = 1;\n&lt;b&gt;</code></pre>",
        "<blockquote><p>quoted</p></blockquote>",
        "<a href=\"https://example.com/x\">link</a><img src=\"https://dev.azure.com/o/a.png\" alt=\"s\">",
        "<span style=\"font-weight: bold; color: rgb(1, 2, 3);\">x</span><span>y</span><font color=\"#ff0000\">z</font>",
        "<!--StartFragment--><p dir=\"auto\">x</p>",
    ] {
        assert!(round_trip_safe(html), "{html}: {:?}", round_trip_issues(html));
    }
}

#[test]
fn lossy_content_is_reported_by_name() {
    for (html, issue) in [
        ("<table><tbody><tr><td>x</td></tr></tbody></table>", "table"),
        ("<blockquote><blockquote>x</blockquote></blockquote>", "blockquote>blockquote"),
        ("<blockquote><div>a<ul><li>x</li></ul></div></blockquote>", "blockquote>ul"),
        ("<li><div>a</div><div>b</div></li>", "li>multiple-blocks"),
        ("<ul><li>a<pre>x</pre></li></ul>", "li>pre"),
        ("<ul><li><ul><li><ul><li><ul><li><ul><li>x</li></ul></li></ul></li></ul></li></ul></li></ul>", "list-depth"),
        ("<ul><li>a<ul><li>b</li></ul>c</li></ul>", "li>text-after-list"),
        ("<pre><span style=\"color:red\">x</span></pre>", "pre>span@style"),
        ("<pre><b>x</b></pre>", "pre>b"),
        ("<video></video>", "video"),
        ("<p class=\"MsoNormal\">x</p>", "p@class"),
        ("<div style=\"margin:0\">x</div>", "div@style"),
        ("<span style=\"color:var(--x)\">x</span>", "span@style"),
        ("<a href=\"https://x.example\" data-vss-mention=\"v\">x</a>", "a@data-vss-mention"),
        ("<a href=\"file:///etc\">x</a>", "a@href"),
        ("<a name=\"top\">x</a>", "a@name"),
        ("<img src=\"https://dev.azure.com/a.png\" width=\"10\">", "img@width"),
        ("<br style=\"color:red\">", "br@style"),
        ("<script>x</script>", "script"),
        ("<h3><b>x</b></h3>", "h3>b"),
        ("<h2><div>x</div></h2>", "h2>div"),
        ("<h2><span style=\"font-weight:700\">x</span></h2>", "span@style"),
        ("<strong><h2>x</h2></strong>", "strong>h2"),
        ("<span style=\"color:red\"><pre>x</pre></span>", "span>pre"),
        ("<u><span style=\"text-decoration:none\">x</span></u>", "span@style"),
    ] {
        assert!(!round_trip_safe(html), "{html}");
        assert!(round_trip_issues(html).contains(&issue.to_string()), "{html}: {:?}", round_trip_issues(html));
    }
}

#[test]
fn issue_names_the_probe_may_print_are_from_a_fixed_vocabulary() {
    for known in ["table", "p@class", "h3>b", "li>multiple-blocks", "list-depth", "stray-end-tag", "a@data-vss-mention"] {
        assert!(xtstack_core::html::is_standard_issue(known), "{known}");
    }
    for typed_by_a_person in ["jane.doe@example.com", "secret-project", "p@secretname", "div>clientname"] {
        assert!(!xtstack_core::html::is_standard_issue(typed_by_a_person), "{typed_by_a_person}");
    }
}

#[test]
fn paragraphs_and_lists_close_implicitly() {
    assert!(round_trip_safe("<ul><li>a<li>b</ul><p>x<p>y"));
}
