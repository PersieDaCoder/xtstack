pub mod accounts {
    pub mod account_book;
    pub mod account_desk;
    pub mod check_access;
    pub mod credentials;
    pub mod probe_connections;
    pub mod session;
}

pub mod ado_http {
    pub mod cache;
    pub mod client;
    pub mod memo;
    pub mod raw_api;
    pub mod read_helpers;
    pub mod reuse;
    pub mod share;
}

pub mod connectors {
    pub mod azure_devops;
    pub mod connector;
    pub mod dispatch;
    pub mod github;
    mod github_client;
    mod github_forms;
    mod github_home;
    mod github_item_writes;
    mod github_items;
    mod github_pull_detail;
    mod github_pull_files;
    mod github_pull_writes;
    mod github_pulls;
    mod github_pulse;
    mod github_search;
    pub mod github_text;
    pub mod gitlab;
    mod gitlab_changes;
    mod gitlab_client;
    mod gitlab_home;
    mod gitlab_issues;
    mod gitlab_lists;
    mod gitlab_markdown;
    mod gitlab_merge_requests;
    mod gitlab_pickers;
    mod gitlab_pulse;
    mod gitlab_review;
    mod gitlab_text;
    mod gitlab_write_issues;
    mod gitlab_write_merge_requests;
    pub mod jira;
    mod jira_client;
    mod jira_fields;
    mod jira_form;
    mod jira_home;
    mod jira_plan;
    mod jira_pulse;
    mod jira_read;
    mod jira_sprint;
    mod jira_text;
    mod jira_write;
    pub mod provider;
    pub(crate) mod rest_client;
}

pub mod data {
    pub mod live_pulse;
    pub mod read_dispatch;
    pub mod read_snapshot;
    pub mod service_hook_events;
    pub mod write_dispatch;
    pub mod write_edits;
    pub mod write_errors;
}

pub mod home {
    pub mod home_data;
    pub mod home_events;
    pub mod home_schedule;
    pub mod home_view_model;
    pub mod read_home;
}

pub mod pull_requests {
    pub mod read_pr;
    pub mod read_pr_files;
    pub mod read_pr_lists;
    pub mod write_pr;
}

pub mod query {
    pub mod read_queries;
    pub mod wiql;
}

pub mod runs {
    pub mod project_folder;
    pub mod read_run_status;
    pub mod run_model;
}

pub mod settings {
    pub mod release_check;
}

pub mod shell {
    pub mod gui_protocol;
}

pub mod sprint {
    pub mod read_boards;
    pub mod read_sprints;
}

pub mod tasks {
    pub mod task_prompts;
}

pub mod storage {
    pub mod saved_settings;
    pub mod store;
    pub mod write_log;
}

pub mod work_items {
    pub mod read_item;
    pub mod read_item_form;
    pub mod read_item_lists;
    pub mod search_items;
    pub mod sync_items;
    pub mod write_item;
}

pub mod dates;
pub mod html;
pub mod model;
