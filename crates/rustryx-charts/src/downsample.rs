//! Long series and live ones (not in upstream's charts, which draw the rows they are
//! given): [`lttb`] and [`downsample`] keep the shape of a series in far fewer points, and
//! [`SeriesBuffer`] is a series that grows a point at a time.
//!
//! An equity curve of fifty thousand ticks drawn into a plot six hundred pixels wide puts
//! eighty points in every pixel column. Largest-Triangle-Three-Buckets (Sveinn Steinarsson,
//! 2013) picks, for each of `n` buckets, the point that makes the largest triangle with the
//! point picked before it and the mean of the bucket after it, which keeps the peaks and
//! troughs an average would flatten. A chart does it itself with [`crate::Chart::max_points`].

use std::collections::VecDeque;
use std::rc::Rc;

use crate::Datum;

/// The indexes of the points to keep so that at most `threshold` remain, by
/// Largest-Triangle-Three-Buckets: always the first and the last, and one from each bucket
/// between them. `points` are `(x, y)` in drawing order; with `threshold` under 3, or no
/// more points than it, every index is kept.
pub fn lttb(points: &[(f64, f64)], threshold: usize) -> Vec<usize> {
    let len = points.len();
    if threshold >= len || threshold < 3 {
        return (0..len).collect();
    }
    let mut kept = Vec::with_capacity(threshold);
    kept.push(0);
    // The points between the first and the last, split into `threshold - 2` buckets.
    let every = (len - 2) as f64 / (threshold - 2) as f64;
    let mut previous = 0;
    for bucket in 0..threshold - 2 {
        let start = (bucket as f64 * every).floor() as usize + 1;
        let end = (((bucket + 1) as f64 * every).floor() as usize + 1).min(len - 1);
        // The mean of the next bucket (the last point, after the last bucket).
        let next_end = (((bucket + 2) as f64 * every).floor() as usize + 1).min(len);
        let next = &points[end..next_end.max(end + 1).min(len)];
        let count = next.len().max(1) as f64;
        let mean_x = next.iter().map(|p| p.0).sum::<f64>() / count;
        let mean_y = next.iter().map(|p| p.1).sum::<f64>() / count;
        let (ax, ay) = points[previous];
        let mut best = start;
        let mut best_area = -1.;
        for (offset, &(x, y)) in points[start..end].iter().enumerate() {
            let area = ((ax - mean_x) * (y - ay) - (ax - x) * (mean_y - ay)).abs();
            if area > best_area {
                best_area = area;
                best = start + offset;
            }
        }
        kept.push(best);
        previous = best;
    }
    kept.push(len - 1);
    kept
}

/// `data` in at most about `max_points` rows that keep each series' shape: the rows
/// [`lttb`] picks for any of `y_keys`, in their order. A row's x is its `x_key` when that
/// is a number, else its place in `data` (categories, dates as text). A series' gaps stay
/// gaps: a row whose value is missing or not finite is kept where a run of them begins
/// and ends. With several keys the result can hold up to `max_points` rows for each.
///
/// Returns `data` itself, the same `Rc`, when it is already short enough.
pub fn downsample(
    data: &Rc<[Datum]>,
    x_key: &str,
    y_keys: &[&str],
    max_points: usize,
) -> Rc<[Datum]> {
    if data.len() <= max_points || max_points < 3 || y_keys.is_empty() {
        return data.clone();
    }
    let mut keep = vec![false; data.len()];
    for key in y_keys {
        // Each run of finite values is a line of its own; the rows around it are its gaps.
        let finite: Vec<Option<(f64, f64)>> = data
            .iter()
            .enumerate()
            .map(|(index, row)| {
                row.finite(key)
                    .map(|y| (row.finite(x_key).unwrap_or(index as f64), y))
            })
            .collect();
        let drawn = finite.iter().flatten().count().max(1);
        let mut start = 0;
        while start < finite.len() {
            if finite[start].is_none() {
                // A gap's first and last rows keep it a gap.
                let end = (start..finite.len())
                    .find(|&i| finite[i].is_some())
                    .unwrap_or(finite.len());
                keep[start] = true;
                keep[end - 1] = true;
                start = end;
                continue;
            }
            let end = (start..finite.len())
                .find(|&i| finite[i].is_none())
                .unwrap_or(finite.len());
            let run: Vec<(f64, f64)> = finite[start..end].iter().flatten().copied().collect();
            // Each run gets its share of the points, and never fewer than three.
            let share = (max_points * run.len()).div_ceil(drawn).max(3);
            for index in lttb(&run, share) {
                keep[start + index] = true;
            }
            start = end;
        }
    }
    data.iter()
        .zip(&keep)
        .filter(|(_, keep)| **keep)
        .map(|(row, _)| row.clone())
        .collect()
}

/// A series that grows: rows are appended (a tick, a WebSocket frame) and, with a
/// capacity, the oldest leave as new ones arrive. [`Self::rows`] is the chart's data, the
/// same `Rc` until the next change, so a chart given unchanged rows keeps its layout.
#[derive(Clone, Debug, Default)]
pub struct SeriesBuffer {
    rows: VecDeque<Datum>,
    capacity: Option<usize>,
    shared: Option<Rc<[Datum]>>,
}

impl SeriesBuffer {
    /// An empty series that keeps every row.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty series that keeps its last `capacity` rows (at least one).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: Some(capacity.max(1)),
            ..Self::default()
        }
    }

    /// Appends a row, dropping the oldest when the series is full.
    pub fn push(&mut self, row: Datum) {
        if self
            .capacity
            .is_some_and(|capacity| self.rows.len() >= capacity)
        {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
        self.shared = None;
    }

    /// Appends rows in order.
    pub fn extend(&mut self, rows: impl IntoIterator<Item = Datum>) {
        for row in rows {
            self.push(row);
        }
    }

    /// Replaces the last row: a candle or a bucket that is still filling.
    pub fn replace_last(&mut self, row: Datum) {
        self.rows.pop_back();
        self.rows.push_back(row);
        self.shared = None;
    }

    /// Removes every row.
    pub fn clear(&mut self) {
        self.rows.clear();
        self.shared = None;
    }

    /// How many rows it holds.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The last row.
    pub fn last(&self) -> Option<&Datum> {
        self.rows.back()
    }

    /// The rows as a chart's data: built on the first call after a change and shared
    /// until the next one. A row is a pointer, so building copies no values.
    pub fn rows(&mut self) -> Rc<[Datum]> {
        self.shared
            .get_or_insert_with(|| self.rows.iter().cloned().collect())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datum;

    fn wave(len: usize) -> Vec<(f64, f64)> {
        (0..len)
            .map(|i| (i as f64, (i as f64 / 9.).sin() * 100.))
            .collect()
    }

    #[test]
    fn lttb_keeps_the_ends_the_order_and_the_count() {
        let points = wave(5000);
        let kept = lttb(&points, 400);
        assert_eq!(kept.len(), 400);
        assert_eq!(kept[0], 0);
        assert_eq!(kept[399], 4999);
        assert!(
            kept.windows(2).all(|pair| pair[0] < pair[1]),
            "in order, no repeats"
        );
    }

    #[test]
    fn lttb_keeps_a_spike_an_average_would_lose() {
        let mut points: Vec<(f64, f64)> = (0..1000).map(|i| (i as f64, 10.)).collect();
        points[437].1 = 900.;
        let kept = lttb(&points, 50);
        assert!(kept.contains(&437), "the spike is one of the fifty");
    }

    #[test]
    fn lttb_returns_short_series_whole() {
        assert_eq!(lttb(&wave(10), 10), (0..10).collect::<Vec<_>>());
        assert_eq!(lttb(&wave(10), 50), (0..10).collect::<Vec<_>>());
        assert_eq!(lttb(&wave(10), 2), (0..10).collect::<Vec<_>>());
        assert!(lttb(&[], 5).is_empty());
    }

    fn equity(len: usize) -> Rc<[Datum]> {
        (0..len)
            .map(|i| {
                datum! {
                    "t" => i as f64 * 1000.,
                    "equity" => 10_000. + (i as f64 / 40.).sin() * 500.,
                    "balance" => 10_000. + (i / 500) as f64 * 25.,
                }
            })
            .collect()
    }

    #[test]
    fn a_long_series_keeps_its_ends_and_about_the_points_asked() {
        let data = equity(20_000);
        let short = downsample(&data, "t", &["equity"], 600);
        assert!((590..=610).contains(&short.len()), "{}", short.len());
        assert_eq!(short[0].finite("t"), Some(0.));
        assert_eq!(short[short.len() - 1].finite("t"), Some(19_999_000.));
        // Rows are shared with the source, not copied.
        assert_eq!(short[0], data[0]);
    }

    #[test]
    fn several_series_keep_the_rows_any_of_them_needs() {
        let data = equity(20_000);
        let short = downsample(&data, "t", &["equity", "balance"], 600);
        assert!(short.len() >= 600 && short.len() <= 1200, "{}", short.len());
    }

    #[test]
    fn a_short_series_is_returned_as_it_is() {
        let data = equity(500);
        let same = downsample(&data, "t", &["equity"], 600);
        assert!(Rc::ptr_eq(&data, &same));
    }

    #[test]
    fn gaps_stay_gaps() {
        let data: Rc<[Datum]> = (0..3000)
            .map(|i| {
                if (1000..2000).contains(&i) {
                    datum! { "t" => i as f64 }
                } else {
                    datum! { "t" => i as f64, "v" => (i as f64 / 30.).sin() }
                }
            })
            .collect();
        let short = downsample(&data, "t", &["v"], 200);
        assert!(short.len() < 260, "{}", short.len());
        let missing: Vec<f64> = short
            .iter()
            .filter(|row| row.finite("v").is_none())
            .filter_map(|row| row.finite("t"))
            .collect();
        assert_eq!(missing, [1000., 1999.], "the gap keeps its two ends");
        // The rows beside the gap are the runs' own ends.
        assert!(short.iter().any(|row| row.finite("t") == Some(999.)));
        assert!(short.iter().any(|row| row.finite("t") == Some(2000.)));
    }

    #[test]
    fn text_on_the_x_axis_counts_rows() {
        let data: Rc<[Datum]> = (0..2000)
            .map(|i| datum! { "day" => format!("d{i}"), "v" => (i % 37) as f64 })
            .collect();
        let short = downsample(&data, "day", &["v"], 100);
        assert!((95..=105).contains(&short.len()), "{}", short.len());
        assert_eq!(short[0].string("day").as_ref(), "d0");
    }

    #[test]
    fn a_buffer_shares_its_rows_until_it_changes_and_drops_the_oldest_when_full() {
        let mut buffer = SeriesBuffer::with_capacity(3);
        assert!(buffer.is_empty());
        buffer.extend((0..3).map(|i| datum! { "t" => i }));
        let rows = buffer.rows();
        assert!(
            Rc::ptr_eq(&rows, &buffer.rows()),
            "unchanged: the same rows"
        );
        assert_eq!(rows.len(), 3);

        buffer.push(datum! { "t" => 3 });
        let next = buffer.rows();
        assert!(!Rc::ptr_eq(&rows, &next));
        assert_eq!(buffer.len(), 3);
        assert_eq!(next[0].finite("t"), Some(1.), "the oldest row left");
        assert_eq!(buffer.last().and_then(|row| row.finite("t")), Some(3.));

        buffer.replace_last(datum! { "t" => 30 });
        assert_eq!(buffer.rows()[2].finite("t"), Some(30.));
        buffer.clear();
        assert!(buffer.rows().is_empty());

        let mut unbounded = SeriesBuffer::new();
        unbounded.extend((0..1000).map(|i| datum! { "t" => i }));
        assert_eq!(unbounded.len(), 1000);
    }
}
