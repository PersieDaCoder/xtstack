//! The Mermaid text of each example diagram.

pub const XY: &str = r#"xychart-beta
    x-axis [Jan, Feb, Mar, Apr, May, Jun]
    y-axis "Merged" 0 --> 60
    bar "Merged" [22, 31, 28, 41, 46, 53]
    line "Goal" [25, 30, 35, 40, 45, 50]
"#;

pub const PIE: &str = r#"pie showData
    "Stories" : 38
    "Bugs" : 27
    "Tasks" : 21
    "Issues" : 14
"#;

pub const QUADRANT: &str = r#"quadrantChart
    x-axis Low effort --> High effort
    y-axis Low value --> High value
    quadrant-1 Plan
    quadrant-2 Do first
    quadrant-3 Later
    quadrant-4 Drop
    Search: [0.25, 0.82]
    Export: [0.68, 0.74]
    Themes: [0.32, 0.30]
    Import: [0.80, 0.22]
"#;

pub const FLOW: &str = r#"flowchart TD
    A([Pull request]) --> B{Checks pass?}
    B -->|yes| C[Ask for a review]
    B -->|no| D[Fix the build]
    D --> B
    C --> E{Approved?}
    E -->|yes| F([Merge])
    E -->|no| G[Answer the comments]
    G --> C
"#;

pub const SEQUENCE: &str = r#"sequenceDiagram
    actor U as User
    participant A as App
    participant S as Service
    participant D as Store
    U->>A: Save the item
    A->>+S: Send the change
    S->>D: Write the row
    D-->>S: New version
    alt the version is new
        S-->>A: Saved
    else someone was first
        S-->>-A: Conflict
    end
    A-->>U: Show the result
"#;

pub const STATE: &str = r#"stateDiagram-v2
    [*] --> New
    New --> Active : start
    Active --> Resolved : finish
    Resolved --> Active : send back
    Resolved --> Closed : accept
    New --> Removed : drop
    Closed --> [*]
    Removed --> [*]
"#;

pub const SANKEY: &str = r#"sankey-beta
Ideas,Accepted,42
Ideas,Dropped,18
Requests,Accepted,26
Requests,Dropped,9
Accepted,Built,51
Accepted,Waiting,17
Built,Released,44
Built,Sent back,7
"#;

pub const GIT: &str = r#"gitGraph
    commit id: "start"
    branch feature
    commit id: "view"
    commit id: "tests"
    checkout main
    commit id: "fix"
    merge feature tag: "v1.1"
    branch hotfix
    commit id: "patch"
    checkout main
    merge hotfix tag: "v1.1.1"
"#;

pub const JOURNEY: &str = r#"journey
    section Find
      Open the app: 4: Alex
      Search a room: 3: Alex, Robin
    section Book
      Pick a time: 5: Alex
      Invite people: 2: Alex, Robin
    section Use
      Join the room: 5: Robin
"#;

pub const BLOCK: &str = r#"block-beta
    columns 3
    web["Web app"] desktop["Desktop app"] cli["CLI"]
    api["Gateway"]:3
    rooms["Rooms"] bookings["Bookings"] mail["Mail"]
    store[("Store")]:3
"#;

pub const MIND: &str = r#"mindmap
  root((Release))
    Quality
      Tests
      Access
    People
      Reviewers
      Owners
    Delivery
      Build
      Notes
    Risks
      Data
"#;

pub const CLASS: &str = r#"classDiagram
    class Provider {
        <<trait>>
        +items() List
        +pulls() List
    }
    class Account {
        +String name
        +check() bool
    }
    class GitHub
    class GitLab
    Provider <|-- GitHub
    Provider <|-- GitLab
    Account "1" --> "many" Provider : opens
"#;

pub const ENTITY: &str = r#"erDiagram
    PROJECT ||--o{ ITEM : has
    PERSON ||--o{ ITEM : owns
    ITEM ||--o{ COMMENT : gets
    PROJECT {
        int id PK
        string name
    }
    ITEM {
        int id PK
        int project FK
        string title
    }
    PERSON {
        int id PK
        string mail
    }
    COMMENT {
        int id PK
        int item FK
    }
"#;

pub const REQUIREMENT: &str = r#"requirementDiagram
    requirement fast_start {
        id: R1
        text: Opens in one second
        risk: high
        verifymethod: test
    }
    functionalRequirement offline {
        id: R2
        text: Reads without a network
        risk: medium
        verifymethod: demonstration
    }
    element cache {
        type: module
    }
    cache - satisfies -> offline
    cache - satisfies -> fast_start
"#;

pub const CONTEXT: &str = r#"C4Context
    Person(dev, "Developer", "Reviews and ships")
    System(app, "Workbench", "Items and pull requests")
    System_Ext(git, "Code host", "Repositories")
    System_Ext(mail, "Mail", "Messages")
    Rel(dev, app, "Uses")
    Rel(app, git, "Reads and writes")
    Rel(app, mail, "Sends")
"#;

pub const GANTT: &str = r#"gantt
    dateFormat YYYY-MM-DD
    axisFormat %d %b
    section Design
    Sketches :done, a1, 2026-03-02, 5d
    Review :done, a2, after a1, 3d
    section Build
    Components :active, b1, after a2, 8d
    Screens :b2, after b1, 6d
    section Release
    Tests :crit, c1, after b1, 7d
    Version 1.0 :milestone, c2, after c1, 0d
"#;

pub const TIMELINE: &str = r#"timeline
    2023 : First sketch
    2024 : Desktop app : First users
    2025 : New design
    2026 : Agents : Four services
"#;
