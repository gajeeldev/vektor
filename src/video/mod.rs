//! Reproducción con el reproductor de Rune (Media Foundation en Windows).

use std::path::Path;

use rune::{Player, PlayerState, Waker};

/// Segundos sin mover el ratón antes de ocultar los controles.
pub const HIDE_AFTER: f64 = 2.5;

pub struct Video {
    pub player: Player,
    /// Posición mientras se arrastra la barra.
    pub scrub: Option<f64>,
    pub last_move: f64,
    pub controls: bool,
    /// Posición que enseñan los controles.
    pub shown_time: f64,
}

impl Video {
    pub fn open(path: &Path, waker: Option<Waker>, volume: f32, muted: bool, now: f64) -> Self {
        let player = Player::file(path);
        if let Some(waker) = waker {
            player.set_waker(waker);
        }
        player.set_volume(volume);
        player.set_muted(muted);
        player.play();
        Video { player, scrub: None, last_move: now, controls: true, shown_time: -1.0 }
    }

    pub fn toggle(&self) {
        if self.player.is_playing() {
            return self.player.pause();
        }
        if matches!(self.player.state(), PlayerState::Ended) {
            self.player.seek(0.0);
        }
        self.player.play();
    }

    /// Windows declara de menos en algunos MP4 fragmentados: nunca es menor que la posición.
    pub fn duration(&self) -> f64 {
        let declared = self.player.duration().filter(|d| d.is_finite()).unwrap_or(0.0);
        declared.max(self.player.time())
    }

    pub fn time(&self) -> f64 { self.scrub.unwrap_or_else(|| self.player.time()).max(0.0) }

    pub fn skip(&self, seconds: f64) {
        self.player.seek((self.player.time() + seconds).clamp(0.0, self.duration()));
    }

    pub fn error(&self) -> Option<String> {
        match self.player.state() {
            PlayerState::Failed(e) => Some(e),
            _ => None,
        }
    }

    pub fn should_show(&self, now: f64) -> bool {
        !self.player.is_playing() || self.scrub.is_some() || now - self.last_move < HIDE_AFTER
    }
}

pub fn clock(seconds: f64) -> String {
    let t = seconds.max(0.0) as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_formats() {
        assert_eq!(["0:07", "12:05", "1:01:01"], [7.9, 725.0, 3661.0].map(super::clock));
    }
}
