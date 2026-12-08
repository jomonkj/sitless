//! Plays the soft break sounds. The audio device is opened only for the
//! length of a sound, so no audio thread stays alive between breaks.

use std::io::Cursor;

use sitless_core::Sound;

const BREAK_START: &[u8] = include_bytes!("../sounds/break-start.wav");
const BREAK_END: &[u8] = include_bytes!("../sounds/break-end.wav");

/// Volume 0.0..=1.0. Volume and mute settings arrive with the settings ticket.
const VOLUME: f32 = 0.6;

fn bytes(sound: Sound) -> &'static [u8] {
    match sound {
        Sound::BreakStart => BREAK_START,
        Sound::BreakEnd => BREAK_END,
    }
}

/// Play `sound` on a background thread. Errors (no audio device) are logged.
pub fn play(sound: Sound) {
    std::thread::spawn(move || {
        if let Err(e) = play_blocking(sound) {
            eprintln!("sitless: could not play {sound:?}: {e}");
        }
    });
}

fn play_blocking(sound: Sound) -> Result<(), Box<dyn std::error::Error>> {
    let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
    sink.log_on_drop(false);
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(VOLUME);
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
