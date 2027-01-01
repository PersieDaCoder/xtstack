use serde_json::json;
use xtstack_core::runs::read_run_status::{is_step_file, state_in_hc, state_of, step_of};
use xtstack_core::runs::run_model::{Multiplexer, Run, RunAgent, RunSettings, RunState, Wait};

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
        assert_eq!(state_of(RunAgent::ClaudeCode, &agent(state, kind), &process, true, true), want, "{state} {kind:?}");
    }
}

#[test]
fn an_agent_starts_until_it_works_or_takes_too_long() {
    let (none, shell) = (json!({"records": []}), json!({"foreground": {"argv0": "-bash"}}));
    let claude = json!({"foreground": {"argv0": "/x/claude"}});
    let idle = agent("idle", None);
    assert_eq!(state_of(RunAgent::ClaudeCode, &none, &claude, false, false), RunState::Starting);
    assert_eq!(state_of(RunAgent::ClaudeCode, &idle, &claude, false, false), RunState::Starting);
    assert_eq!(state_of(RunAgent::ClaudeCode, &none, &claude, false, true), RunState::NeedsYou(Wait::Other), "it asks something first");
    assert_eq!(state_of(RunAgent::ClaudeCode, &idle, &claude, false, true), RunState::YourTurn, "it was done between two looks");
    assert_eq!(state_of(RunAgent::ClaudeCode, &idle, &claude, true, false), RunState::YourTurn);
    assert_eq!(state_of(RunAgent::ClaudeCode, &none, &shell, false, false), RunState::Starting, "the login shell comes first");
    assert_eq!(state_of(RunAgent::ClaudeCode, &none, &shell, false, true), RunState::Ended);
    assert_eq!(state_of(RunAgent::ClaudeCode, &none, &shell, true, false), RunState::Ended);
    let other = json!({"records": [{"state": "working", "app": "cargo"}]});
    assert_eq!(state_of(RunAgent::ClaudeCode, &other, &shell, true, true), RunState::Ended);
}

#[test]
fn codex_and_dsh_report_nothing_so_only_their_process_counts() {
    let none = json!({"records": []});
    let codex = json!({"foreground": {"argv0": "node", "script": "/v/node_modules/@openai/codex/bin/codex.js"}});
    let dsh = json!({"foreground": {"argv0": "node", "script": "/v/lib/node_modules/@deepseek-ai/dsh/lib/bin.js"}});
    let shell = json!({"foreground": {"argv0": "-zsh"}, "ancestors": [{"argv0": "login"}]});
    // The agent runs a command of its own.
    let tool = json!({"foreground": {"argv0": "cargo"}, "ancestors": [{"argv0": "/x/codex"}, {"argv0": "-zsh"}]});
    for (agent, process) in [(RunAgent::Codex, &codex), (RunAgent::Codex, &tool), (RunAgent::Dsh, &dsh)] {
        assert_eq!(state_of(agent, &none, process, false, false), RunState::Running);
        assert_eq!(state_of(agent, &none, process, false, true), RunState::Running, "it does not claim that it needs you");
    }
    assert_eq!(state_of(RunAgent::Codex, &none, &dsh, false, false), RunState::Starting, "another program");
    assert_eq!(state_of(RunAgent::Codex, &none, &shell, false, false), RunState::Starting);
    assert_eq!(state_of(RunAgent::Codex, &none, &shell, false, true), RunState::Ended);
}

#[test]
fn an_agent_that_exits_after_its_task_is_finished_and_not_lost() {
    let none = json!({"records": []});
    let exit = |code: i64| json!({"foreground": null, "last_exit": {"exit_code": code}});
    assert_eq!(state_of(RunAgent::Dsh, &none, &exit(0), false, false), RunState::Finished);
    assert_eq!(state_of(RunAgent::Dsh, &none, &exit(1), false, true), RunState::Broken);
    assert_eq!(state_of(RunAgent::Codex, &none, &exit(0), false, false), RunState::Ended);
    assert!(!RunState::Finished.is_open() && RunState::Finished.waits_for_user());
}

#[test]
fn agy_uses_its_report_when_it_sends_one() {
    let process = json!({"foreground": {"argv0": "agy"}});
    let by_owner = json!({"records": [{"state": "blocked", "kind": "permission", "owner": {"pid": 1, "name": "agy"}}]});
    let other = json!({"records": [{"state": "error", "app": "cargo", "owner": {"pid": 2, "name": "cargo"}}]});
    assert_eq!(state_of(RunAgent::Agy, &by_owner, &process, true, true), RunState::NeedsYou(Wait::Permission));
    assert_eq!(state_of(RunAgent::Agy, &other, &process, true, true), RunState::Running);
}

#[test]
fn each_agent_gets_the_prompt_as_one_argument_and_no_way_around_its_permissions() {
    for agent in RunAgent::ALL {
        let args = agent.arguments("Fix it\n- one");
        assert_eq!(args.last().map(String::as_str), Some("Fix it\n- one"));
        assert!(args.iter().all(|arg| !["skip", "bypass", "yolo", "full-access"].iter().any(|word| arg.contains(word))));
        assert!(!agent.arguments("--version").last().unwrap().starts_with('-'), "a prompt is never an option");
    }
    assert_eq!(RunAgent::Agy.arguments("x"), ["--prompt-interactive", "x"]);
    assert_eq!(RunAgent::Dsh.arguments("x"), ["headless", "x"]);
}

#[test]
fn a_run_and_settings_from_before_the_other_agents_and_multiplexers_still_load() {
    let run = json!({"kind": "fix-bug", "subjects": [], "session": "s", "block": "b", "label": "fix-bug-1", "started": 5});
    let run: Run = serde_json::from_value(run).unwrap();
    assert_eq!((run.agent, run.holder), (RunAgent::ClaudeCode, Multiplexer::Rex));
    let old = json!({"multiplexer": "rex", "agent": "claude-code", "folder": "~/coding/SXP"});
    let mut settings: RunSettings = serde_json::from_value(old).unwrap();
    assert_eq!((settings.multiplexer, RunSettings::default().multiplexer), (Multiplexer::Rex, Multiplexer::Terminal));
    assert_eq!(settings.folder_of("contoso", "Alpha"), "");
    settings.set_folder("contoso/Alpha", " ~/alpha ");
    settings.set_folder("contoso/Beta", "  ");
    assert_eq!((settings.folder_of("Contoso", "alpha"), settings.folder_of("contoso", "Beta")), ("~/alpha", ""));
    settings.set_folder("contoso/alpha", "");
    assert!(settings.folders.is_empty());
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

#[test]
fn the_terminal_is_the_usual_one_and_a_missing_multiplexer_is_refused() {
    assert_eq!((Multiplexer::ALL[0], RunSettings::default().multiplexer), (Multiplexer::Terminal, Multiplexer::Terminal));
    let empty: RunSettings = serde_json::from_value(json!({"folder": "~/a"})).unwrap();
    assert_eq!(empty.multiplexer, Multiplexer::Terminal);
    for one in Multiplexer::ALL {
        let saved = serde_json::to_value(one).unwrap();
        assert_eq!(serde_json::from_value::<Multiplexer>(saved).unwrap(), one);
    }
    assert_eq!(Multiplexer::Hc.refusal("Herdr is missing."), "Herdr is missing. Choose Terminal in Settings, Tasks.");
    assert_eq!(Multiplexer::Terminal.refusal("No terminal."), "No terminal.");
}

/// The fields are those of `Terminal` in `schema/hc.openrpc.json` of herdr-core 0.1.23.
#[test]
fn a_terminal_of_hc_gives_the_state() {
    let live = |status: serde_json::Value| json!({"address": "t7", "state": "live", "exit_code": null, "reason": null, "status": status});
    let claude = |terminal: &serde_json::Value, seen, late| state_in_hc(RunAgent::ClaudeCode, terminal, seen, late);
    for (status, want) in [
        (json!({"state": "working", "app": "claude-code"}), RunState::Working),
        (json!({"state": "blocked", "kind": "permission"}), RunState::NeedsYou(Wait::Permission)),
        (json!({"state": "blocked", "kind": null}), RunState::NeedsYou(Wait::Other)),
        (json!({"state": "done"}), RunState::YourTurn),
        (json!({"state": "error", "msg": "x"}), RunState::Failed),
    ] {
        assert_eq!(claude(&live(status.clone()), true, true), want, "{status}");
    }
    let silent = live(json!(null));
    assert_eq!(claude(&silent, false, false), RunState::Starting);
    assert_eq!(claude(&silent, false, true), RunState::Running, "it does not claim that the agent needs you");
    assert_eq!(state_in_hc(RunAgent::Codex, &silent, false, false), RunState::Running);

    let ended = |reason: &str, code: Option<i64>| json!({"state": "finished", "reason": reason, "exit_code": code, "status": null});
    for (agent, terminal, want) in [
        (RunAgent::Dsh, ended("exited", Some(0)), RunState::Finished),
        (RunAgent::Dsh, ended("exited", Some(2)), RunState::Broken),
        (RunAgent::Dsh, ended("holder_lost", None), RunState::Broken),
        (RunAgent::Codex, ended("exited", Some(0)), RunState::Ended),
        (RunAgent::Codex, ended("server_stop", None), RunState::Ended),
        (RunAgent::Codex, ended("killed", Some(1)), RunState::Closed),
    ] {
        assert_eq!(state_in_hc(agent, &terminal, true, true), want, "{terminal}");
    }
}
