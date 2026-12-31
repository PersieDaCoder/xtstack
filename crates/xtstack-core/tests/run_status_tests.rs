use serde_json::json;
use xtstack_core::runs::read_run_status::{is_step_file, state_of, step_of};
use xtstack_core::runs::run_model::{RunState, Wait};

fn agent(state: &str, kind: Option<&str>) -> serde_json::Value {
    json!({"records": [
        {"state": state, "kind": kind, "app": "claude-code"},
        {"id": "task", "state": "working", "app": "claude-code"}
    ]})
}

#[test]
fn the_report_of_the_agent_gives_the_state() {
    let process = json!({"foreground": {"argv0": "claude"}});
    for (state, kind, want) in [
        ("working", None, RunState::Working),
        ("blocked", Some("permission"), RunState::NeedsYou(Wait::Permission)),
        ("blocked", Some("question"), RunState::NeedsYou(Wait::Question)),
        ("blocked", Some("auth"), RunState::NeedsYou(Wait::SignIn)),
        ("blocked", None, RunState::NeedsYou(Wait::Other)),
        ("idle", None, RunState::YourTurn),
        ("done", None, RunState::YourTurn),
        ("a new word", None, RunState::YourTurn),
        ("error", None, RunState::Failed),
    ] {
        assert_eq!(state_of(&agent(state, kind), &process, true, true), want, "{state} {kind:?}");
    }
}

#[test]
fn an_agent_starts_until_it_works_or_takes_too_long() {
    let (none, shell) = (json!({"records": []}), json!({"foreground": {"argv0": "-bash"}}));
    let claude = json!({"foreground": {"argv0": "/x/claude"}});
    let idle = agent("idle", None);
    assert_eq!(state_of(&none, &claude, false, false), RunState::Starting);
    assert_eq!(state_of(&idle, &claude, false, false), RunState::Starting);
    assert_eq!(state_of(&none, &claude, false, true), RunState::NeedsYou(Wait::Other), "it asks something first");
    assert_eq!(state_of(&idle, &claude, false, true), RunState::YourTurn, "it was done between two looks");
    assert_eq!(state_of(&idle, &claude, true, false), RunState::YourTurn);
    assert_eq!(state_of(&none, &shell, false, false), RunState::Starting, "the login shell comes first");
    assert_eq!(state_of(&none, &shell, false, true), RunState::Ended);
    assert_eq!(state_of(&none, &shell, true, false), RunState::Ended);
    let other = json!({"records": [{"state": "working", "app": "cargo"}]});
    assert_eq!(state_of(&other, &shell, true, true), RunState::Ended);
}

#[test]
fn the_newest_step_of_this_run_counts() {
    let marks = json!({"steps": {
        "04": {"events": [{"kind": "start", "at": 100.0}, {"kind": "resume", "at": 400.5}]},
        "05": {"events": [{"kind": "start", "at": 300.0}]}
    }});
    assert_eq!(step_of(&marks, 0).as_deref(), Some("04"));
    assert_eq!(step_of(&marks, 401_000), None, "an older run of the same item");
    assert_eq!(step_of(&json!({}), 0), None);
}

#[test]
fn a_step_file_belongs_to_one_item() {
    assert!(is_step_file("25114-final-signoff.json", 25114));
    assert!(!is_step_file("25114-final-signoff.json", 2511));
    assert!(!is_step_file("25114-final-signoff.tmp", 25114));
}
