//! The eight mascots. One `BotKind` names a queue of work on the board and on
//! the decision cards. Each mascot is a vector drawn on a 100 x 100 box, so it is sharp at any
//! size and scale.

use rune::{Color, El, LineCap, Shape, el};

use crate::widgets::design_tokens::Role;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BotKind {
    /// Pull requests that wait for your review.
    Reviewer,
    /// Your pull requests with comments to answer.
    Replier,
    /// Your pull requests with a failed check or a conflict.
    Fixer,
    /// Your pull requests that can merge.
    Lander,
    /// Your pull requests that wait for other people.
    Scout,
    /// Work items that are open after their pull requests merged.
    Backlog,
    /// Work items without hours or dates.
    Planner,
    /// Work items with something new.
    Builder,
}

type Eye = ([f32; 2], [f32; 2]);

const CLOUD: &str = "M12 27A24 24 0 1 1 60 27A24 24 0 1 1 12 27Z M46 27A22 22 0 1 1 90 27A22 22 0 1 1 46 27Z \
M1 60A23 23 0 1 1 47 60A23 23 0 1 1 1 60Z M55 58A22 22 0 1 1 99 58A22 22 0 1 1 55 58Z \
M29 71A24 24 0 1 1 77 71A24 24 0 1 1 29 71Z M24 50A27 27 0 1 1 78 50A27 27 0 1 1 24 50Z";
const ROUND: &str = "M2 50A48 48 0 1 1 98 50A48 48 0 1 1 2 50Z";
const DROPLET: &str = "M50 3C56 3 60 8 65 15C78 32 94 42 94 60A44 38 0 1 1 6 60C6 42 22 32 35 15C40 8 44 3 50 3Z";
const HEX_BLOCK: &str = "M13 22L43 7Q48 4 54 5L89 9Q96 10 96 17L95 74Q95 79 91 82L73 94Q68 98 62 97L11 92Q4 91 4 84L5 32Q5 26 13 22Z";
const BURST: &str = "M8 50A42 42 0 1 1 92 50A42 42 0 1 1 8 50Z M34 18A16 16 0 1 1 66 18A16 16 0 1 1 34 18Z \
M59 30A16 16 0 1 1 91 30A16 16 0 1 1 59 30Z M65 57A16 16 0 1 1 97 57A16 16 0 1 1 65 57Z \
M48 79A16 16 0 1 1 80 79A16 16 0 1 1 48 79Z M20 79A16 16 0 1 1 52 79A16 16 0 1 1 20 79Z \
M3 57A16 16 0 1 1 35 57A16 16 0 1 1 3 57Z M9 30A16 16 0 1 1 41 30A16 16 0 1 1 9 30Z";
const TRIANGLE: &str = "M50 4C56 4 60 8 63 14L95 78C99 87 95 93 87 94C62 98 38 98 13 94C5 93 1 87 5 78L37 14C40 8 44 4 50 4Z";

impl BotKind {
    pub const ALL: [BotKind; 8] = [
        BotKind::Reviewer,
        BotKind::Replier,
        BotKind::Fixer,
        BotKind::Lander,
        BotKind::Scout,
        BotKind::Backlog,
        BotKind::Planner,
        BotKind::Builder,
    ];

    pub fn role(self) -> Role {
        match self {
            BotKind::Reviewer => Role::Green,
            BotKind::Replier => Role::Purple,
            BotKind::Fixer => Role::Red,
            BotKind::Lander => Role::Pink,
            BotKind::Scout => Role::Blue,
            BotKind::Backlog => Role::Brown,
            BotKind::Planner => Role::Teal,
            BotKind::Builder => Role::Orange,
        }
    }

    /// The name of the queue.
    pub fn name(self) -> &'static str {
        match self {
            BotKind::Reviewer => "To review",
            BotKind::Replier => "To answer",
            BotKind::Fixer => "Blocked",
            BotKind::Lander => "Ready to merge",
            BotKind::Scout => "In review",
            BotKind::Backlog => "Still open",
            BotKind::Planner => "Plan gaps",
            BotKind::Builder => "Item news",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            BotKind::Reviewer => "reviewer",
            BotKind::Replier => "replier",
            BotKind::Fixer => "fixer",
            BotKind::Lander => "lander",
            BotKind::Scout => "scout",
            BotKind::Backlog => "backlog",
            BotKind::Planner => "planner",
            BotKind::Builder => "builder",
        }
    }

    /// The body as SVG path data and the two eyes, on a 100 x 100 box.
    fn figure(self) -> (&'static str, [Eye; 2]) {
        match self {
            BotKind::Reviewer | BotKind::Planner => (CLOUD, [([36.0, 40.0], [39.0, 58.0]), ([58.0, 39.0], [61.0, 57.0])]),
            BotKind::Replier => (DROPLET, [([54.0, 39.0], [56.0, 56.0]), ([75.0, 41.0], [77.0, 57.0])]),
            BotKind::Fixer => (BURST, [([38.0, 38.0], [40.0, 57.0]), ([59.0, 36.0], [61.0, 55.0])]),
            BotKind::Lander => (TRIANGLE, [([32.0, 62.0], [27.0, 78.0]), ([53.0, 63.0], [48.0, 79.0])]),
            BotKind::Scout | BotKind::Backlog => (ROUND, [([59.0, 54.0], [64.0, 71.0]), ([81.0, 42.0], [86.0, 58.0])]),
            BotKind::Builder => (HEX_BLOCK, [([25.0, 60.0], [26.0, 77.0]), ([45.0, 61.0], [46.0, 78.0])]),
        }
    }
}

pub fn mascot(kind: BotKind, size: f32) -> El {
    let (body, eyes) = kind.figure();
    let mut shape = Shape::new().view_box(100.0, 100.0).fill_svg(body, kind.role().solid());
    for (top, foot) in eyes {
        // Stroke widths stay in points, so the pill eyes take their width from the size.
        shape = shape.line(top, foot, size * 0.095, LineCap::Round, Color::WHITE);
    }
    el().size(size, size).shape(shape).a11y_hidden()
}
