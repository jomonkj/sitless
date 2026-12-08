//! Plays the soft break sounds. The audio device is opened only for the
//! length of a sound, so no audio thread stays alive between breaks.

use std::io::Cursor;
use std::sync::Mutex;

use sitless_core::Sound;

const BREAK_START: &[u8] = include_bytes!("../sounds/break-start.wav");
const BREAK_END: &[u8] = include_bytes!("../sounds/break-end.wav");

/// Volume 0.0..=1.0, or `None` for no sound (`Settings::sound_volume`).
static VOLUME: Mutex<Option<f32>> = Mutex::new(Some(0.6));

/// Use this volume from now on; `None` mutes the break sounds.
pub fn set_volume(volume: Option<f32>) {
    *VOLUME.lock().expect("volume lock") = volume;
}

fn bytes(sound: Sound) -> &'static [u8] {
    match sound {
        Sound::BreakStart => BREAK_START,
        Sound::BreakEnd => BREAK_END,
    }
}

/// Play `sound` on a background thread. Errors (no audio device) are logged.
pub fn play(sound: Sound) {
    let Some(volume) = *VOLUME.lock().expect("volume lock") else {
        return;
    };
    std::thread::spawn(move || {
        if let Err(e) = play_blocking(sound, volume) {
            eprintln!("sitless: could not play {sound:?}: {e}");
        }
    });
}

fn play_blocking(sound: Sound, volume: f32) -> Result<(), Box<dyn std::error::Error>> {
    let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(volume);
    player.append(rodio::Decoder::try_from(Cursor::new(bytes(sound)))?);
    player.sleep_until_end();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sounds_decode() {
        for sound in [Sound::BreakStart, Sound::BreakEnd] {
            assert!(rodio::Decoder::try_from(Cursor::new(bytes(sound))).is_ok());
        }
    }
}
