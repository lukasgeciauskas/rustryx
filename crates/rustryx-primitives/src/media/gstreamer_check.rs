//! The Linux media engine's dependency: GStreamer is installed with what the engine plays
//! through (`playbin`, an `appsink` for video frames) and decoders for the formats the
//! gallery's examples use (H.264 video, AAC and MP3 audio).

use gstreamer as gst;
use gstreamer::prelude::*;

/// Whether a decoder in the registry takes `media` (a caps name such as `video/x-h264`).
fn decodes(media: &str) -> bool {
    let caps = gst::Caps::builder(media).build();
    gst::ElementFactory::factories_with_type(gst::ElementFactoryType::DECODER, gst::Rank::MARGINAL)
        .iter()
        .any(|factory| factory.can_sink_any_caps(&caps))
}

#[test]
fn gstreamer_starts_with_the_elements_playback_needs() {
    gst::init().expect("GStreamer starts");
    for element in [
        "playbin",
        "appsink",
        "videoconvert",
        "audioconvert",
        "audioresample",
        "autoaudiosink",
    ] {
        assert!(
            gst::ElementFactory::find(element).is_some(),
            "no {element}: install GStreamer's base and good plugins"
        );
    }
    // The video sink the engine reads frames from: an appsink taking BGRA frames.
    let caps = gstreamer_video::VideoCapsBuilder::new()
        .format(gstreamer_video::VideoFormat::Bgra)
        .build();
    let sink = gst::ElementFactory::make("appsink")
        .property("caps", &caps)
        .build()
        .expect("an appsink")
        .downcast::<gstreamer_app::AppSink>()
        .expect("appsink is an AppSink");
    assert_eq!(sink.caps().as_ref(), Some(&caps));
    for media in ["video/x-h264", "audio/mpeg"] {
        assert!(
            decodes(media),
            "no {media} decoder: install gstreamer1.0-libav"
        );
    }
}
