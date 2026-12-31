const LISTS_EVERY: i64 = 2 * 60_000;
const DEEP_EVERY: i64 = 5 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    Lists,
    Deep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pace {
    lists: Option<i64>,
    deep: Option<i64>,
    hold: i64,
}

impl Pace {
    pub fn due(&self, now: i64) -> Option<Due> {
        let over = |last: Option<i64>, every: i64| last.is_none_or(|at| now - at >= every);
        if now < self.hold {
            None
        } else if over(self.deep, DEEP_EVERY) {
            Some(Due::Deep)
        } else {
            over(self.lists, LISTS_EVERY).then_some(Due::Lists)
        }
    }

    pub fn done(&mut self, what: Due, now: i64, retry_after: Option<u32>) {
        self.lists = Some(now);
        if what == Due::Deep {
            self.deep = Some(now);
        }
        self.hold = retry_after.map_or(0, |wait| now + i64::from(wait.min(3600)) * 1000);
    }

    /// The server asked to wait.
    pub fn is_held(&self, now: i64) -> bool {
        now < self.hold
    }

    pub fn next(&self) -> i64 {
        let next = |last: Option<i64>, every: i64| last.map_or(0, |at| at + every);
        next(self.lists, LISTS_EVERY).min(next(self.deep, DEEP_EVERY)).max(self.hold)
    }
}
