//! A process of its own: the fault needs a program in which nothing else uses the sound system.

use cpal::traits::HostTrait;
use speechcraft_dsp::output::sound_host;

/// Asking for the sound output from threads that end used to crash the program on Windows.
#[test]
fn one_short_thread_after_another_can_ask_for_the_sound_output() {
    for _ in 0..5 {
        // Whether there is one does not matter here.
        let asked = std::thread::spawn(|| sound_host().default_output_device().is_some());
        assert!(asked.join().is_ok());
    }
}
