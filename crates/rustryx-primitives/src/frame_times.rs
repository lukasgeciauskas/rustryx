//! Frame times by phase: what each frame a window drew cost, from GPUI's profiler (the
//! `profiler` feature). For measuring an app, not for shipping in it: the feature makes
//! GPUI record every frame.
//!
//! A frame is `Window::draw` and then the present. The draw has three phases: rendering the
//! views into elements and asking for their layout, computing the layout and prepainting,
//! and painting into the scene. The present hands the scene to the platform's renderer.
//!
//! ```no_run
//! # use std::time::Duration;
//! # fn start(cx: &mut gpui::App) {
//! // One line every five seconds in which frames were drawn.
//! rustryx_primitives::frame_times::log_to("frames.log".into(), Duration::from_secs(5), cx);
//! # }
//! ```

use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, FrameEvent, FrameTimingCollector};

/// How one phase's time spread over the frames of a report.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    /// The middle frame's time.
    pub median: Duration,
    /// The slowest frame's time.
    pub worst: Duration,
    /// All the frames' time together.
    pub total: Duration,
}

impl Spread {
    fn of(mut times: Vec<Duration>) -> Self {
        if times.is_empty() {
            return Self::default();
        }
        times.sort();
        Self {
            median: times[(times.len() - 1) / 2],
            worst: times[times.len() - 1],
            total: times.iter().sum(),
        }
    }
}

/// The frames drawn since the last report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// How many frames were drawn.
    pub frames: usize,
    /// `Window::draw`, whole: the three phases below.
    pub draw: Spread,
    /// Rendering views into elements and requesting their layout.
    pub render: Spread,
    /// Computing layout and prepainting the elements.
    pub layout: Spread,
    /// Painting the elements into the scene.
    pub paint: Spread,
    /// Handing the scene to the platform's renderer.
    pub present: Spread,
}

impl Report {
    /// The report on one line: `7 frames: draw 3.1 ms (render 1.2, layout 1.4, paint 0.5),
    /// present 0.4 ms; worst draw 3.9 ms`. Medians, in milliseconds.
    pub fn line(&self) -> String {
        let ms = |d: Duration| format!("{:.2}", d.as_secs_f64() * 1000.);
        format!(
            "{} frames: draw {} ms (render {}, layout {}, paint {}), present {} ms; worst draw {} ms, worst present {} ms",
            self.frames,
            ms(self.draw.median),
            ms(self.render.median),
            ms(self.layout.median),
            ms(self.paint.median),
            ms(self.present.median),
            ms(self.draw.worst),
            ms(self.present.worst),
        )
    }
}

/// Collects the frames GPUI draws from the moment it is started.
pub struct FrameTimes {
    collector: FrameTimingCollector,
}

impl FrameTimes {
    /// Turns GPUI's frame recording on and starts collecting.
    pub fn start() -> Self {
        gpui::set_trace_enabled(true);
        Self {
            collector: FrameTimingCollector::new(),
        }
    }

    /// The frames drawn since the last report (or since the start).
    pub fn report(&mut self) -> Report {
        let mut draw = Vec::new();
        let mut render = Vec::new();
        let mut layout = Vec::new();
        let mut paint = Vec::new();
        let mut present = Vec::new();
        for event in self.collector.collect_unseen() {
            match event {
                FrameEvent::Draw(frame) => {
                    draw.push(frame.draw_duration());
                    render.push(frame.phases.request_layout);
                    layout.push(frame.phases.prepaint);
                    paint.push(frame.phases.paint);
                }
                FrameEvent::Present(presented) => present.push(presented.present_duration()),
            }
        }
        Report {
            frames: draw.len(),
            draw: Spread::of(draw),
            render: Spread::of(render),
            layout: Spread::of(layout),
            paint: Spread::of(paint),
            present: Spread::of(present),
        }
    }
}

/// Appends a [`Report::line`] to the file at `path` every `interval` in which frames were
/// drawn, for as long as the app runs.
pub fn log_to(path: PathBuf, interval: Duration, cx: &mut App) {
    let mut times = FrameTimes::start();
    let timer = cx.background_executor().clone();
    cx.spawn(async move |_| {
        loop {
            timer.timer(interval).await;
            let report = times.report();
            if report.frames == 0 {
                continue;
            }
            use std::io::Write as _;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = writeln!(file, "{}", report.line());
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spread_is_the_median_the_worst_and_the_sum() {
        let ms = Duration::from_millis;
        let spread = Spread::of(vec![ms(5), ms(1), ms(3), ms(9)]);
        assert_eq!(spread.median, ms(3));
        assert_eq!(spread.worst, ms(9));
        assert_eq!(spread.total, ms(18));
        assert_eq!(Spread::of(Vec::new()), Spread::default());
    }
}
