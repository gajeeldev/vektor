//! Encuadre: zoom y desplazamiento de la imagen dentro del lienzo.

const MIN: f32 = 0.02;
const MAX: f32 = 32.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Viewport {
    /// Puntos por píxel de imagen. `None` ajusta a la ventana, sin ampliar.
    zoom: Option<f32>,
    /// Desplazamiento del centro de la imagen respecto al del lienzo.
    pan: [f32; 2],
}

impl Viewport {
    pub fn scale(&self, stage: [f32; 2], img: [f32; 2]) -> f32 {
        self.zoom.unwrap_or_else(|| (stage[0] / img[0]).min(stage[1] / img[1]).clamp(0.001, 1.0))
    }

    /// Esquina superior izquierda de la imagen en el lienzo.
    pub fn origin(&self, stage: [f32; 2], img: [f32; 2]) -> [f32; 2] {
        let k = self.scale(stage, img);
        [0, 1].map(|i| stage[i] / 2.0 + self.pan[i] - img[i] * k / 2.0)
    }

    pub fn to_image(&self, p: [f32; 2], stage: [f32; 2], img: [f32; 2]) -> [f32; 2] {
        let (o, k) = (self.origin(stage, img), self.scale(stage, img));
        [(p[0] - o[0]) / k, (p[1] - o[1]) / k]
    }

    /// Multiplica el zoom y deja quieto el píxel que está bajo `at`.
    pub fn zoom_at(&mut self, at: [f32; 2], factor: f32, stage: [f32; 2], img: [f32; 2]) {
        let before = self.scale(stage, img);
        let after = (before * factor).clamp(MIN.min(before), MAX);
        let k = after / before;
        self.pan = [0, 1].map(|i| {
            let from_center = at[i] - stage[i] / 2.0;
            from_center - (from_center - self.pan[i]) * k
        });
        self.zoom = Some(after);
        self.keep_visible(stage, img);
    }

    pub fn pan_to(&mut self, pan: [f32; 2], stage: [f32; 2], img: [f32; 2]) {
        self.pan = pan;
        self.keep_visible(stage, img);
    }

    pub fn pan(&self) -> [f32; 2] { self.pan }

    pub fn fit(&mut self) { *self = Self::default(); }

    pub fn actual_size(&mut self) { *self = Viewport { zoom: Some(1.0), pan: [0.0; 2] }; }

    /// No deja que la imagen salga del todo del lienzo.
    fn keep_visible(&mut self, stage: [f32; 2], img: [f32; 2]) {
        let k = self.scale(stage, img);
        for i in 0..2 {
            let max = (stage[i] / 2.0 + img[i] * k / 2.0 - 40.0).max(0.0);
            self.pan[i] = self.pan[i].clamp(-max, max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: [f32; 2] = [800.0, 600.0];
    const IMG: [f32; 2] = [1600.0, 600.0];

    #[test]
    fn fits_without_enlarging() {
        let v = Viewport::default();
        assert_eq!(v.scale(STAGE, IMG), 0.5);
        assert_eq!(v.scale(STAGE, [100.0, 100.0]), 1.0);
        assert_eq!(v.origin(STAGE, IMG), [0.0, 150.0]);
    }

    #[test]
    fn zoom_keeps_the_pixel_under_the_pointer() {
        let mut v = Viewport::default();
        let at = [200.0, 250.0];
        let before = v.to_image(at, STAGE, IMG);
        for f in [1.25, 1.25, 1.25, 0.8] {
            v.zoom_at(at, f, STAGE, IMG);
            let after = v.to_image(at, STAGE, IMG);
            assert!((0..2).all(|i| (after[i] - before[i]).abs() < 0.01), "{before:?} {after:?}");
        }
    }

    #[test]
    fn the_image_never_leaves_the_stage() {
        let mut v = Viewport::default();
        v.pan_to([9e9, -9e9], STAGE, IMG);
        let o = v.origin(STAGE, IMG);
        assert!(o[0] <= STAGE[0] - 40.0 && o[1] + 300.0 >= 40.0, "{o:?}");
    }
}
