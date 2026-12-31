use rune::Icon;
use xtstack_core::connectors::provider::Provider;

const fn carbon(name: &'static str, body: &'static str) -> Icon {
    Icon { name, view: 32.0, body }
}

pub static HOME: Icon = carbon(
    "carbon-home",
    r#"<path fill="currentColor" d="M16.6123,2.2138a1.01,1.01,0,0,0-1.2427,0L1,13.4194l1.2427,1.5717L4,13.6209V26a2.0041,2.0041,0,0,0,2,2H26a2.0037,2.0037,0,0,0,2-2V13.63L29.7573,15,31,13.4282ZM18,26H14V18h4Zm2,0V18a2.0023,2.0023,0,0,0-2-2H14a2.002,2.002,0,0,0-2,2v8H6V12.0615l10-7.79,10,7.8005V26Z"/>"#,
);

pub static WORK: Icon = carbon(
    "carbon-task",
    r#"<path fill="currentColor" d="M14 20.18 10.41 16.59 9 18 14 23 23 14 21.59 12.58 14 20.18z"/><path fill="currentColor" d="M25,5H22V4a2,2,0,0,0-2-2H12a2,2,0,0,0-2,2V5H7A2,2,0,0,0,5,7V28a2,2,0,0,0,2,2H25a2,2,0,0,0,2-2V7A2,2,0,0,0,25,5ZM12,4h8V8H12ZM25,28H7V7h3v3H22V7h3Z"/>"#,
);

pub static PRS: Icon = carbon(
    "carbon-pull-request",
    r#"<path fill="currentColor" d="m25,22.1421v-13.1421c0-2.2056-1.7944-4-4-4h-4.1719l2.5859-2.5859-1.4141-1.4141-5,5,5,5,1.4141-1.4141-2.5859-2.5859h4.1719c1.1028,0,2,.8975,2,2v13.1421c-1.7202.4473-3,1.9995-3,3.8579,0,2.2056,1.7944,4,4,4s4-1.7944,4-4c0-1.8584-1.2798-3.4106-3-3.8579Zm-1,5.8579c-1.1028,0-2-.8975-2-2s.8972-2,2-2,2,.8975,2,2-.8972,2-2,2Z"/><path fill="currentColor" d="m4,6c0,1.8584,1.2798,3.4106,3,3.8579v12.2842c-1.7202.447-3,1.9993-3,3.8579,0,2.2061,1.7944,4,4,4s4-1.7939,4-4c0-1.8586-1.2798-3.4109-3-3.8579v-12.2842c1.7202-.4473,3-1.9995,3-3.8579,0-2.2056-1.7944-4-4-4s-4,1.7944-4,4Zm6,20c0,1.1025-.897,2-2,2s-2-.8975-2-2c0-1.1025.897-2,2-2s2,.8975,2,2Zm0-20c0,1.103-.897,2-2,2s-2-.897-2-2c0-1.103.897-2,2-2s2,.897,2,2Z"/>"#,
);

pub static SPRINT: Icon = carbon(
    "carbon-roadmap",
    r#"<path fill="currentColor" d="M12,30H4a2.0023,2.0023,0,0,1-2-2V24a2.0023,2.0023,0,0,1,2-2h8a2.0023,2.0023,0,0,1,2,2v4A2.0023,2.0023,0,0,1,12,30ZM4,24v4h8V24Z"/><path fill="currentColor" d="M28,20H12a2.0023,2.0023,0,0,1-2-2V14a2.0023,2.0023,0,0,1,2-2H28a2.0023,2.0023,0,0,1,2,2v4A2.0023,2.0023,0,0,1,28,20ZM12,14v4H28V14Z"/><path fill="currentColor" d="M16,10H4A2.0023,2.0023,0,0,1,2,8V4A2.0023,2.0023,0,0,1,4,2H16a2.0023,2.0023,0,0,1,2,2V8A2.0023,2.0023,0,0,1,16,10ZM4,4V8H16V4Z"/>"#,
);

pub static QUERY: Icon = carbon(
    "carbon-search",
    r#"<path fill="currentColor" d="M29,27.5859l-7.5521-7.5521a11.0177,11.0177,0,1,0-1.4141,1.4141L27.5859,29ZM4,13a9,9,0,1,1,9,9A9.01,9.01,0,0,1,4,13Z"/>"#,
);

pub static SETTINGS: Icon = carbon(
    "carbon-settings",
    r#"<path fill="currentColor" d="M27,16.76c0-.25,0-.5,0-.76s0-.51,0-.77l1.92-1.68A2,2,0,0,0,29.3,11L26.94,7a2,2,0,0,0-1.73-1,2,2,0,0,0-.64.1l-2.43.82a11.35,11.35,0,0,0-1.31-.75l-.51-2.52a2,2,0,0,0-2-1.61H13.64a2,2,0,0,0-2,1.61l-.51,2.52a11.48,11.48,0,0,0-1.32.75L7.43,6.06A2,2,0,0,0,6.79,6,2,2,0,0,0,5.06,7L2.7,11a2,2,0,0,0,.41,2.51L5,15.24c0,.25,0,.5,0,.76s0,.51,0,.77L3.11,18.45A2,2,0,0,0,2.7,21L5.06,25a2,2,0,0,0,1.73,1,2,2,0,0,0,.64-.1l2.43-.82a11.35,11.35,0,0,0,1.31.75l.51,2.52a2,2,0,0,0,2,1.61h4.72a2,2,0,0,0,2-1.61l.51-2.52a11.48,11.48,0,0,0,1.32-.75l2.42.82a2,2,0,0,0,.64.1,2,2,0,0,0,1.73-1L29.3,21a2,2,0,0,0-.41-2.51ZM25.21,24l-3.43-1.16a8.86,8.86,0,0,1-2.71,1.57L18.36,28H13.64l-.71-3.55a9.36,9.36,0,0,1-2.7-1.57L6.79,24,4.43,20l2.72-2.4a8.9,8.9,0,0,1,0-3.13L4.43,12,6.79,8l3.43,1.16a8.86,8.86,0,0,1,2.71-1.57L13.64,4h4.72l.71,3.55a9.36,9.36,0,0,1,2.7,1.57L25.21,8,27.57,12l-2.72,2.4a8.9,8.9,0,0,1,0,3.13L27.57,20Z"/><path fill="currentColor" d="M16,22a6,6,0,1,1,6-6A5.94,5.94,0,0,1,16,22Zm0-10a3.91,3.91,0,0,0-4,4,3.91,3.91,0,0,0,4,4,3.91,3.91,0,0,0,4-4A3.91,3.91,0,0,0,16,12Z"/>"#,
);

pub static EXPAND: Icon = carbon(
    "carbon-side-panel--open",
    r#"<path fill="currentColor" d="M28,4H4C2.9,4,2,4.9,2,6v20c0,1.1,0.9,2,2,2h24c1.1,0,2-0.9,2-2V6C30,4.9,29.1,4,28,4z M10,26H4V6h6V26z M28,26H12v-9h10.2 l-3.6,3.6L20,22l6-6l-6-6l-1.4,1.4l3.6,3.6H12V6h16V26z"/>"#,
);

pub static COLLAPSE: Icon = carbon(
    "carbon-side-panel--close",
    r#"<path fill="currentColor" d="M28,4H4C2.9,4,2,4.9,2,6v20c0,1.1,0.9,2,2,2h24c1.1,0,2-0.9,2-2V6C30,4.9,29.1,4,28,4z M10,26H4V6h6V26z M28,15H17.8 l3.6-3.6L20,10l-6,6l6,6l1.4-1.4L17.8,17H28v9H12V6h16V15z"/>"#,
);

const fn glyph(name: &'static str, body: &'static str) -> Icon {
    Icon { name, view: 16.0, body }
}

pub static BACK: Icon = glyph(
    "xt-back",
    r#"<path d="M7 3L2 8L7 13M2.5 8H14" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static FILTER: Icon = glyph(
    "xt-filter",
    r#"<path d="M2 2.5H14L9.3 8.2V13.5L6.7 12V8.2Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
);

pub static COLUMNS: Icon = glyph(
    "xt-columns",
    r#"<rect x="2" y="2.5" width="12" height="11" rx="1.2" stroke="currentColor" stroke-width="1.4"/><path d="M6 2.5V13.5M10 2.5V13.5" stroke="currentColor" stroke-width="1.4"/>"#,
);

pub static PLUS: Icon = glyph("xt-plus", r#"<path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);

static AZURE_DEVOPS: Icon = Icon {
    name: "xt-azure-devops",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M0 8.877L2.247 5.91l8.405-3.416V.022l7.37 5.393L2.966 8.338v8.225L0 15.707zm24-4.45v14.651l-5.753 4.9-9.303-3.057v3.056l-5.978-7.416 15.057 1.798V5.415z"/>"#,
};

static GITHUB: Icon = glyph(
    "xt-github",
    r#"<path fill="currentColor" d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"/>"#,
);

static GITLAB: Icon = Icon {
    name: "xt-gitlab",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M23.6 9.593l-.034-.086L20.3.981a.851.851 0 0 0-.336-.405.875.875 0 0 0-1 .054.875.875 0 0 0-.29.44l-2.205 6.748H7.538L5.332 1.07a.857.857 0 0 0-.29-.441.875.875 0 0 0-1-.054.859.859 0 0 0-.336.405L.433 9.502l-.032.086a6.066 6.066 0 0 0 2.012 7.01l.011.009.03.021 4.976 3.727 2.462 1.863 1.5 1.132a1.009 1.009 0 0 0 1.219 0l1.5-1.132 2.461-1.863 5.006-3.749.013-.01a6.068 6.068 0 0 0 2.009-7.003z"/>"#,
};

static JIRA: Icon = Icon {
    name: "xt-jira",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M11.571 11.513H0a5.218 5.218 0 0 0 5.232 5.215h2.13v2.057A5.215 5.215 0 0 0 12.575 24V12.518a1.005 1.005 0 0 0-1.005-1.005zm5.723-5.756H5.736a5.215 5.215 0 0 0 5.215 5.214h2.129v2.058a5.218 5.218 0 0 0 5.215 5.214V6.758a1.001 1.001 0 0 0-1.001-1.001zM23.013 0H11.455a5.215 5.215 0 0 0 5.215 5.215h2.129v2.057A5.215 5.215 0 0 0 24 12.483V1.005A1.001 1.001 0 0 0 23.013 0z"/>"#,
};

/// The mark of a service, in one colour.
pub fn service_mark(provider: Provider) -> &'static Icon {
    match provider {
        Provider::AzureDevOps => &AZURE_DEVOPS,
        Provider::GitHub => &GITHUB,
        Provider::GitLab => &GITLAB,
        Provider::Jira => &JIRA,
    }
}

pub static CLOSE: Icon = glyph(
    "xt-close",
    r#"<path d="M3.5 3.5L12.5 12.5M12.5 3.5L3.5 12.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
);

pub static SYNC: Icon = glyph(
    "xt-sync",
    r#"<path d="M13.5 6.5A6 6 0 0 0 3.4 4.7M2.5 9.5A6 6 0 0 0 12.6 11.3" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><path d="M3.2 1.8V4.9H6.3M12.8 14.2V11.1H9.7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static BUG: Icon = glyph(
    "xt-bug",
    r#"<rect x="5" y="5" width="6" height="8" rx="3" stroke="currentColor" stroke-width="1.4"/><path d="M5 8H2.5M11 8H13.5M5.5 5.5L3.5 3.5M10.5 5.5L12.5 3.5M5 11L2.8 13M11 11L13.2 13M8 4V2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
);

pub static STORY: Icon = glyph(
    "xt-story",
    r#"<path d="M2.5 3.5C4.5 2.5 6.5 2.5 8 3.5C9.5 2.5 11.5 2.5 13.5 3.5V12.5C11.5 11.5 9.5 11.5 8 12.5C6.5 11.5 4.5 11.5 2.5 12.5Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 3.5V12.5" stroke="currentColor" stroke-width="1.4"/>"#,
);

pub static TASK: Icon = glyph(
    "xt-task",
    r#"<rect x="3" y="3" width="10" height="11" rx="1" stroke="currentColor" stroke-width="1.4"/><path d="M5.5 3V2.2C5.5 1.5 6 1 6.7 1H9.3C10 1 10.5 1.5 10.5 2.2V3M5.5 8.5L7.3 10.3L10.8 6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static FEATURE: Icon = glyph(
    "xt-feature",
    r#"<path d="M3.5 14V2M3.5 3H12.5L10.5 5.5L12.5 8H3.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static EPIC: Icon = glyph("xt-epic", r#"<path d="M9.5 1.5L3.5 9H8L6.5 14.5L12.5 7H8Z" fill="currentColor"/>"#);

pub static ISSUE: Icon = glyph(
    "xt-issue",
    r#"<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-width="1.4"/><path d="M8 4.5V9M8 11.2V11.7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
);

pub static TEST: Icon = glyph(
    "xt-test",
    r#"<path d="M6 1.5H10M6.5 1.5V6L3 12.5C2.7 13.1 3.1 14 3.8 14H12.2C12.9 14 13.3 13.1 13 12.5L9.5 6V1.5M4.8 10H11.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static STATUS_NEW: Icon = glyph(
    "xt-status-new",
    r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.4"/><path d="M8 5V11M5 8H11" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
);

pub static STATUS_ACTIVE: Icon = glyph(
    "xt-status-active",
    r#"<circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.4"/><path d="M8 2.5A5.5 5.5 0 0 1 8 13.5Z" fill="currentColor"/>"#,
);

pub static STATUS_RESOLVED: Icon = glyph(
    "xt-status-resolved",
    r#"<path d="M3 8.5L6.3 11.8L13 5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static STATUS_CLOSED: Icon = glyph(
    "xt-status-closed",
    r#"<circle cx="8" cy="8" r="5.8" stroke="currentColor" stroke-width="1.4"/><path d="M5 8.2L7.1 10.3L11 5.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static STATUS_REMOVED: Icon = glyph(
    "xt-status-removed",
    r#"<circle cx="8" cy="8" r="5.8" stroke="currentColor" stroke-width="1.4"/><path d="M5.5 5.5L10.5 10.5M10.5 5.5L5.5 10.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
);

pub static AUTO: Icon = glyph(
    "xt-auto-complete",
    r#"<circle cx="8" cy="8" r="5.8" stroke="currentColor" stroke-width="1.4"/><path d="M8 4.6V8.2L10.7 9.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static DRAFT: Icon = glyph(
    "xt-draft",
    r#"<path d="M10.6 2.2L13.8 5.4L5.5 13.7L2.2 14.2L2.7 10.9Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M9 3.8L12.2 7" stroke="currentColor" stroke-width="1.4"/>"#,
);

pub static COMMENT: Icon = glyph(
    "xt-comment",
    r#"<path d="M2.5 3.5H13.5V10.5H7L4 13V10.5H2.5Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>"#,
);

pub static BELL: Icon = glyph(
    "xt-bell",
    r#"<path d="M3.2 11.5C4.2 10.4 4.4 9.2 4.4 7.2C4.4 4.9 5.9 3.2 8 3.2C10.1 3.2 11.6 4.9 11.6 7.2C11.6 9.2 11.8 10.4 12.8 11.5Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 3.2V1.8M6.6 13.6C6.9 14.1 7.4 14.4 8 14.4C8.6 14.4 9.1 14.1 9.4 13.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
);

pub static WARNING: Icon = glyph(
    "xt-warning",
    r#"<path d="M8 1.8L14.7 13.4H1.3Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M8 5.6V9.5M8 11.3V11.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
);

pub static SEARCH: Icon = glyph(
    "xt-search",
    r#"<circle cx="7" cy="7" r="4.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M10.6 10.6L14 14" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static BOARD: Icon = glyph(
    "xt-board",
    r#"<path d="M8 1.8L10.9 6.6H5.1Z" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="4.4" cy="11.4" r="2.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><rect x="9" y="8.9" width="5" height="5" rx="1" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static REPOS: Icon = glyph(
    "xt-repos",
    r#"<circle cx="4" cy="3.4" r="1.7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="4" cy="12.6" r="1.7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><circle cx="12" cy="4.6" r="1.7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M4 5.1V10.9M12 6.3C12 9.4 4 8.2 4 10.9" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static GRID: Icon = glyph(
    "xt-grid",
    r#"<rect x="2" y="2" width="5" height="5" rx="1.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><rect x="9" y="2" width="5" height="5" rx="1.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><rect x="2" y="9" width="5" height="5" rx="1.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><rect x="9" y="9" width="5" height="5" rx="1.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static PAGE: Icon = glyph(
    "xt-page",
    r#"<path d="M3.5 1.8H9.8L12.5 4.5V14.2H3.5Z" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M6 8H10M6 10.8H10" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static PEOPLE: Icon = glyph(
    "xt-people",
    r#"<circle cx="6" cy="5" r="2.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M1.6 13.6C1.6 10.8 3.4 9.4 6 9.4C8.6 9.4 10.4 10.8 10.4 13.6M10.6 2.7A2.5 2.5 0 0 1 10.6 7.3M12.2 9.9C13.6 10.5 14.4 11.8 14.4 13.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

pub static KEYS: Icon = glyph(
    "xt-keys",
    r#"<rect x="1.5" y="4" width="13" height="8" rx="1.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/><path d="M4.4 6.8H4.5M7.2 6.8H7.3M10 6.8H10.1M5.4 9.4H10.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
);

/// The XionTech mark, traced from the landing page (viewBox 0 30 294 162).
/// The navy parts follow `currentColor`; the amber swoosh never changes.
/// A non-square, non-zero-origin viewBox is normalised into Rune's square icon box.
pub static XT_MARK: Icon = Icon {
    name: "xt-mark",
    view: 294.0,
    body: r##"<g transform="translate(0 36)"><path fill="currentColor" d="M8 188C37 177 78 150 120 110L168 152Q171 157 165 157L148 157L120 132C92 156 47 179 8 188Z"/><path fill="#F8C000" d="M91 74L117 74L140 99C168 75 205 54 249 44C214 59 178 85 140 123Z"/><path fill="currentColor" d="M216 62L239 58L239 155Q239 158 236 158L219 158Q216 158 216 155Z"/><path fill="currentColor" d="M193 79C216 58 253 41 294 37C265 44 244 54 236 61L216 66C207 70 200 74 193 79Z"/></g>"##,
};
