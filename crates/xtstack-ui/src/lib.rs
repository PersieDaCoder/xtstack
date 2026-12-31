mod accounts {
    pub mod accounts_state;
    pub mod accounts_view;
    pub mod add_account_view;
    mod service_words;
}

mod board {
    pub mod board_canvas;
    pub mod board_state;
    pub mod board_view;
    pub mod connector_lines;
    pub mod decision_cards_view;
}

mod data {
    pub mod live_pulse_state;
    pub mod pictures_state;
    pub mod read_queue_state;
    pub mod saved_drafts_state;
    pub mod write_queue_state;
}

mod home {
    pub mod home_row_cells;
    pub mod home_state;
    pub mod home_summary_view;
    pub mod home_view;
}

mod pull_requests {
    pub mod pr_activity_view;
    pub mod pr_comment_state;
    pub mod pr_comments_view;
    pub mod pr_contributors_state;
    pub mod pr_dialogs_view;
    pub mod pr_files_view;
    pub mod pr_filter_state;
    pub mod pr_list_view;
    pub mod pr_overview_view;
    pub mod pr_page_state;
    pub mod pr_review_state;
    pub mod pr_review_view;
    pub mod pr_status_view;
    pub mod pr_submit_state;
    pub mod pr_vote_view;
    pub mod repo_list_view;
}

mod query {
    pub mod query_state;
    pub mod query_view;
}

mod runs {
    pub mod runs_state;
    pub mod runs_view;
}

mod settings {
    pub mod app_update_state;
    pub mod appearance_state;
    pub mod settings_appearance_view;
    pub mod settings_runs_view;
    pub mod settings_state;
    pub mod settings_tables_view;
    pub mod settings_view;
}

mod shell {
    pub mod account_button_view;
    pub mod command_palette_state;
    pub mod command_palette_view;
    pub mod gui_commands;
    pub mod keyboard;
    pub mod navigation_state;
    pub mod notices_view;
    pub mod notifications_state;
    pub mod notifications_view;
    pub mod project_scope_state;
    pub mod project_tabs_state;
    pub mod project_tabs_view;
    pub mod read_errors_state;
    pub mod sidebar_view;
    pub mod split_panes_state;
    pub mod sync_view;
    pub mod urls;
    pub mod window_view;
    pub mod write_plan_view;
}

mod sprint {
    pub mod sprint_state;
    pub mod sprint_view;
}

mod tasks {
    pub mod selection_bar_view;
    pub mod start_task_state;
    pub mod start_task_view;
}

mod widgets {
    pub mod bot_icons;
    pub mod browse;
    pub mod buttons;
    pub mod controls;
    pub mod data_table;
    pub mod design_tokens;
    pub mod html_blocks;
    pub mod icons;
    pub mod prose_editor;
    pub mod rich_text;
    pub mod split_panes;
    pub mod theme;
    pub mod theme_fonts;
    pub mod theme_palettes;
    pub mod type_styles;
}

mod work_items {
    pub mod bulk_edit_state;
    pub mod bulk_edit_view;
    pub mod create_item_state;
    pub mod create_item_view;
    pub mod field_picker_state;
    pub mod field_picker_view;
    pub mod item_comments_state;
    pub mod item_comments_view;
    pub mod item_detail_view;
    pub mod item_draft_state;
    pub mod item_links_state;
    pub mod item_links_view;
    pub mod item_open_state;
    pub mod item_preview_view;
    pub mod item_save_state;
    pub mod item_save_view;
    pub mod text_diff;
    pub mod work_filter_state;
    pub mod work_filter_view;
    pub mod work_list_state;
    pub mod work_list_view;
}

pub mod app;
pub mod demo;

pub use demo::scenes;
pub use shell::window_view::{SIZE, TOP_H, VERSION, spec, view};
pub use widgets::bot_icons::BotKind;
pub use widgets::theme;
