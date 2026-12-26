#[path = "support/rune.rs"]
mod rune_check;

use xtstack_core::html::round_trip_safe;
use rune_check::{fingerprint, through_rune};

const KEPT: [&str; 14] = [
    "plain text",
    "<div><b>Goal</b></div><div><br></div><ul><li>a<ul><li>b</li></ul></li></ul>",
    "<p><strong>x</strong> <em>y</em> <u>z</u> <s>w</s> <code>c</code></p>",
    "<h2>Title</h2><ol><li><p>only one</p></li></ol><hr><p>after</p>",
    "<h1>a</h1><h3>b</h3><h6>c</h6>",
    "<pre><code>let a = 1;\n&lt;b&gt;</code></pre>",
    "<blockquote><p>quoted</p></blockquote>",
    "<a href=\"https://example.com/x\">link</a> <img src=\"https://dev.azure.com/o/a.png\" alt=\"s\">",
    "<span style=\"font-weight: bold; color: rgb(1, 2, 3);\">x</span> <span>y</span> <font color=\"#ff0000\">z</font>",
    "<div style=\"color:red\">coloured block</div>",
    "<ol><li>one</li><li>two<ol><li>two a</li></ol></li></ol>",
    "<ul><li><ul><li><ul><li><ul><li>x</li></ul></li></ul></li></ul></li></ul>",
    "<p>a<br>b</p>",
    "<div>A &amp; B &lt; C&nbsp;D</div>",
];

const LOST: [&str; 7] = [
    "<table><tbody><tr><td>x</td><td>y</td></tr></tbody></table>",
    "<blockquote><blockquote>x</blockquote></blockquote>",
    "<blockquote><ul><li>x</li></ul></blockquote>",
    "<ul><li>a<pre>x</pre></li></ul>",
    "<pre><b>x</b></pre>",
    "<a href=\"file:///etc\">x</a>",
    "<img src=\"https://dev.azure.com/a.png\" width=\"10\">",
];

#[test]
fn what_we_call_safe_survives_the_rune_editor() {
    for html in KEPT {
        assert!(round_trip_safe(html), "{html}");
        assert_eq!(fingerprint(html), fingerprint(&through_rune(html)), "{html} -> {}", through_rune(html));
    }
}

#[test]
fn no_format_in_any_container_is_called_safe_and_then_lost() {
    let containers = [
        "<p>{}</p>",
        "<div>{}</div>",
        "<h1>{}</h1>",
        "<h2>{}</h2>",
        "<h3>{}</h3>",
        "<h4>{}</h4>",
        "<h5>{}</h5>",
        "<h6>{}</h6>",
        "<ul><li>{}</li></ul>",
        "<ol><li>{}</li></ol>",
        "<ul><li>a<ul><li>{}</li></ul></li></ul>",
        "<blockquote>{}</blockquote>",
        "<pre>{}</pre>",
        "{}",
        "<b>{}</b>",
        "<a href=\"https://x.example\">{}</a>",
        "<span style=\"color:#ff0000\">{}</span>",
        "<div>{}</div><div>tail</div>",
        "<ul><li>{}</li><li>tail</li></ul>",
        "<ul><li>head {} tail</li></ul>",
        "<blockquote><p>{}</p></blockquote>",
        "<i>{}</i>",
        "<u>{}</u>",
        "<s>{}</s>",
        "<code>{}</code>",
        "<div style=\"font-weight:bold\">{}</div>",
    ];
    let formats = [
        "x",
        "<b>x</b>",
        "<strong>x</strong>",
        "<i>x</i>",
        "<em>x</em>",
        "<u>x</u>",
        "<s>x</s>",
        "<code>x</code>",
        "<a href=\"https://x.example\">x</a>",
        "<span style=\"color:#ff0000\">x</span>",
        "<font color=\"red\">x</font>",
        "<span style=\"font-weight:700\">x</span>",
        "<img src=\"https://dev.azure.com/o/a.png\" alt=\"s\">",
        "<b><i>x</i></b>",
        "<a href=\"https://x.example\"><b>x</b></a>",
        "<b><code>x</code></b>",
        "a <b> b </b> c",
        "a<br>b",
        "a<span> </span>b",
        "<div style=\"font-weight:bold\">x</div>",
        "<span style=\"font-weight:normal\">x</span>",
        "<span style=\"font-style:normal\">x</span>",
        "<span style=\"text-decoration:none\">x</span>",
        "<a href=\"https://x.example\" style=\"text-decoration:none\">x</a>",
        "<div>x</div>",
        "<p>x</p>",
        "<p>x</p><p>y</p>",
        "a<div>x</div>b",
        "<ul><li>x</li></ul>",
        "<ol><li>x</li></ol>",
        "<ul></ul>x",
        "<pre>x</pre>",
        "<blockquote>x</blockquote>",
        "<h2>x</h2>",
        "a<hr>b",
        "<br>x",
        "<ul><li>x</li></ul>y",
    ];
    let mut wrong = Vec::new();
    let mut claimed_safe = 0;
    for outer in containers {
        for container in containers {
            for format in formats {
                let body = outer.replace("{}", &container.replace("{}", format));
                let html = format!("<p>before</p>{body}<p>after</p>");
                if !round_trip_safe(&html) {
                    continue;
                }
                claimed_safe += 1;
                if fingerprint(&html) != fingerprint(&through_rune(&html)) {
                    wrong.push(format!("{body} -> {}", through_rune(&body)));
                }
            }
        }
    }
    assert!(claimed_safe > 1000, "{claimed_safe}");
    let shown: Vec<&String> = wrong.iter().take(40).collect();
    assert!(wrong.is_empty(), "{} of {claimed_safe} cases, first ones:\n{shown:#?}", wrong.len());
}

#[test]
fn unclosed_and_misnested_tags_are_not_called_safe_and_then_lost() {
    let broken = [
        "<ul><li><b>a<li>b</ul>",
        "<ul><li>a<li>b</ul>",
        "<p><b>a<p>b",
        "<p>a<p>b",
        "<b><i>x</b>y</i>",
        "<p><b>a</p>b",
        "<div><i>a</div>b",
        "<div><span style=\"color:red\">a</div>b",
        "<b><div>x</b>y</div>",
        "<ul><li>a</ul></li>b",
        "<h2>a<p>b</p>",
        "<div>a</span></b>b</div>",
        "<p>a</br>b</p>",
        "a</p>b",
        "<ul>a<li>b</li>c</ul>",
        "<ul><ul><li>x</li></ul></ul>",
        "<li>alone</li>",
    ];
    let mut wrong = Vec::new();
    for html in broken {
        if round_trip_safe(html) && fingerprint(html) != fingerprint(&through_rune(html)) {
            wrong.push(format!("{html} -> {}", through_rune(html)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_rune_editor_really_does_lose_what_we_refuse() {
    for html in LOST {
        assert!(!round_trip_safe(html), "{html}");
        assert_ne!(fingerprint(html), fingerprint(&through_rune(html)), "{html} -> {}", through_rune(html));
    }
}
