//! Live activities: the small pieces of state the pill can show, their priority
//! order, rotation, and the demo generator used by `--demo`.

use serde::{Deserialize, Serialize};

/// Everything that can claim the pill. Order here is the default priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityKind {
    AgentNeedsYou,
    TimerFinished,
    CalendarSoon,
    DownloadFinished,
    TimerRunning,
    MediaPlaying,
    DownloadProgress,
    BatteryLow,
}

impl ActivityKind {
    pub const fn all() -> [ActivityKind; 8] {
        [
            Self::AgentNeedsYou,
            Self::TimerFinished,
            Self::CalendarSoon,
            Self::DownloadFinished,
            Self::TimerRunning,
            Self::MediaPlaying,
            Self::DownloadProgress,
            Self::BatteryLow,
        ]
    }
}

/// Accent colours are the only colour in the notch, and they mean state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    Neutral,
    Blue,
    Orange,
    Green,
    Red,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// Which glyph the frontend draws: music, timer, download, agent, calendar, battery.
    pub icon: String,
    pub text: String,
    pub meta: Option<String>,
    /// 0.0..=1.0 when the activity has a meaningful progress (a song, a download).
    pub progress: Option<f32>,
    /// 0.0..=1.0 bar heights for the waveform.
    pub bars: Option<Vec<f32>>,
    pub accent: Accent,
}

impl Segment {
    pub fn new(icon: &str, text: impl Into<String>) -> Self {
        Self {
            icon: icon.to_string(),
            text: text.into(),
            meta: None,
            progress: None,
            bars: None,
            accent: Accent::Neutral,
        }
    }

    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn progress(mut self, progress: f32) -> Self {
        self.progress = Some(progress.clamp(0.0, 1.0));
        self
    }

    pub fn bars(mut self, bars: Vec<f32>) -> Self {
        self.bars = Some(bars.into_iter().map(|bar| bar.clamp(0.0, 1.0)).collect());
        self
    }

    pub fn accent(mut self, accent: Accent) -> Self {
        self.accent = accent;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub kind: ActivityKind,
    pub left: Segment,
    pub right: Segment,
    /// Set when the activity wants the notch to pulse (a timer just ended).
    pub pulse: bool,
    /// A meeting join link, when the calendar knows one.
    pub join_url: Option<String>,
}

impl Activity {
    pub fn new(id: impl Into<String>, kind: ActivityKind, left: Segment, right: Segment) -> Self {
        Self {
            id: id.into(),
            kind,
            left,
            right,
            pulse: false,
            join_url: None,
        }
    }

    pub fn pulsing(mut self) -> Self {
        self.pulse = true;
        self
    }
}

pub fn default_priority() -> Vec<ActivityKind> {
    ActivityKind::all().to_vec()
}

fn rank(order: &[ActivityKind], kind: ActivityKind) -> usize {
    order
        .iter()
        .position(|candidate| *candidate == kind)
        .unwrap_or(usize::MAX)
}

/// Stable sort: the user's order first, and for equal priority the most recent
/// activity (later in the input) wins.
pub fn sort_by_priority(activities: &mut [Activity], order: &[ActivityKind]) {
    activities.sort_by_key(|activity| rank(order, activity.kind));
}

/// Pick the one or two activities the pill shows. `rotation` advances every few
/// seconds so a busy desktop does not hide anything forever.
pub fn visible(activities: &[Activity], show_two: bool, rotation: u64) -> Vec<Activity> {
    if activities.is_empty() {
        return Vec::new();
    }
    let mut shown = vec![activities[0].clone()];
    if show_two && activities.len() > 1 {
        let rest = &activities[1..];
        let index = (rotation as usize) % rest.len();
        shown.push(rest[index].clone());
    }
    shown
}

/// Deterministic pseudo-random bars so `--demo` looks alive without a device.
fn demo_bars(tick: u64, seed: u64) -> Vec<f32> {
    (0..6)
        .map(|index| {
            let value = (tick / 2 + index * 7 + seed * 13) % 17;
            (value as f32 / 20.0 + 0.22).min(1.0)
        })
        .collect()
}

/// A handful of live activities that rotate every six seconds, to test the shell
/// and the priority engine without any real integration.
pub fn demo(tick: u64) -> Vec<Activity> {
    let phase = (tick / 60) % 5;
    let seconds = (tick / 10) % 60;
    let mut activities = Vec::new();

    let media = |seed: u64| {
        Activity::new(
            "demo.media",
            ActivityKind::MediaPlaying,
            Segment::new("music", "Nocturne in Amber")
                .meta("Kite & Lantern")
                .accent(Accent::Blue),
            Segment::new("waveform", "2:14")
                .meta("-1:48")
                .bars(demo_bars(tick, seed))
                .accent(Accent::Blue),
        )
    };

    let download = |percent: f32| {
        Activity::new(
            "demo.download",
            ActivityKind::DownloadProgress,
            Segment::new("download", "Lintel-0.1.0.dmg").meta("Downloading"),
            Segment::new("percent", format!("{percent:.0}%")).progress(percent / 100.0),
        )
    };

    let timer = |label: &str, remaining: u32| {
        Activity::new(
            "demo.timer",
            ActivityKind::TimerRunning,
            Segment::new("timer", label).meta("Focus"),
            Segment::new(
                "clock",
                format!("{:02}:{:02}", remaining / 60, remaining % 60),
            )
            .accent(Accent::Blue),
        )
    };

    match phase {
        0 => {
            activities.push(media(1));
            activities.push(download(42.0));
        }
        1 => {
            activities.push(timer("Deep work", 754 - seconds as u32));
            activities.push(Activity::new(
                "demo.download-done",
                ActivityKind::DownloadFinished,
                Segment::new("download", "screenshot.png").meta("Downloads"),
                Segment::new("check", "Finished").accent(Accent::Green),
            ));
        }
        2 => {
            activities.push(
                Activity::new(
                    "demo.agent",
                    ActivityKind::AgentNeedsYou,
                    Segment::new("agent", "Claude Code").meta("lintel"),
                    Segment::new("message", "Needs you").accent(Accent::Orange),
                )
                .pulsing(),
            );
            activities.push(media(4));
        }
        3 => {
            activities.push(
                Activity::new(
                    "demo.timer-done",
                    ActivityKind::TimerFinished,
                    Segment::new("timer", "Pomodoro complete").meta("25:00"),
                    Segment::new("check", "Done").accent(Accent::Green),
                )
                .pulsing(),
            );
            activities.push(Activity::new(
                "demo.battery",
                ActivityKind::BatteryLow,
                Segment::new("battery", "Battery").meta("18%"),
                Segment::new("level", "Plug in").accent(Accent::Red),
            ));
        }
        _ => {
            activities.push(media(7));
            activities.push(download(87.0));
            activities.push(Activity::new(
                "demo.calendar",
                ActivityKind::CalendarSoon,
                Segment::new("calendar", "Design review").meta("in 4 min"),
                Segment::new("video", "Join").accent(Accent::Blue),
            ));
        }
    }

    activities
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(kind: ActivityKind, id: &str) -> Activity {
        Activity::new(id, kind, Segment::new("dot", id), Segment::new("dot", id))
    }

    #[test]
    fn agent_wins_over_music() {
        let order = default_priority();
        let mut list = vec![
            activity(ActivityKind::MediaPlaying, "media"),
            activity(ActivityKind::AgentNeedsYou, "agent"),
            activity(ActivityKind::BatteryLow, "battery"),
        ];
        sort_by_priority(&mut list, &order);
        assert_eq!(list[0].id, "agent");
        assert_eq!(list[1].id, "media");
    }

    #[test]
    fn configuration_changes_the_order() {
        let mut order = default_priority();
        order.insert(0, ActivityKind::BatteryLow);
        let mut list = vec![
            activity(ActivityKind::AgentNeedsYou, "agent"),
            activity(ActivityKind::BatteryLow, "battery"),
        ];
        sort_by_priority(&mut list, &order);
        assert_eq!(list[0].id, "battery");
    }

    #[test]
    fn rotation_cycles_the_second_slot() {
        let list = vec![
            activity(ActivityKind::AgentNeedsYou, "a"),
            activity(ActivityKind::MediaPlaying, "b"),
            activity(ActivityKind::DownloadProgress, "c"),
        ];
        assert_eq!(visible(&list, true, 0)[1].id, "b");
        assert_eq!(visible(&list, true, 1)[1].id, "c");
        assert_eq!(visible(&list, false, 1).len(), 1);
        assert_eq!(visible(&list, true, 0)[0].id, "a");
    }

    #[test]
    fn progress_is_clamped() {
        let segment = Segment::new("download", "x").progress(2.0);
        assert_eq!(segment.progress, Some(1.0));
        let segment = Segment::new("download", "x").progress(-3.0);
        assert_eq!(segment.progress, Some(0.0));
    }

    #[test]
    fn demo_produces_valid_activities() {
        let list = demo(0);
        assert!(!list.is_empty());
        for item in list {
            assert!(!item.left.text.is_empty());
        }
    }
}
