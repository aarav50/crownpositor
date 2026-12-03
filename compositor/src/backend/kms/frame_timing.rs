//! Frame timing log, to find where a dropped frame spends its time.
//! Enabled by `CROWN_FRAME_TIMING=1`. The log goes to the journal:
//! one line for each late animation frame, and one summary each second.

use std::{
    cell::RefCell,
    sync::OnceLock,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Phase {
    /// Build the render elements: layout, window textures, blur setup.
    Build,
    /// Record and submit the GL commands.
    Draw,
    /// Wait for the GPU to finish before the frame goes to KMS.
    GpuWait,
}

const PHASES: usize = 3;
const SUMMARY_EVERY: Duration = Duration::from_secs(1);

struct Frame {
    started: Instant,
    last_mark: Instant,
    phases: [Duration; PHASES],
    elements: usize,
    blurs: u32,
    blurred_pixels: i64,
}

#[derive(Default)]
struct Summary {
    opened: Option<Instant>,
    frames: u32,
    late: u32,
    worst: [Duration; PHASES],
    sum: [Duration; PHASES],
    most_elements: usize,
    most_blurs: u32,
    most_blurred_pixels: i64,
    previous_animated_start: Option<Instant>,
}

thread_local! {
    static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
    static SUMMARY: RefCell<Summary> = RefCell::new(Summary::default());
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CROWN_FRAME_TIMING").is_some())
}

pub fn begin() {
    if !enabled() {
        return;
    }
    let now = Instant::now();
    FRAME.set(Some(Frame {
        started: now,
        last_mark: now,
        phases: [Duration::ZERO; PHASES],
        elements: 0,
        blurs: 0,
        blurred_pixels: 0,
    }));
}

/// One blur pyramid run while the frame draws, over `pixels` of footprint.
pub fn count_blur(pixels: i64) {
    FRAME.with_borrow_mut(|frame| {
        if let Some(frame) = frame {
            frame.blurs += 1;
            frame.blurred_pixels += pixels;
        }
    });
}

pub fn mark(phase: Phase, elements: usize) {
    FRAME.with_borrow_mut(|frame| {
        if let Some(frame) = frame {
            let now = Instant::now();
            frame.phases[phase as usize] += now - frame.last_mark;
            frame.last_mark = now;
            frame.elements = frame.elements.max(elements);
        }
    });
}

pub fn end(animating: bool, refresh_interval: Option<Duration>) {
    let Some(frame) = FRAME.take() else {
        return;
    };
    let refresh = refresh_interval.unwrap_or(Duration::from_micros(16_667));
    SUMMARY.with_borrow_mut(|summary| {
        let opened = *summary.opened.get_or_insert(frame.started);
        summary.frames += 1;
        summary.most_elements = summary.most_elements.max(frame.elements);
        summary.most_blurs = summary.most_blurs.max(frame.blurs);
        summary.most_blurred_pixels = summary.most_blurred_pixels.max(frame.blurred_pixels);
        for (index, spent) in frame.phases.iter().enumerate() {
            summary.sum[index] += *spent;
            summary.worst[index] = summary.worst[index].max(*spent);
        }

        let gap = summary
            .previous_animated_start
            .map(|previous| frame.started - previous);
        summary.previous_animated_start = animating.then_some(frame.started);
        if let Some(gap) = gap
            && gap > refresh + refresh / 2
        {
            summary.late += 1;
            tracing::info!(
                gap_ms = ms(gap),
                build_ms = ms(frame.phases[Phase::Build as usize]),
                draw_ms = ms(frame.phases[Phase::Draw as usize]),
                gpu_wait_ms = ms(frame.phases[Phase::GpuWait as usize]),
                elements = frame.elements,
                blurs = frame.blurs,
                blurred_mpx = frame.blurred_pixels as f64 / 1e6,
                "late animation frame"
            );
        }

        if frame.started - opened >= SUMMARY_EVERY {
            let frames = summary.frames.max(1);
            let average = |index: usize| ms(summary.sum[index] / frames);
            tracing::info!(
                frames = summary.frames,
                late = summary.late,
                build_avg_ms = average(Phase::Build as usize),
                build_max_ms = ms(summary.worst[Phase::Build as usize]),
                draw_avg_ms = average(Phase::Draw as usize),
                draw_max_ms = ms(summary.worst[Phase::Draw as usize]),
                gpu_wait_avg_ms = average(Phase::GpuWait as usize),
                gpu_wait_max_ms = ms(summary.worst[Phase::GpuWait as usize]),
                elements = summary.most_elements,
                blurs = summary.most_blurs,
                blurred_mpx = summary.most_blurred_pixels as f64 / 1e6,
                "frame timing"
            );
            let previous_animated_start = summary.previous_animated_start;
            *summary = Summary {
                previous_animated_start,
                ..Summary::default()
            };
        }
    });
}

fn ms(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}
