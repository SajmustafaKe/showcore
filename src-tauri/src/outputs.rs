//! Decides which output windows should exist for a set of monitors. Pure, so it is unit-tested;
//! `main.rs` turns plans into real windows.

#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    /// Cover this monitor (physical pixels).
    Fullscreen(MonitorInfo),
    /// Ordinary window, used when there is no second screen to project on.
    Preview,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutputPlan {
    /// Derived from monitor geometry so it stays stable when other monitors come and go.
    pub label: String,
    pub placement: Placement,
}

pub const LABEL_PREFIX: &str = "output-";

/// One fullscreen output per monitor except the operator's. With a single monitor, one preview window.
pub fn plan(monitors: &[MonitorInfo], operator: usize) -> Vec<OutputPlan> {
    if monitors.len() <= 1 {
        return vec![OutputPlan {
            label: format!("{LABEL_PREFIX}preview"),
            placement: Placement::Preview,
        }];
    }
    monitors
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != operator)
        .map(|(_, m)| OutputPlan {
            label: format!("{LABEL_PREFIX}{}_{}", m.x, m.y),
            placement: Placement::Fullscreen(m.clone()),
        })
        .collect()
}

/// Index of the monitor the operator window is on, matched by origin; falls back to 0.
pub fn operator_index(monitors: &[MonitorInfo], window_monitor: Option<&MonitorInfo>) -> usize {
    window_monitor
        .and_then(|w| monitors.iter().position(|m| m.x == w.x && m.y == w.y))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(x: i32, y: i32) -> MonitorInfo {
        MonitorInfo {
            x,
            y,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn single_monitor_gets_a_preview_window_not_fullscreen() {
        let plans = plan(&[mon(0, 0)], 0);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].placement, Placement::Preview);
    }

    #[test]
    fn no_monitors_reported_still_gets_a_preview() {
        assert_eq!(plan(&[], 0)[0].placement, Placement::Preview);
    }

    #[test]
    fn every_monitor_except_the_operators_is_covered() {
        let ms = [mon(0, 0), mon(1920, 0), mon(-1920, 0)];
        let plans = plan(&ms, 0);
        assert_eq!(plans.len(), 2);
        assert!(
            plans
                .iter()
                .all(|p| matches!(p.placement, Placement::Fullscreen(_)))
        );
        assert_eq!(plans[0].label, "output-1920_0");
        assert_eq!(plans[1].label, "output--1920_0");
    }

    #[test]
    fn operator_on_the_second_monitor_leaves_the_first_for_output() {
        let ms = [mon(0, 0), mon(1920, 0)];
        let plans = plan(&ms, 1);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].placement, Placement::Fullscreen(mon(0, 0)));
    }

    #[test]
    fn labels_survive_another_monitor_being_unplugged() {
        let before = plan(&[mon(0, 0), mon(1920, 0), mon(3840, 0)], 0);
        let after = plan(&[mon(0, 0), mon(3840, 0)], 0);
        assert!(before.iter().any(|p| p.label == after[0].label));
    }

    #[test]
    fn operator_monitor_is_found_by_origin() {
        let ms = [mon(0, 0), mon(1920, 0)];
        assert_eq!(operator_index(&ms, Some(&mon(1920, 0))), 1);
        assert_eq!(operator_index(&ms, Some(&mon(5000, 5000))), 0);
        assert_eq!(operator_index(&ms, None), 0);
    }
}
