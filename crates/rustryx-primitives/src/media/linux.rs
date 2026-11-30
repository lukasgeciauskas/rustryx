//! Linux: GStreamer's `playbin`. Video frames come out of an `appsink` as BGRA, each
//! copied into a GPUI image; sound plays through the system's default audio sink. The
//! pipeline's bus messages (read on the main thread as the element polls) and the calls
//! the element makes become the media element's events at the DOM's moments: `loadstart`
//! as a load starts, `loadedmetadata`, `durationchange` and `canplay` once the pipeline
//! has prerolled, `play` with `play()` and `playing` once it runs, `timeupdate` four times
//! a second while it plays, `seeking` and `seeked` around a seek, `waiting` while a
//! stream buffers, and `pause` then `ended` at the end (a looping source starts over
//! instead).

use std::cell::Cell;
use std::ops::Range;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::{RenderImage, Size, size};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSink;
use gstreamer_video::prelude::*;
use gstreamer_video::{VideoFormat, VideoFrameRef, VideoInfo};
use web_time::Instant;

use super::{
    MediaBackend, MediaError, MediaEventKind, MediaFrame, MediaKind, MediaPreload, MediaSource,
};

/// How often `timeupdate` fires while playing (Chromium's 250 ms).
const TIME_UPDATE: Duration = Duration::from_millis(250);

/// Starts GStreamer once for the process.
fn started() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    *STARTED.get_or_init(|| gst::init().is_ok())
}

/// A source as the URI `playbin` takes: a local path becomes a `file:` URI.
fn source_uri(src: &str) -> String {
    if src.contains("://") || src.starts_with("data:") {
        return src.to_string();
    }
    let path = std::fs::canonicalize(src).unwrap_or_else(|_| std::path::PathBuf::from(src));
    gst::glib::filename_to_uri(&path, None)
        .map(|uri| uri.to_string())
        .unwrap_or_else(|_| format!("file://{}", path.display()))
}

/// What the pipeline is doing, as the media element sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Nothing loaded.
    Empty,
    /// Loading, before the first preroll.
    Loading,
    /// Loaded; paused or playing.
    Ready,
    /// The source failed.
    Failed,
}

/// The backend on Linux.
pub struct GstreamerBackend {
    pipeline: Option<gst::Element>,
    sink: Option<AppSink>,
    kind: MediaKind,
    phase: Phase,
    paused: bool,
    ended: bool,
    looping: bool,
    seeking: bool,
    /// The position a seek asked for, reported until it lands.
    seek_target: Option<f64>,
    /// HTML's official playback position: what `current_time` reports while paused (a
    /// finished seek's target, or where `pause` stopped), refreshed from the pipeline while
    /// playing. A position query racing a paused seek's preroll can answer 0 or nothing.
    official: Cell<f64>,
    /// Buffering below 100% while playing.
    buffering: bool,
    rate: f64,
    volume: f64,
    muted: bool,
    duration: f64,
    live: bool,
    local: bool,
    video_size: Option<Size<u32>>,
    failure: Option<MediaError>,
    pending: Vec<MediaEventKind>,
    last_time_update: Option<Instant>,
    /// The last frame handed out, by its buffer's presentation time.
    last_frame: Option<Option<gst::ClockTime>>,
}

impl GstreamerBackend {
    /// A backend; every source fails as unsupported when GStreamer cannot start.
    pub fn new() -> Self {
        GstreamerBackend {
            pipeline: None,
            sink: None,
            kind: MediaKind::Video,
            phase: Phase::Empty,
            paused: true,
            ended: false,
            looping: false,
            seeking: false,
            seek_target: None,
            official: Cell::new(0.),
            buffering: false,
            rate: 1.,
            volume: 1.,
            muted: false,
            duration: f64::NAN,
            live: false,
            local: false,
            video_size: None,
            failure: None,
            pending: Vec::new(),
            last_time_update: None,
            last_frame: None,
        }
    }

    fn teardown(&mut self) {
        if let Some(pipeline) = self.pipeline.take() {
            let _ = pipeline.set_state(gst::State::Null);
        }
        self.sink = None;
    }

    fn fail(&mut self, error: MediaError) {
        self.failure = Some(error);
        self.phase = Phase::Failed;
        self.paused = true;
        self.pending.push(MediaEventKind::Error);
        if let Some(pipeline) = &self.pipeline {
            let _ = pipeline.set_state(gst::State::Null);
        }
    }

    /// The pipeline: `playbin` with an `appsink` for BGRA video, or no video for audio.
    fn build(&mut self, source: &MediaSource) -> Result<(), MediaError> {
        let unsupported =
            |what: &str| MediaError::unsupported(format!("GStreamer could not make {what}."));
        let playbin = gst::ElementFactory::make("playbin")
            .build()
            .map_err(|_| unsupported("playbin: install GStreamer's base plugins"))?;
        playbin.set_property("uri", source_uri(&source.src));
        playbin.set_property("volume", self.volume);
        playbin.set_property("mute", source.muted);
        match source.kind {
            MediaKind::Video => {
                let caps = gstreamer_video::VideoCapsBuilder::new()
                    .format(VideoFormat::Bgra)
                    .build();
                let sink = AppSink::builder()
                    .caps(&caps)
                    .max_buffers(1)
                    .drop(true)
                    .sync(true)
                    // The end is the end whether or not the last frame was read.
                    .wait_on_eos(false)
                    .build();
                // Any format the decoder gives is converted to BGRA first.
                let convert = gst::ElementFactory::make("videoconvert")
                    .build()
                    .map_err(|_| unsupported("videoconvert"))?;
                let bin = gst::Bin::new();
                bin.add_many([&convert, sink.upcast_ref()])
                    .map_err(|_| unsupported("the video sink"))?;
                convert
                    .link(&sink)
                    .map_err(|_| unsupported("the video sink"))?;
                let pad = convert
                    .static_pad("sink")
                    .ok_or_else(|| unsupported("the video sink"))?;
                let ghost =
                    gst::GhostPad::with_target(&pad).map_err(|_| unsupported("the video sink"))?;
                bin.add_pad(&ghost)
                    .map_err(|_| unsupported("the video sink"))?;
                playbin.set_property("video-sink", &bin);
                self.sink = Some(sink);
            }
            MediaKind::Audio => {
                // An audio element shows no picture: decode no video at all.
                let fake = gst::ElementFactory::make("fakesink")
                    .build()
                    .map_err(|_| unsupported("fakesink"))?;
                playbin.set_property("video-sink", &fake);
            }
        }
        self.pipeline = Some(playbin);
        Ok(())
    }

    /// The pipeline's position in seconds.
    fn position(&self) -> Option<f64> {
        let pipeline = self.pipeline.as_ref()?;
        pipeline
            .query_position::<gst::ClockTime>()
            .map(|t| t.nseconds() as f64 / 1e9)
    }

    fn read_duration(&mut self) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let duration = match pipeline.query_duration::<gst::ClockTime>() {
            Some(d) => d.nseconds() as f64 / 1e9,
            None if self.live => f64::INFINITY,
            None => return,
        };
        if duration != self.duration && !(duration.is_nan() && self.duration.is_nan()) {
            let first = self.duration.is_nan();
            self.duration = duration;
            if !first {
                self.pending.push(MediaEventKind::DurationChange);
            }
        }
    }

    fn read_video_size(&mut self) {
        let Some(sink) = &self.sink else {
            return;
        };
        let caps = sink.static_pad("sink").and_then(|pad| pad.current_caps());
        if let Some(info) = caps
            .as_ref()
            .and_then(|caps| VideoInfo::from_caps(caps).ok())
        {
            self.video_size = Some(size(info.width(), info.height()));
        }
    }

    /// The pipeline's messages since the last read, as the element's events.
    fn drain_bus(&mut self) {
        let Some(pipeline) = self.pipeline.clone() else {
            return;
        };
        let Some(bus) = pipeline.bus() else {
            return;
        };
        while let Some(message) = bus.pop() {
            use gst::MessageView;
            match message.view() {
                MessageView::Error(error) => {
                    let message = error.error();
                    let code = if message.matches(gst::StreamError::Decode) {
                        3
                    } else if (message.matches(gst::ResourceError::Read)
                        || message.matches(gst::ResourceError::OpenRead)
                        || message.matches(gst::ResourceError::NotFound))
                        && !self.local
                    {
                        2
                    } else {
                        4
                    };
                    self.fail(MediaError {
                        code,
                        message: message.to_string().into(),
                    });
                    return;
                }
                MessageView::Eos(_) => {
                    if self.looping {
                        // A looping element seeks back to its start and plays on.
                        self.seek_to(0.);
                    } else {
                        self.ended = true;
                        self.pending.push(MediaEventKind::TimeUpdate);
                        if !self.paused {
                            self.paused = true;
                            let _ = pipeline.set_state(gst::State::Paused);
                            self.pending.push(MediaEventKind::Pause);
                        }
                        self.pending.push(MediaEventKind::Ended);
                    }
                }
                MessageView::AsyncDone(_) => {
                    if self.phase == Phase::Loading {
                        self.phase = Phase::Ready;
                        self.live = pipeline.query_duration::<gst::ClockTime>().is_none()
                            && matches!(
                                pipeline.state(gst::ClockTime::ZERO).0,
                                Ok(gst::StateChangeSuccess::NoPreroll)
                            );
                        self.read_duration();
                        if self.duration.is_nan() && self.live {
                            self.duration = f64::INFINITY;
                        }
                        self.read_video_size();
                        self.pending.extend([
                            MediaEventKind::DurationChange,
                            MediaEventKind::LoadedMetadata,
                            MediaEventKind::Progress,
                            MediaEventKind::CanPlay,
                        ]);
                        if !self.paused {
                            let _ = pipeline.set_state(gst::State::Playing);
                        }
                    } else if self.seeking {
                        self.seeking = false;
                        if let Some(target) = self.seek_target.take() {
                            self.official.set(target);
                        }
                        self.pending
                            .extend([MediaEventKind::TimeUpdate, MediaEventKind::Seeked]);
                        if !self.paused {
                            let _ = pipeline.set_state(gst::State::Playing);
                        }
                    }
                }
                MessageView::StateChanged(change) => {
                    let from_pipeline = change
                        .src()
                        .is_some_and(|src| src == pipeline.upcast_ref::<gst::Object>());
                    if from_pipeline
                        && change.current() == gst::State::Playing
                        && change.old() != gst::State::Playing
                        && !self.buffering
                    {
                        self.pending.push(MediaEventKind::Playing);
                    }
                }
                MessageView::DurationChanged(_) => self.read_duration(),
                MessageView::Buffering(buffering) => {
                    let percent = buffering.percent();
                    self.pending.push(MediaEventKind::Progress);
                    if percent < 100 && !self.buffering && !self.paused {
                        self.buffering = true;
                        let _ = pipeline.set_state(gst::State::Paused);
                        self.pending.push(MediaEventKind::Waiting);
                    } else if percent >= 100 && self.buffering {
                        self.buffering = false;
                        if !self.paused {
                            let _ = pipeline.set_state(gst::State::Playing);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn seek_to(&mut self, time: f64) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        let target = gst::ClockTime::from_nseconds((time.max(0.) * 1e9) as u64);
        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
        let seeked = pipeline
            .seek(
                self.rate,
                flags,
                gst::SeekType::Set,
                target,
                gst::SeekType::None,
                gst::ClockTime::NONE,
            )
            .is_ok();
        if seeked {
            self.seeking = true;
            self.seek_target = Some(time.max(0.));
            self.ended = false;
            self.last_frame = None;
            self.pending.push(MediaEventKind::Seeking);
        }
    }

    fn frame(&mut self) -> Option<MediaFrame> {
        let sink = self.sink.as_ref()?;
        // The newest queued frame while playing, else the frame the sink holds (the
        // prerolled one while paused); `last-sample` keeps it after it is shown.
        let sample = sink
            .try_pull_sample(gst::ClockTime::ZERO)
            .or_else(|| sink.property::<Option<gst::Sample>>("last-sample"))?;
        let buffer = sample.buffer()?;
        if self.last_frame == Some(buffer.pts()) {
            return None;
        }
        let info = VideoInfo::from_caps(sample.caps()?).ok()?;
        let frame = VideoFrameRef::from_buffer_ref_readable(buffer, &info).ok()?;
        let (w, h) = (info.width(), info.height());
        let stride = frame.plane_stride()[0] as usize;
        let data = frame.plane_data(0).ok()?;
        let row = w as usize * 4;
        let mut pixels = Vec::with_capacity(row * h as usize);
        for y in 0..h as usize {
            pixels.extend_from_slice(data.get(y * stride..y * stride + row)?);
        }
        // The video is opaque; its alpha byte may be unset.
        for alpha in pixels.iter_mut().skip(3).step_by(4) {
            *alpha = 255;
        }
        self.last_frame = Some(buffer.pts());
        self.video_size = Some(size(w, h));
        let image = image::RgbaImage::from_raw(w, h, pixels)?;
        Some(MediaFrame::Image(Arc::new(RenderImage::new(vec![
            image::Frame::new(image),
        ]))))
    }
}

impl Default for GstreamerBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GstreamerBackend {
    fn drop(&mut self) {
        self.teardown();
    }
}

impl MediaBackend for GstreamerBackend {
    fn load(&mut self, source: &MediaSource) {
        let had_source = self.phase != Phase::Empty;
        self.teardown();
        // A load resets the element's state; the volume carries over, as the DOM's does.
        self.phase = Phase::Empty;
        self.paused = true;
        self.ended = false;
        self.seeking = false;
        self.seek_target = None;
        self.official.set(0.);
        self.buffering = false;
        self.rate = 1.;
        self.duration = f64::NAN;
        self.live = false;
        self.video_size = None;
        self.failure = None;
        self.last_time_update = None;
        self.last_frame = None;
        if had_source {
            self.pending.push(MediaEventKind::Emptied);
        }
        self.pending.push(MediaEventKind::LoadStart);
        self.kind = source.kind;
        self.looping = source.looping;
        self.muted = source.muted;
        self.local = !source.src.contains("://") || source.src.starts_with("file://");
        if !started() {
            self.fail(MediaError::unsupported("GStreamer is not available."));
            return;
        }
        if let Err(error) = self.build(source) {
            self.fail(error);
            return;
        }
        self.phase = Phase::Loading;
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        // `preload="none"` loads nothing until playback; otherwise the pipeline prerolls
        // (metadata and the first frame).
        let target = if source.autoplay {
            self.paused = false;
            self.pending.push(MediaEventKind::Play);
            gst::State::Playing
        } else if source.preload == MediaPreload::None {
            gst::State::Ready
        } else {
            gst::State::Paused
        };
        if pipeline.set_state(target).is_err() {
            self.fail(MediaError::unsupported(
                "GStreamer cannot play this source.",
            ));
        }
    }

    fn play(&mut self) -> bool {
        let Some(pipeline) = self.pipeline.clone() else {
            return false;
        };
        if self.phase == Phase::Failed {
            return false;
        }
        if self.ended {
            // Playing an ended element starts it over.
            self.seek_to(0.);
        }
        if self.paused {
            self.paused = false;
            self.pending.push(MediaEventKind::Play);
        }
        if !self.buffering {
            pipeline.set_state(gst::State::Playing).is_ok()
        } else {
            true
        }
    }

    fn pause(&mut self) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };
        if self.phase == Phase::Loading && self.paused {
            // `preload="none"`: pausing loads the metadata, as a browser's `pause()` does.
            let _ = pipeline.set_state(gst::State::Paused);
            return;
        }
        if !self.paused {
            if let Some(position) = self.position() {
                self.official.set(position);
            }
            self.paused = true;
            let _ = pipeline.set_state(gst::State::Paused);
            self.pending
                .extend([MediaEventKind::TimeUpdate, MediaEventKind::Pause]);
        }
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn ended(&self) -> bool {
        self.ended
    }

    fn current_time(&self) -> f64 {
        if let Some(target) = self.seek_target {
            return target;
        }
        if self.ended && self.duration.is_finite() {
            return self.duration;
        }
        if self.paused {
            return self.official.get();
        }
        match self.position() {
            Some(position) => {
                self.official.set(position);
                position
            }
            None => self.official.get(),
        }
    }

    fn set_current_time(&mut self, time: f64) {
        self.seek_to(time);
    }

    fn duration(&self) -> f64 {
        self.duration
    }

    fn buffered(&self) -> Vec<Range<f64>> {
        let Some(pipeline) = &self.pipeline else {
            return Vec::new();
        };
        if self.phase != Phase::Ready || !self.duration.is_finite() {
            return Vec::new();
        }
        // A local file is all there.
        if self.local {
            return vec![0.0..self.duration];
        }
        let mut query = gst::query::Buffering::new(gst::Format::Percent);
        if !pipeline.query(&mut query) {
            return Vec::new();
        }
        // GStreamer's percent format counts to a million (`GST_FORMAT_PERCENT_MAX`).
        let to_seconds = |value: gst::GenericFormattedValue| {
            value.value().max(0) as f64 / 1_000_000. * self.duration
        };
        let ranges: Vec<Range<f64>> = query
            .ranges()
            .map(|(start, stop)| to_seconds(start)..to_seconds(stop))
            .filter(|r| r.end > r.start)
            .collect();
        if ranges.is_empty() {
            let (start, stop, _) = query.range();
            let range = to_seconds(start)..to_seconds(stop);
            if range.end > range.start {
                return vec![range];
            }
        }
        ranges
    }

    fn volume(&self) -> f64 {
        self.volume
    }

    fn set_volume(&mut self, volume: f64) {
        let volume = volume.clamp(0., 1.);
        if (volume - self.volume).abs() > f64::EPSILON {
            self.volume = volume;
            if let Some(pipeline) = &self.pipeline {
                pipeline.set_property("volume", volume);
            }
            self.pending.push(MediaEventKind::VolumeChange);
        }
    }

    fn muted(&self) -> bool {
        self.muted
    }

    fn set_muted(&mut self, muted: bool) {
        if muted != self.muted {
            self.muted = muted;
            if let Some(pipeline) = &self.pipeline {
                pipeline.set_property("mute", muted);
            }
            self.pending.push(MediaEventKind::VolumeChange);
        }
    }

    fn playback_rate(&self) -> f64 {
        self.rate
    }

    fn set_playback_rate(&mut self, rate: f64) {
        if rate == self.rate || !rate.is_finite() || rate <= 0. {
            return;
        }
        self.rate = rate;
        self.pending.push(MediaEventKind::RateChange);
        // A rate applies through a seek from where the playhead is.
        if self.phase == Phase::Ready
            && let (Some(pipeline), Some(position)) = (&self.pipeline, self.position())
        {
            let target = gst::ClockTime::from_nseconds((position * 1e9) as u64);
            let _ = pipeline.seek(
                rate,
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                target,
                gst::SeekType::None,
                gst::ClockTime::NONE,
            );
        }
    }

    fn error(&self) -> Option<MediaError> {
        self.failure.clone()
    }

    fn video_size(&self) -> Option<Size<u32>> {
        match self.kind {
            MediaKind::Video => self.video_size,
            MediaKind::Audio => None,
        }
    }

    fn take_events(&mut self) -> Vec<MediaEventKind> {
        self.drain_bus();
        if !self.paused && self.phase == Phase::Ready && !self.seeking {
            let now = Instant::now();
            if self
                .last_time_update
                .is_none_or(|last| now.duration_since(last) >= TIME_UPDATE)
            {
                self.last_time_update = Some(now);
                self.pending.push(MediaEventKind::TimeUpdate);
            }
        }
        std::mem::take(&mut self.pending)
    }

    fn take_frame(&mut self) -> Option<MediaFrame> {
        self.frame()
    }
}

#[cfg(test)]
mod smoke {
    //! The engine against real media: a tone and a clip the tests write, played muted.

    use std::time::{Duration, Instant};

    use super::super::samples::{clip, h264_clip, tone};
    use super::super::{MediaBackend, MediaEventKind, MediaFrame, MediaKind, MediaSource};
    use super::GstreamerBackend;

    /// The engine tests take turns: several pipelines decoding at once on parallel test
    /// threads starve each other past the tests' time budgets.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reads the backend until `done` holds, gathering its events.
    fn until(
        backend: &mut GstreamerBackend,
        seen: &mut Vec<MediaEventKind>,
        done: impl Fn(&GstreamerBackend, &[MediaEventKind]) -> bool,
    ) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            seen.extend(backend.take_events());
            if done(backend, seen) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("astryx-gst-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn gstreamer_loads_and_plays_a_wav_file() {
        let _turn = turn();
        let dir = scratch("tone");
        let path = dir.join("tone.wav");
        std::fs::write(&path, tone(1.5)).unwrap();
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Audio,
            src: path.to_string_lossy().into_owned().into(),
            muted: true,
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .contains(&MediaEventKind::LoadedMetadata)
                || seen.contains(&MediaEventKind::Error)),
            "metadata loads: {seen:?}"
        );
        assert!(backend.error().is_none(), "{:?}", backend.error());
        assert_eq!(seen[0], MediaEventKind::LoadStart);
        assert!(seen.contains(&MediaEventKind::CanPlay));
        assert!(
            (backend.duration() - 1.5).abs() < 0.05,
            "duration {}",
            backend.duration()
        );
        assert_eq!(backend.buffered(), vec![0.0..backend.duration()]);
        assert!(backend.paused());

        assert!(backend.play());
        assert!(
            until(&mut backend, &mut seen, |b, _| b.current_time() > 0.2),
            "playback advances: {seen:?}"
        );
        assert!(!backend.paused());
        assert!(seen.contains(&MediaEventKind::Play));
        assert!(seen.contains(&MediaEventKind::Playing));
        assert!(seen.contains(&MediaEventKind::TimeUpdate));
        backend.pause();
        assert!(until(&mut backend, &mut seen, |b, seen| b.paused()
            && seen.contains(&MediaEventKind::Pause)));

        backend.set_current_time(1.);
        assert!(until(&mut backend, &mut seen, |_, seen| seen
            .contains(&MediaEventKind::Seeked)));
        let seeking = seen.iter().position(|e| *e == MediaEventKind::Seeking);
        let seeked = seen.iter().position(|e| *e == MediaEventKind::Seeked);
        assert!(seeking < seeked, "seeking before seeked: {seen:?}");
        assert!(
            (backend.current_time() - 1.).abs() < 0.1,
            "seeked to {}",
            backend.current_time()
        );
        backend.set_playback_rate(2.);
        assert_eq!(backend.playback_rate(), 2.);
        backend.set_volume(0.25);
        assert!((backend.volume() - 0.25).abs() < 1e-6);
        backend.set_muted(false);
        assert!(!backend.muted());
        assert!(
            seen.iter()
                .chain(backend.pending.iter())
                .any(|e| *e == MediaEventKind::RateChange)
        );
        assert!(backend.play());
        assert!(
            until(&mut backend, &mut seen, |b, seen| b.ended()
                && seen.contains(&MediaEventKind::Ended)),
            "it plays to the end: {seen:?}"
        );
        assert!(seen.contains(&MediaEventKind::VolumeChange));
        // At the end: timeupdate, pause, ended, as the DOM orders them.
        let tail: Vec<_> = seen.iter().rev().take(2).rev().copied().collect();
        assert_eq!(tail, [MediaEventKind::Pause, MediaEventKind::Ended]);
        assert!(backend.paused());
        assert!(backend.video_size().is_none(), "a tone has no picture");
        assert!(backend.take_frame().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_of_an_uncompressed_avi_reach_a_gpui_image() {
        let _turn = turn();
        let dir = scratch("clip");
        let path = dir.join("clip.avi");
        std::fs::write(&path, clip(32, 16, 10)).unwrap();
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Video,
            src: path.to_string_lossy().into_owned().into(),
            muted: true,
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .contains(&MediaEventKind::LoadedMetadata)
                || seen.contains(&MediaEventKind::Error)),
            "{seen:?}"
        );
        assert!(
            backend.error().is_none(),
            "the clip loads: {:?}",
            backend.error()
        );
        assert_eq!(backend.video_size(), Some(gpui::size(32, 16)));
        // The prerolled first frame is there before playback.
        let start = Instant::now();
        let mut frame = None;
        while frame.is_none() && start.elapsed() < Duration::from_secs(10) {
            seen.extend(backend.take_events());
            frame = backend.take_frame();
            std::thread::sleep(Duration::from_millis(15));
        }
        let Some(MediaFrame::Image(image)) = frame else {
            panic!("a frame arrives: {seen:?}")
        };
        assert_eq!(
            image.size(0),
            gpui::size(gpui::DevicePixels(32), gpui::DevicePixels(16))
        );
        // The first frame is orange (red 255, green 128, blue near 0): GPUI images hold
        // BGRA.
        let bytes = image.as_bytes(0).expect("pixels");
        let (b, g, r, a) = (bytes[0], bytes[1], bytes[2], bytes[3]);
        assert!(
            r > 200 && (90..170).contains(&g) && b < 90 && a == 255,
            "bgra {b} {g} {r} {a}"
        );
        assert!(backend.play());
        assert!(
            until(&mut backend, &mut seen, |b, seen| b.ended()
                && seen.contains(&MediaEventKind::Ended)),
            "the clip plays through: {seen:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_h264_mp4_with_sound_plays_with_its_frames() {
        let _turn = turn();
        let dir = scratch("h264");
        let Some(path) = h264_clip(&dir) else {
            eprintln!("skipped: no ffmpeg on PATH to make an H.264 clip");
            return;
        };
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Video,
            src: path.to_string_lossy().into_owned().into(),
            muted: true,
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .contains(&MediaEventKind::LoadedMetadata)
                || seen.contains(&MediaEventKind::Error)),
            "{seen:?}"
        );
        assert!(
            backend.error().is_none(),
            "the clip loads: {:?}",
            backend.error()
        );
        assert_eq!(backend.video_size(), Some(gpui::size(64, 48)));
        assert!(
            (backend.duration() - 1.).abs() < 0.1,
            "duration {}",
            backend.duration()
        );
        assert!(backend.play());
        let mut frames = 0;
        let start = Instant::now();
        while !backend.ended() && start.elapsed() < Duration::from_secs(20) {
            seen.extend(backend.take_events());
            if backend.take_frame().is_some() {
                frames += 1;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        seen.extend(backend.take_events());
        assert!(seen.contains(&MediaEventKind::Ended), "{seen:?}");
        assert!(frames >= 5, "frames come as it plays: {frames}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_looping_source_starts_over_instead_of_ending() {
        let _turn = turn();
        let dir = scratch("loop");
        let path = dir.join("tone.wav");
        std::fs::write(&path, tone(0.4)).unwrap();
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Audio,
            src: path.to_string_lossy().into_owned().into(),
            muted: true,
            looping: true,
            autoplay: true,
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .iter()
                .filter(|e| **e == MediaEventKind::Seeked)
                .count()
                >= 1),
            "it loops: {seen:?}"
        );
        assert!(!seen.contains(&MediaEventKind::Ended));
        assert!(!backend.paused());
        assert!(
            seen.contains(&MediaEventKind::Play),
            "autoplay plays: {seen:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gstreamer_reports_a_source_it_cannot_play() {
        let _turn = turn();
        let dir = scratch("broken");
        let path = dir.join("broken.wav");
        std::fs::write(&path, b"RIFF0000WAVEnot really a wav file").unwrap();
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Audio,
            src: path.to_string_lossy().into_owned().into(),
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .contains(&MediaEventKind::Error)),
            "{seen:?}"
        );
        let error = backend.error().expect("a media error");
        assert!((1..=4).contains(&error.code), "code {}", error.code);
        assert!(!backend.play(), "a failed source refuses playback");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_is_an_unsupported_source() {
        let _turn = turn();
        let mut backend = GstreamerBackend::new();
        backend.load(&MediaSource {
            kind: MediaKind::Video,
            src: "/nonexistent/astryx/clip.mp4".into(),
            ..Default::default()
        });
        let mut seen = Vec::new();
        assert!(
            until(&mut backend, &mut seen, |_, seen| seen
                .contains(&MediaEventKind::Error)),
            "{seen:?}"
        );
        assert_eq!(backend.error().map(|e| e.code), Some(4));
    }
}
