//! Times each step of opening a microphone with cpal, to find where an open hangs.
//! `cargo run -p speechcraft-dsp --example mic_probe -- [name part]`
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let want = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    let t = Instant::now();
    let step = |s: &str| eprintln!("[{:>6} ms] {s}", t.elapsed().as_millis());
    let host = cpal::default_host();
    step(&format!("host {:?}", host.id()));
    let device = host
        .input_devices()
        .ok()
        .and_then(|mut it| {
            it.find(|d| {
                d.name()
                    .map(|n| n.to_lowercase().contains(&want))
                    .unwrap_or(false)
            })
        })
        .or_else(|| host.default_input_device());
    let Some(device) = device else {
        step("no input device");
        return;
    };
    step(&format!("device {:?}", device.name()));
    let cfg = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            step(&format!("default_input_config error {e}"));
            return;
        }
    };
    step(&format!("config {cfg:?}"));
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = Arc::clone(&n);
    let stream = device.build_input_stream(
        &cfg.config(),
        move |d: &[f32], _: &cpal::InputCallbackInfo| {
            n2.fetch_add(d.len(), Ordering::Relaxed);
        },
        |e| eprintln!("stream error {e}"),
        None,
    );
    step(&format!("build_input_stream ok={}", stream.is_ok()));
    let Ok(stream) = stream else { return };
    let r = stream.play();
    step(&format!("play {r:?}"));
    std::thread::sleep(std::time::Duration::from_secs(1));
    step(&format!("samples after 1 s: {}", n.load(Ordering::Relaxed)));
}
