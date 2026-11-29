//! Goya desktop host for the VVF player scene.
#![forbid(unsafe_code)]

use goya_lang::{hit_test, layout, DrawNode, SceneStore};
use goya_runtime::Primitive;
use goya_wayland::{GoyaWindow, RgbaLayer};
use std::{
    env, fs,
    time::{Duration, Instant},
};
use vvf_container::{
    parse_scene, property_video::parse_property_video, temporal::parse_temporal_scene,
};
use vvf_core::{Error, Limits, Rgb};
use vvf_decoder::{property_video::PropertyDecoder, temporal::TemporalDecoder, Decoder};

const SCENE_PATH: &str = "apps/vvf-viewer.gscene";
const SCENE_W_PT: f64 = 240.0;
const SCENE_H_PT: f64 = 170.0;
const WINDOW_W_PX: i32 = 960;
const WINDOW_H_PX: i32 = 680;
const VIDEO_X: i32 = 48;
const VIDEO_Y: i32 = 96;
const VIDEO_W: u32 = 864;
const VIDEO_H: u32 = 416;
const BAR_WIDTH: usize = 32;

enum Playback {
    Standard(Decoder),
    Properties(PropertyDecoder),
    Temporal(TemporalDecoder),
}

impl Playback {
    fn open(bytes: &[u8], limits: Limits) -> Result<Self, Error> {
        match bytes.get(4..6) {
            Some(version) if version == 9u16.to_le_bytes() => Ok(Self::Properties(
                PropertyDecoder::new(parse_property_video(bytes, &limits)?, limits)?,
            )),
            Some(version) if version == 8u16.to_le_bytes() => Ok(Self::Temporal(
                TemporalDecoder::new(parse_temporal_scene(bytes, &limits)?, limits)?,
            )),
            _ => Ok(Self::Standard(Decoder::new_scene(
                parse_scene(bytes, &limits)?,
                limits,
            )?)),
        }
    }

    fn info(&self) -> (u32, u32, u32, u32, u32) {
        match self {
            Self::Standard(decoder) => {
                let p = decoder.programme();
                (
                    p.width,
                    p.height,
                    p.timebase_num,
                    p.timebase_den,
                    p.frame_count,
                )
            }
            Self::Properties(decoder) => {
                let p = decoder.video();
                (
                    p.width,
                    p.height,
                    p.timebase_num,
                    p.timebase_den,
                    p.frame_count,
                )
            }
            Self::Temporal(decoder) => {
                let p = &decoder.scene().base.field;
                (
                    p.width,
                    p.height,
                    p.timebase_num,
                    p.timebase_den,
                    p.frame_count,
                )
            }
        }
    }

    fn decode(&mut self, frame: u32) -> Result<Vec<Rgb>, Error> {
        match self {
            Self::Standard(decoder) => decoder.decode_frame(frame),
            Self::Properties(decoder) => decoder.decode_frame(frame),
            Self::Temporal(decoder) => decoder.decode_frame(frame),
        }
    }
}

#[derive(Debug)]
struct Player {
    frame: u32,
    playing: bool,
    deadline: Instant,
}

impl Player {
    fn new() -> Self {
        Self {
            frame: 0,
            playing: false,
            deadline: Instant::now(),
        }
    }

    fn toggle(&mut self, frame_duration: Duration) {
        self.playing = !self.playing;
        if self.playing {
            self.deadline = Instant::now() + frame_duration;
        }
    }
}

fn present_nodes(
    nodes: &[DrawNode],
    frame: u32,
    frame_count: u32,
    playing: bool,
    info: &str,
) -> (Vec<Primitive>, Vec<Option<u32>>) {
    let progress = if frame_count <= 1 {
        0
    } else {
        ((frame as u64 * BAR_WIDTH as u64) / (frame_count - 1) as u64) as usize
    };
    let progress = progress.min(BAR_WIDTH);
    let mut bar = String::with_capacity(BAR_WIDTH);
    bar.push_str(&"x".repeat(progress));
    bar.push_str(&".".repeat(BAR_WIDTH - progress));

    let mut primitives = Vec::with_capacity(nodes.len());
    let mut fills = Vec::with_capacity(nodes.len());
    for node in nodes {
        let rect = goya_layout::Rect {
            x: node.rect.x,
            y: node.rect.y,
            width: node.rect.width,
            height: node.rect.height,
        };
        let mut label = node.text.clone().unwrap_or_default();
        match node.name.as_str() {
            "info" => label = info.to_owned(),
            "frame_info" => label = format!("frame {} / {}", frame.saturating_add(1), frame_count),
            "btn_seek" => label = bar.clone(),
            "btn_play" => label = if playing { "pause" } else { "play" }.to_owned(),
            _ => {}
        }
        let primitive = if node.is_button {
            Primitive::Button(rect, label)
        } else if node.text.is_some() {
            Primitive::Text(rect, label)
        } else {
            Primitive::Panel(rect)
        };
        primitives.push(primitive);
        fills.push(node.fill);
    }
    (primitives, fills)
}

fn fit_rgba(frame: &[Rgb], source_width: u32, source_height: u32) -> Result<Vec<u8>, Error> {
    let expected = (source_width as usize)
        .checked_mul(source_height as usize)
        .ok_or(Error::Limit("frame size"))?;
    if frame.len() != expected || source_width == 0 || source_height == 0 {
        return Err(Error::Invalid("decoded frame dimensions"));
    }
    let output_len = (VIDEO_W as usize)
        .checked_mul(VIDEO_H as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or(Error::Limit("display frame size"))?;
    let mut output = vec![0u8; output_len];
    for pixel in output.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[5, 7, 10, 255]);
    }
    let scale = (VIDEO_W as f64 / source_width as f64).min(VIDEO_H as f64 / source_height as f64);
    let draw_width = ((source_width as f64 * scale).round() as u32).clamp(1, VIDEO_W);
    let draw_height = ((source_height as f64 * scale).round() as u32).clamp(1, VIDEO_H);
    let left = (VIDEO_W - draw_width) / 2;
    let top = (VIDEO_H - draw_height) / 2;
    for y in 0..draw_height {
        let sy = ((u64::from(y) * u64::from(source_height)) / u64::from(draw_height)) as usize;
        for x in 0..draw_width {
            let sx = ((u64::from(x) * u64::from(source_width)) / u64::from(draw_width)) as usize;
            let rgb = frame[sy * source_width as usize + sx];
            let destination = (((top + y) as usize * VIDEO_W as usize) + (left + x) as usize) * 4;
            output[destination..destination + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    Ok(output)
}

fn seconds_in_frames(seconds: u32, fps_num: u32, fps_den: u32) -> u32 {
    let num = u64::from(seconds) * u64::from(fps_num);
    num.div_ceil(u64::from(fps_den.max(1)))
        .min(u64::from(u32::MAX)) as u32
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut path = None;
    let mut check_only = false;
    for arg in env::args().skip(1) {
        if arg == "--live" {
            continue;
        }
        if arg == "--check" {
            check_only = true;
            continue;
        }
        if arg == "--help" || arg == "-h" {
            println!("usage: cargo run -p goya-hello --bin vvf_player -- --live <video.vvf>\n       cargo run -p goya-hello --bin vvf_player -- --check <video.vvf>");
            return Ok(());
        }
        if arg.starts_with('-') {
            return Err(format!("unknown option: {arg}").into());
        }
        if path.replace(arg).is_some() {
            return Err("provide one VVF file".into());
        }
    }
    let path = path.ok_or("provide a VVF file path (see --help)")?;
    let limits = Limits::default();
    let input_bytes = fs::metadata(&path)?.len();
    if input_bytes > limits.max_file_bytes as u64 {
        return Err("VVF file exceeds the configured input limit".into());
    }
    let bytes = fs::read(&path)?;
    if bytes.len() > limits.max_file_bytes {
        return Err("VVF file exceeds the configured input limit".into());
    }
    let mut decoder = Playback::open(&bytes, limits)?;
    let (source_width, source_height, timebase_num, timebase_den, frame_count) = decoder.info();
    if frame_count == 0 || timebase_num == 0 || timebase_den == 0 {
        return Err("invalid video timing metadata".into());
    }
    let frame_duration = Duration::from_nanos(
        (1_000_000_000u128 * u128::from(timebase_num) / u128::from(timebase_den))
            .max(1)
            .min(u128::from(u64::MAX)) as u64,
    );
    let fps = (u64::from(timebase_den) / u64::from(timebase_num)).max(1);
    let info = format!("{}x{}  {}fps", source_width, source_height, fps);
    let source = fs::read_to_string(SCENE_PATH)?;
    let store = SceneStore::new(&source)?;
    let scene_frame = layout(store.get(), SCENE_W_PT, SCENE_H_PT);
    for name in [
        "video_frame",
        "frame_info",
        "btn_seek",
        "btn_play",
        "btn_prev",
        "btn_next",
    ] {
        if scene_frame.find(name).is_none() {
            return Err(format!("scene is missing required control {name}").into());
        }
    }
    if check_only {
        decoder.decode(0)?;
        println!("goya-vvf-player: scene and first VVF frame are valid");
        return Ok(());
    }
    let mut player = Player::new();
    let mut window = GoyaWindow::create("goya-vvf-player", WINDOW_W_PX, WINDOW_H_PX)?;
    let mut dirty = true;

    while !window.close_requested() {
        let event_frame = layout(store.get(), SCENE_W_PT, SCENE_H_PT);
        for event in window.poll() {
            match event {
                goya_wayland::PlatformEvent::PointerPress(x, y) => {
                    let px = (x as i64) * goya_wayland::MP_PER_PX;
                    let py = (y as i64) * goya_wayland::MP_PER_PX;
                    if let Some(name) = hit_test(&event_frame, px, py) {
                        match name.as_str() {
                            "btn_play" => player.toggle(frame_duration),
                            "btn_home" => player.frame = 0,
                            "btn_prev" => player.frame = player.frame.saturating_sub(1),
                            "btn_next" => {
                                player.frame = player.frame.saturating_add(1).min(frame_count - 1)
                            }
                            "btn_back" => {
                                player.frame = player.frame.saturating_sub(seconds_in_frames(
                                    5,
                                    timebase_den,
                                    timebase_num,
                                ))
                            }
                            "btn_forward" => {
                                player.frame = player
                                    .frame
                                    .saturating_add(seconds_in_frames(
                                        5,
                                        timebase_den,
                                        timebase_num,
                                    ))
                                    .min(frame_count - 1)
                            }
                            "btn_seek" => {
                                if let Some(node) = event_frame.find("btn_seek") {
                                    let span = node.rect.width.max(1);
                                    let offset = (px - node.rect.x).clamp(0, span);
                                    player.frame = ((offset as u64 * u64::from(frame_count - 1))
                                        / span as u64)
                                        as u32;
                                }
                            }
                            _ => {}
                        }
                        dirty = true;
                    }
                }
                goya_wayland::PlatformEvent::Resized(_, _) => dirty = true,
                goya_wayland::PlatformEvent::KeyChar(' ') => {
                    player.toggle(frame_duration);
                    dirty = true;
                }
                _ => {}
            }
        }

        let now = Instant::now();
        if player.playing && now >= player.deadline {
            if player.frame + 1 < frame_count {
                player.frame += 1;
                player.deadline = now + frame_duration;
                dirty = true;
            } else {
                player.playing = false;
                dirty = true;
            }
        }

        if dirty {
            let frame = decoder.decode(player.frame)?;
            let rgba = fit_rgba(&frame, source_width, source_height)?;
            let nodes = layout(store.get(), SCENE_W_PT, SCENE_H_PT).nodes;
            let (primitives, fills) =
                present_nodes(&nodes, player.frame, frame_count, player.playing, &info);
            let layer = RgbaLayer {
                x: VIDEO_X,
                y: VIDEO_Y,
                width: VIDEO_W,
                height: VIDEO_H,
                stride: VIDEO_W as usize * 4,
                rgba: &rgba,
                clip: None,
            };
            window.present_composited(
                &primitives,
                &fills,
                &[],
                [235, 239, 246],
                [16, 20, 28],
                4,
                Some(layer),
            )?;
            dirty = false;
        }
        window.pump(2);
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("goya-vvf-player: {error}");
        std::process::exit(1);
    }
}
