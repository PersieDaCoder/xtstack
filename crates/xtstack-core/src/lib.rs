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
