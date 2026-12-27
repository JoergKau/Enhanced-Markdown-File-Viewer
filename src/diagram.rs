//! Mermaid rendering that cannot freeze or crash the app.
//!
//! `mermaid-svg` runs without a time limit, and some Gantt charts keep it busy
//! for hours or make it fill the memory: a typo such as `3000000000d`, or
//! `excludes` that leave no working day. Those are rejected up front. All
//! other diagrams run on a worker thread, whose panics count as "cannot be
//! rendered" and which is abandoned after [`TIMEOUT`].

use mermaid_svg::ast::{Diagram, GanttDiagram, TaskEnd, TaskStart};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Diagrams that take longer are shown as source code.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// Workers running at once. Abandoned workers count as well, so they can never
/// occupy the whole machine.
const MAX_WORKERS: usize = 4;
static WORKERS: AtomicUsize = AtomicUsize::new(0);

/// Longest time span of a Gantt chart, in years.
const MAX_GANTT_YEARS: f64 = 100.0;

/// Starts rendering `source` and passes the SVG through `finish` on the worker
/// thread. `done` runs last. The receiver disconnects without a value if the
/// diagram cannot be rendered. Returns `None` while all workers are busy.
pub fn spawn<T: Send + 'static>(
    source: String,
    theme: mermaid_svg::Theme,
    finish: impl FnOnce(String) -> Option<T> + Send + 'static,
    done: impl FnOnce() + Send + 'static,
) -> Option<Receiver<T>> {
    let slot = Slot::take()?;
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        // Dropped in reverse order, also after a panic: first the sender, then
        // the wake-up call, then the slot.
        let _slot = slot;
        let _done = OnDrop(Some(done));
        let sender = sender;
        if let Some(result) = render(&source, &theme).and_then(finish) {
            let _ = sender.send(result);
        }
    });
    Some(receiver)
}

/// Renders `source` and waits for the result, at most [`TIMEOUT`].
pub fn render_blocking(source: &str, theme: mermaid_svg::Theme) -> Option<String> {
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        if let Some(result) = spawn(source.to_owned(), theme.clone(), Some, || {}) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            return result.recv_timeout(left).ok();
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct Slot;

impl Slot {
    fn take() -> Option<Self> {
        // Dropping the slot again undoes the increment.
        let running = WORKERS.fetch_add(1, Ordering::Relaxed);
        (running < MAX_WORKERS).then_some(Self)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        WORKERS.fetch_sub(1, Ordering::Relaxed);
    }
}

struct OnDrop<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        if let Some(run) = self.0.take() {
            run();
        }
    }
}

fn render(source: &str, theme: &mermaid_svg::Theme) -> Option<String> {
    if let Diagram::Gantt(chart) = mermaid_svg::parse(source).ok()?
        && !is_drawable(&chart)
    {
        return None;
    }
    mermaid_svg::render_with(source, theme).ok()
}

/// False for charts that the renderer would not finish in reasonable time.
fn is_drawable(chart: &GanttDiagram) -> bool {
    let mut days = 0.0;
    let mut years: Option<(i64, i64)> = None;
    for task in chart.sections.iter().flat_map(|section| &section.tasks) {
        let mut dates = Vec::new();
        if let TaskStart::Date(date) = &task.start {
            dates.push(date);
        }
        match &task.end {
            TaskEnd::Duration(length) => days += length.max(0.0),
            TaskEnd::Date(date) => dates.push(date),
            _ => {}
        }
        for date in dates {
            for number in date.split(|c: char| !c.is_ascii_digit()) {
                if number.len() > 4 {
                    return false;
                }
                if number.len() == 4
                    && let Ok(year) = number.parse::<i64>()
                {
                    let (first, last) = years.unwrap_or((year, year));
                    years = Some((first.min(year), last.max(year)));
                }
            }
        }
    }
    let span = years.map_or(0.0, |(first, last)| (last - first) as f64) + days / 365.0;
    // Also false for NaN.
    span <= MAX_GANTT_YEARS && has_working_day(chart)
}

/// False if `excludes` removes all seven weekdays: the renderer would look for
/// the next working day forever.
fn has_working_day(chart: &GanttDiagram) -> bool {
    const DAYS: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    let mut excluded = [false; 7];
    let words = chart
        .excludes
        .iter()
        .flat_map(|entry| entry.split(|c: char| !c.is_alphabetic()))
        .map(str::to_lowercase);
    for word in words {
        if word == "weekends" {
            let friday = chart
                .weekend
                .as_deref()
                .is_some_and(|day| day.trim().eq_ignore_ascii_case("friday"));
            excluded[5] = true;
            excluded[if friday { 4 } else { 6 }] = true;
        } else if let Some(day) = DAYS.iter().position(|day| *day == word) {
            excluded[day] = true;
        }
    }
    excluded.contains(&false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(source: &str) -> Option<String> {
        render(source, &mermaid_svg::Theme::default())
    }

    #[test]
    fn ordinary_charts_render() {
        for source in [
            "graph TD\n A-->B",
            "gantt\n title T\n section S\n a :a1, 2024-01-01, 30d\n b :after a1, 2w",
            "gantt\n excludes weekends\n section S\n a :a1, 2024-01-01, 2025-06-30",
            "gantt\n dateFormat HH:mm\n axisFormat %H:%M\n section S\n a :a1, 10:00, 30m",
        ] {
            assert!(svg(source).is_some(), "{source}");
        }
    }

    /// Each of these kept the renderer busy for seconds to forever.
    #[test]
    fn runaway_gantt_charts_are_rejected() {
        for source in [
            "gantt\n section S\n a :a1, 2024-01-01, 999999999999d",
            "gantt\n section S\n a :a1, 2024-01-01999999999999, 3d",
            "gantt\n section S\n a :a1, 0204-01-01, 3d\n b :b1, 2024-01-01, 3d",
            "gantt\n excludes weekends, monday, tuesday, wednesday, thursday, friday\n section S\n a :a1, 2024-01-01, 3d",
        ] {
            assert!(svg(source).is_none(), "{source}");
        }
    }

    #[test]
    fn a_panicking_worker_disconnects_and_frees_its_slot() {
        let result: Receiver<()> = loop {
            let worker = spawn(
                "graph TD\n A-->B".into(),
                mermaid_svg::Theme::default(),
                |_| panic!("expected by the test"),
                || {},
            );
            if let Some(result) = worker {
                break result;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(result.recv_timeout(TIMEOUT).is_err());
        assert!(render_blocking("graph TD\n A-->B", mermaid_svg::Theme::default()).is_some());
    }
}
