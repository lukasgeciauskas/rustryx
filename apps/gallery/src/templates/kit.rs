//! Pieces several templates share: JavaScript's number formatting, demo toasts, and the
//! dashboards' chart legend swatch and tooltip card.

use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use rustryx::charts::{AxisPosition, ChartAxis, ReferenceLineOptions, SeriesDef, reference_line};
use rustryx::components::icon::IconSize;
use rustryx::components::layout::{SpacingStep, Stack, StackAlign};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{Text, TextColor, TextType};

use super::icons::{icon, solid24};

/// `Number.prototype.toLocaleString('en-US')` for a whole number: thousands separators.
pub fn locale_int(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    if n < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `Number.prototype.toFixed(digits)`.
pub fn to_fixed(n: f64, digits: usize) -> String {
    rustryx::theme::authoring::js::js_to_fixed(n, digits)
}

/// Upstream's `[{value, label}]` selector options.
pub fn selector_options(
    choices: &'static [(&'static str, &'static str)],
) -> Vec<rustryx::components::selector::SelectorOptionData> {
    choices
        .iter()
        .map(|(value, label)| {
            rustryx::components::selector::SelectorOptionData::new(*value).label(*label)
        })
        .collect()
}

/// `Intl.NumberFormat('en-US', {notation: 'compact', maximumFractionDigits: 1})`: the value
/// in thousands (K), millions (M), billions (B) or trillions (T), rounded half away from
/// zero on its shortest decimal digits to one decimal, as ICU does.
pub fn compact(value: f64) -> String {
    if !value.is_finite() {
        return rustryx::theme::authoring::js::js_number_to_string(value);
    }
    let negative = value < 0.;
    let text = rustryx::theme::authoring::js::js_number_to_string(value.abs());
    // The shortest decimal digits and where the point sits: value = 0.DIGITS x 10^point.
    let (mantissa, exponent) = match text.split_once('e') {
        Some((m, e)) => (m.to_string(), e.parse::<i32>().unwrap_or(0)),
        None => (text.clone(), 0),
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((&mantissa, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    let mut point = int.len() as i32 + exponent;
    while digits.len() > 1 && digits[0] == 0 {
        digits.remove(0);
        point -= 1;
    }
    // A value under one: zeros up to the ones place, so its places line up.
    if point < 1 {
        let pad = (1 - point) as usize;
        digits.splice(0..0, std::iter::repeat_n(0, pad));
        point = 1;
    }
    let level_of = |point: i32| ((point - 1).max(0) / 3).min(4);
    let mut level = level_of(point);
    loop {
        // The digits kept: the integer part at this level and one decimal.
        let keep = point - 3 * level + 1;
        let mut kept: Vec<u8> = (0..keep.max(0))
            .map(|i| digits.get(i as usize).copied().unwrap_or(0))
            .collect();
        let next = if keep < 0 {
            0
        } else {
            digits.get(keep as usize).copied().unwrap_or(0)
        };
        let mut whole_len = (point - 3 * level).max(0) as usize;
        if keep < 0 {
            kept.clear();
        }
        if next >= 5 {
            let mut i = kept.len();
            loop {
                if i == 0 {
                    kept.insert(0, 1);
                    whole_len += 1;
                    break;
                }
                i -= 1;
                if kept[i] == 9 {
                    kept[i] = 0;
                } else {
                    kept[i] += 1;
                    break;
                }
            }
        }
        if whole_len > 3 && level < 4 {
            level += 1;
            continue;
        }
        let tenths = kept
            .last()
            .copied()
            .filter(|_| kept.len() > whole_len)
            .unwrap_or(0);
        let whole: String = kept[..whole_len.min(kept.len())]
            .iter()
            .map(|d| char::from(b'0' + d))
            .collect();
        let whole = if whole.is_empty() {
            "0".to_string()
        } else {
            whole
        };
        let mut out = String::new();
        if negative && (whole != "0" || tenths != 0) {
            out.push('-');
        }
        out.push_str(&whole);
        if tenths != 0 {
            out.push('.');
            out.push(char::from(b'0' + tenths));
        }
        out.push_str(["", "K", "M", "B", "T"][level as usize]);
        return out;
    }
}

/// Upstream `showToast({body, uniqueID})`.
pub fn toast(
    body: impl Into<SharedString>,
    id: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    show_toast(ToastOptions::new(body).unique_id(id), window, cx);
}

/// A legend's square swatch: upstream `<Icon icon={StopIcon} size="xsm" style={{color}} />`.
pub fn swatch(color: Hsla) -> AnyElement {
    icon(solid24::STOP)
        .size(IconSize::Xsm)
        .text_color(color)
        .into_any_element()
}

/// Upstream `ChartLegendItem`: a swatch and its secondary label.
pub fn legend_item(color: Hsla, label: impl Into<SharedString>) -> AnyElement {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(swatch(color))
        .child(
            Text::new(label)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .into_any_element()
}

/// The data colors upstream's dashboards name (`var(--color-data-categorical-*)` and
/// `var(--color-data-neutral)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataColor {
    Blue,
    Green,
    Orange,
    Purple,
    Teal,
    Red,
    Neutral,
}

impl DataColor {
    /// The color's token.
    pub fn token(self, t: &rustryx::theme::Tokens) -> Hsla {
        match self {
            DataColor::Blue => t.color.data_categorical_blue,
            DataColor::Green => t.color.data_categorical_green,
            DataColor::Orange => t.color.data_categorical_orange,
            DataColor::Purple => t.color.data_categorical_purple,
            DataColor::Teal => t.color.data_categorical_teal,
            DataColor::Red => t.color.data_categorical_red,
            DataColor::Neutral => t.color.data_neutral,
        }
    }
}

/// Upstream's single-row stacked recharts `BarChart layout="vertical"`: one 24 px bar
/// whose segments take their share of the width, the first and last with 4 px rounded
/// outer corners.
pub fn stacked_bar(segments: &[(f64, Hsla)]) -> AnyElement {
    let last = segments.len().saturating_sub(1);
    let radius = px(4.);
    div()
        .flex()
        .w_full()
        .h(px(24.))
        .children(segments.iter().enumerate().map(|(i, (value, color))| {
            div()
                .h_full()
                .flex_basis(px(0.))
                .flex_grow(*value as f32)
                .flex_shrink(1.)
                .bg(*color)
                .when(i == 0, |el| el.rounded_l(radius))
                .when(i == last, |el| el.rounded_r(radius))
        }))
        .into_any_element()
}

/// Recharts' explicit axis `ticks` on a numeric chart axis over `lo..hi`: d3 picks
/// its own ticks, so the axis takes a tick count whose ticks include every wanted one
/// and labels only those (`label`), leaving the rest blank.
pub fn recharts_axis(
    position: AxisPosition,
    (lo, hi): (f64, f64),
    wanted: &[f64],
    label: impl Fn(f64) -> SharedString + 'static,
) -> ChartAxis {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1. + b.abs());
    let (count, len) = (1..=1000)
        .map(|count| {
            (
                count,
                rustryx::charts::scale::ticks(lo, hi, f64::from(count)),
            )
        })
        .find(|(_, ticks)| wanted.iter().all(|w| ticks.iter().any(|t| near(*t, *w))))
        .map_or((5, 5), |(count, ticks)| (count, ticks.len()));
    let wanted: Vec<f64> = wanted.to_vec();
    ChartAxis::new(position)
        .tick_count(f64::from(count))
        .max_ticks(len.max(1))
        .tick_format(move |v| {
            let v = v.to_number();
            Some(if wanted.iter().any(|w| near(v, *w)) {
                label(v)
            } else {
                SharedString::default()
            })
        })
}

/// Recharts' `CartesianGrid horizontal` lines at the y ticks, in its `--color-border`
/// stroke: solid reference lines, drawn first so the marks paint over them (`ChartGrid`
/// leaves out the zero line and takes its lines from d3's ticks).
pub fn grid_lines(values: &[f64], color: Hsla) -> Vec<SeriesDef> {
    values
        .iter()
        .map(|y| {
            reference_line(
                ReferenceLineOptions::y(*y)
                    .color(color)
                    .stroke_width(1.)
                    .stroke_dasharray(Vec::new()),
            )
        })
        .collect()
}

/// One row of a dashboard's tooltip card: the series' color, name and value text.
pub type TipRow = (Hsla, SharedString, SharedString);

/// The dashboards' recharts tooltip content: the hovered point's label, then a swatch and
/// `name: value` per series. Upstream wraps it in a padded Card; the chart's tooltip
/// surface is that card here.
pub fn tooltip_card(title: impl Into<SharedString>, rows: Vec<TipRow>) -> AnyElement {
    div()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(
                    Text::new(title)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .children(rows.into_iter().map(|(color, name, value)| {
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(swatch(color))
                        .child(
                            Text::new(format!("{name}: {value}")).text_type(TextType::Supporting),
                        )
                })),
        )
        .into_any_element()
}

/// `x` to 12 significant digits: a quotient as recharts' decimal arithmetic
/// (`decimal.js-light`) gets it, without binary floating-point dust.
fn snap(x: f64) -> f64 {
    if x == 0. || !x.is_finite() {
        return x;
    }
    let p = 10f64.powi(11 - x.abs().log10().floor() as i32);
    (x * p).round() / p
}

/// `units` times ten to `exp`, the double nearest the decimal.
fn decimal(units: i64, exp: i32) -> f64 {
    if exp >= 0 {
        units as f64 * 10f64.powi(exp)
    } else {
        units as f64 / 10f64.powi(-exp)
    }
}

/// Recharts `getDigitCount`.
fn digit_count(value: f64) -> i32 {
    if value == 0. {
        1
    } else {
        snap(value.abs().log10()).floor() as i32 + 1
    }
}

/// A step as a decimal: `units` times ten to `exp`.
#[derive(Clone, Copy)]
struct Step {
    units: i64,
    exp: i32,
}

impl Step {
    fn value(self) -> f64 {
        decimal(self.units, self.exp)
    }

    /// `n` steps.
    fn times(self, n: i64) -> f64 {
        decimal(n * self.units, self.exp)
    }
}

/// Recharts `getAdaptiveStep` (a positive rough step).
fn adaptive_step(rough: f64, allow_decimals: bool, correction: i64) -> Step {
    let digits = digit_count(rough);
    // The ratio's scale: 0.05 of the digit value, or 0.1 for a one-digit step.
    let (units, exp) = if digits != 1 {
        (5, digits - 2)
    } else {
        (1, digits - 1)
    };
    let n = snap(rough / decimal(units, exp)).ceil() as i64 + correction;
    let step = Step {
        units: n * units,
        exp,
    };
    if allow_decimals || step.exp >= 0 {
        step
    } else {
        Step {
            units: step.value().ceil() as i64,
            exp: 0,
        }
    }
}

/// Recharts `calculateStep`: the step and the counts of steps from zero to the first
/// and last ticks.
fn calculate_step(
    min: f64,
    max: f64,
    count: usize,
    allow_decimals: bool,
    correction: i64,
) -> (Step, i64, i64) {
    let step = adaptive_step((max - min) / (count - 1) as f64, allow_decimals, correction);
    if step.units <= 0 {
        return (step, 0, 0);
    }
    let middle = if min <= 0. && max >= 0. {
        0
    } else {
        snap((min + max) / 2. / step.value()).trunc() as i64
    };
    let mut below = snap((step.times(middle) - min) / step.value()).ceil() as i64;
    let mut up = snap((max - step.times(middle)) / step.value()).ceil() as i64;
    let scale_count = below + up + 1;
    let count = count as i64;
    if scale_count > count {
        return calculate_step(min, max, count as usize, allow_decimals, correction + 1);
    }
    if scale_count < count {
        if max > 0. {
            up += count - scale_count;
        } else {
            below += count - scale_count;
        }
    }
    (step, middle - below, middle + up)
}

/// Recharts `getTickOfSingleValue`.
fn single_value_ticks(value: f64, tick_count: usize, allow_decimals: bool) -> Vec<f64> {
    let mut step = Step { units: 1, exp: 0 };
    let mut middle = value;
    if value.fract() != 0. && allow_decimals {
        if value.abs() < 1. {
            step.exp = digit_count(value) - 1;
            middle = step.times(snap(value / step.value()).floor() as i64);
        } else if value.abs() > 1. {
            middle = value.floor();
        }
    } else if value == 0. {
        middle = ((tick_count as f64 - 1.) / 2.).floor();
    } else if !allow_decimals {
        middle = value.floor();
    }
    let middle_index = (tick_count.saturating_sub(1) / 2) as i64;
    (0..tick_count as i64)
        .map(|i| snap(middle + step.times(i - middle_index)))
        .collect()
}

/// Recharts `getNiceTickValues` (its default `auto` steps): the ticks a number axis with
/// an `auto` domain end shows, whose ends are the domain it draws.
pub fn nice_ticks(min: f64, max: f64, tick_count: usize, allow_decimals: bool) -> Vec<f64> {
    let count = tick_count.max(2);
    let (lo, hi) = if min > max { (max, min) } else { (min, max) };
    if !lo.is_finite() || !hi.is_finite() {
        return vec![min, max];
    }
    if lo == hi {
        return single_value_ticks(lo, tick_count, allow_decimals);
    }
    let (step, first, last) = calculate_step(lo, hi, count, allow_decimals, 0);
    let mut values: Vec<f64> = (first..=last).map(|n| step.times(n)).collect();
    if min > max {
        values.reverse();
    }
    values
}

/// The domain recharts gives a number axis `[0, 'auto']` with its default five ticks:
/// zero to the last nice tick above `max`.
pub fn auto_domain(max: f64) -> (f64, f64) {
    let ticks = nice_ticks(0., max, 5, true);
    (
        ticks.first().copied().unwrap_or(0.),
        ticks.last().copied().unwrap_or(max),
    )
}

/// The shortest decimal digits of `|value|` (as JavaScript writes it) and how many of them
/// are whole: `(digits, point)` with the decimal point after `point` digits, padded with
/// leading zeros so at least one digit is whole.
fn decimal_digits(value: f64) -> (Vec<u8>, i32) {
    let text = rustryx::theme::authoring::js::js_number_to_string(value.abs());
    let (mantissa, exponent) = match text.split_once('e') {
        Some((m, e)) => (m.to_string(), e.parse::<i32>().unwrap_or(0)),
        None => (text.clone(), 0),
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((&mantissa, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    let mut point = int.len() as i32 + exponent;
    while digits.len() > 1 && digits[0] == 0 {
        digits.remove(0);
        point -= 1;
    }
    if point < 1 {
        digits.splice(0..0, std::iter::repeat_n(0, (1 - point) as usize));
        point = 1;
    }
    (digits, point)
}

/// `digits` (with `point` whole ones) rounded half away from zero to `frac` decimals:
/// the whole digits and the decimals.
fn round_digits(digits: &[u8], point: i32, frac: usize) -> (Vec<u8>, Vec<u8>) {
    let keep = (point.max(0) as usize) + frac;
    let mut kept: Vec<u8> = (0..keep)
        .map(|i| digits.get(i).copied().unwrap_or(0))
        .collect();
    let mut whole = point.max(0) as usize;
    if digits.get(keep).copied().unwrap_or(0) >= 5 {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, 1);
                whole += 1;
                break;
            }
            i -= 1;
            if kept[i] == 9 {
                kept[i] = 0;
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let fraction = kept.split_off(whole);
    while kept.len() > 1 && kept[0] == 0 {
        kept.remove(0);
    }
    if kept.is_empty() {
        kept.push(0);
    }
    (kept, fraction)
}

/// Writes rounded digits: the whole part (grouped by thousands when `grouped`), then the
/// decimals with trailing zeros dropped down to `min_frac`.
fn write_digits(whole: &[u8], fraction: &[u8], min_frac: usize, grouped: bool) -> String {
    let mut fraction = fraction.to_vec();
    while fraction.len() > min_frac && fraction.last() == Some(&0) {
        fraction.pop();
    }
    while fraction.len() < min_frac {
        fraction.push(0);
    }
    let mut out = String::new();
    for (i, d) in whole.iter().enumerate() {
        if grouped && i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(char::from(b'0' + d));
    }
    if !fraction.is_empty() {
        out.push('.');
        out.extend(fraction.iter().map(|d| char::from(b'0' + d)));
    }
    out
}

/// `Intl.NumberFormat('en-US', {minimumFractionDigits, maximumFractionDigits})`: grouped
/// thousands, rounded half away from zero on the value's shortest decimal digits, as ICU
/// does.
pub fn intl_decimal(value: f64, min_frac: usize, max_frac: usize) -> String {
    if !value.is_finite() {
        return rustryx::theme::authoring::js::js_number_to_string(value);
    }
    let (digits, point) = decimal_digits(value);
    let (whole, fraction) = round_digits(&digits, point, max_frac);
    let sign = if value.is_sign_negative() { "-" } else { "" };
    format!("{sign}{}", write_digits(&whole, &fraction, min_frac, true))
}

/// `Intl.NumberFormat('en-US', {style: 'currency', currency: 'USD', minimumFractionDigits,
/// maximumFractionDigits})`.
pub fn intl_usd(value: f64, min_frac: usize, max_frac: usize) -> String {
    let text = intl_decimal(value.abs(), min_frac, max_frac);
    let sign = if value.is_sign_negative() { "-" } else { "" };
    format!("{sign}${text}")
}

/// `Intl.NumberFormat('en-US', {notation: 'compact', maximumFractionDigits})`: the value in
/// thousands (K), millions (M), billions (B) or trillions (T) at `max_frac` decimals.
pub fn intl_compact(value: f64, max_frac: usize) -> String {
    if !value.is_finite() {
        return rustryx::theme::authoring::js::js_number_to_string(value);
    }
    let (digits, point) = decimal_digits(value);
    let level_of = |point: i32| ((point - 1).max(0) / 3).min(4);
    let mut level = level_of(point);
    loop {
        let (whole, fraction) = round_digits(&digits, point - 3 * level, max_frac);
        if whole.len() > 3 && level < 4 {
            level += 1;
            continue;
        }
        let zero = whole.iter().chain(fraction.iter()).all(|d| *d == 0);
        let sign = if value < 0. && !zero { "-" } else { "" };
        return format!(
            "{sign}{}{}",
            write_digits(&whole, &fraction, 0, true),
            ["", "K", "M", "B", "T"][level as usize]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recharts' nice ticks, against recharts 3.10.1 itself (`fixtures/nice_ticks.rs`, from a
    /// Node script: random ranges and every whole maximum to 300).
    #[test]
    fn nice_ticks_match_recharts() {
        let cases: &[(f64, f64, usize, bool, &[f64])] = include!("fixtures/nice_ticks.rs");
        for (min, max, count, decimals, want) in cases {
            let got = nice_ticks(*min, *max, *count, *decimals);
            assert_eq!(&got, want, "{min} {max} {count} {decimals}");
        }
        assert_eq!(auto_domain(62.), (0., 80.));
    }

    /// ICU's compact numbers, against Node's `Intl.NumberFormat` (`fixtures/compact_numbers.rs`:
    /// edge cases, random magnitudes and steps of 2,500).
    #[test]
    fn compact_numbers_match_intl() {
        let cases: &[(f64, &str)] = include!("fixtures/compact_numbers.rs");
        for (value, want) in cases {
            assert_eq!(compact(*value), *want, "{value}");
        }
    }

    /// ICU's fixed, currency and compact numbers, against Node's `Intl.NumberFormat`
    /// (`fixtures/intl_numbers.rs`: edge cases and 300 random values of 12 magnitudes).
    #[test]
    fn intl_numbers_match_node() {
        let cases: &[(u8, f64, usize, usize, &str)] = include!("fixtures/intl_numbers.rs");
        for (kind, value, min, max, want) in cases {
            let got = match kind {
                0 => intl_decimal(*value, *min, *max),
                1 => intl_usd(*value, *min, *max),
                _ => intl_compact(*value, *max),
            };
            assert_eq!(got, *want, "{kind} {value} {min} {max}");
        }
    }

    #[test]
    fn numbers_read_as_en_us_writes_them() {
        assert_eq!(locale_int(0), "0");
        assert_eq!(locale_int(999), "999");
        assert_eq!(locale_int(1000), "1,000");
        assert_eq!(locale_int(18420), "18,420");
        assert_eq!(locale_int(-1234567), "-1,234,567");
        assert_eq!(to_fixed(38. / 100. * 100., 2), "38.00");
    }
}
