//! Five well-separated frequency bands for `diagnose FILE WAV`.
//!
//! The older `low_dbfs` and `high_dbfs` use one-pole filters (6 dB per
//! octave), so on bass material the "high" reading is mostly low-frequency
//! leakage. These bands are split at 150 Hz, 500 Hz, 1.5 kHz and 5 kHz by
//! 8th-order Butterworth filters (four biquads per edge, 48 dB per octave):
//! a tone at one band's centre is about 40 dB or more down in its
//! neighbours, so a change in one band shows in that band. A middle band is
//! a high-pass at its lower edge followed by a low-pass at its upper edge.
//! Each edge is −3 dB, so a tone exactly on an edge appears in both bands.
//! Computed in `f64`, per channel, with state carried across windows.
use super::RATE;
use std::f64::consts::PI;

/// Band edges in Hz.
pub(super) const EDGES: [f64; 4] = [150., 500., 1500., 5000.];
/// The bands' names in the response, low to high.
pub(super) const NAMES: [&str; 5] = [
    "below_150",
    "150_500",
    "500_1500",
    "1500_5000",
    "above_5000",
];
/// The Q of each biquad section of an 8th-order Butterworth filter.
const QS: [f64; 4] = [
    0.509_795_579_1,
    0.601_344_886_9,
    0.899_976_223_1,
    2.562_915_447_7,
];

#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    /// RBJ cookbook low- or high-pass at `hz` with quality `q`.
    fn new(hz: f64, q: f64, high: bool) -> Self {
        let w = 2. * PI * hz / RATE as f64;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2. * q);
        let a0 = 1. + alpha;
        let (b0, b1) = if high {
            ((1. + cos) / 2., -(1. + cos))
        } else {
            ((1. - cos) / 2., 1. - cos)
        };
        Self {
            b: [b0 / a0, b1 / a0, b0 / a0],
            a: [-2. * cos / a0, (1. - alpha) / a0],
            z: [0.; 2],
        }
    }

    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// One band's filter chain for one channel.
#[derive(Clone)]
struct Chain(Vec<Biquad>);

impl Chain {
    fn band(index: usize) -> Self {
        let mut sections = vec![];
        if index > 0 {
            sections.extend(QS.map(|q| Biquad::new(EDGES[index - 1], q, true)));
        }
        if index < EDGES.len() {
            sections.extend(QS.map(|q| Biquad::new(EDGES[index], q, false)));
        }
        Self(sections)
    }

    fn tick(&mut self, x: f64) -> f64 {
        self.0.iter_mut().fold(x, |y, s| s.tick(y))
    }
}

/// The five bands of both channels, with running state.
pub(super) struct Bands {
    chains: Vec<[Chain; 2]>,
    /// Summed power per band in the current window.
    power: [f64; 5],
}

impl Bands {
    pub(super) fn new() -> Self {
        Self {
            chains: (0..NAMES.len())
                .map(|i| [Chain::band(i), Chain::band(i)])
                .collect(),
            power: [0.; 5],
        }
    }

    /// Add one stereo frame.
    pub(super) fn add(&mut self, l: f64, r: f64) {
        for (band, [cl, cr]) in self.chains.iter_mut().enumerate() {
            let (yl, yr) = (cl.tick(l), cr.tick(r));
            self.power[band] += (yl * yl + yr * yr) * 0.5;
        }
    }

    /// Mean power per band since the last call, in dBFS (as `rms_dbfs`:
    /// the mean of the two channels' powers), then start a new window.
    pub(super) fn take(&mut self, frames: usize) -> [Option<f64>; 5] {
        let out = self
            .power
            .map(|p| (p > 0. && frames > 0).then(|| 10. * (p / frames as f64).log10()));
        self.power = [0.; 5];
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Band levels of a stereo signal given as one channel copied to both.
    fn levels(signal: &[f64], skip: usize) -> [f64; 5] {
        let mut b = Bands::new();
        for &x in &signal[..skip] {
            b.add(x, x);
        }
        b.take(skip);
        for &x in &signal[skip..] {
            b.add(x, x);
        }
        b.take(signal.len() - skip).map(|v| v.unwrap_or(-400.))
    }

    fn sine(hz: f64, seconds: f64) -> Vec<f64> {
        (0..(seconds * RATE as f64) as usize)
            .map(|i| 0.5 * (2. * PI * hz * i as f64 / RATE as f64).sin())
            .collect()
    }

    // The power of a 0.5 sine is 0.125, -9.03 dBFS.
    const TONE_DB: f64 = -9.030_899_869_919_434;

    #[test]
    fn a_tone_at_a_band_centre_is_in_that_band_alone() {
        let centres = [60., 274., 866., 2739., 10_000.];
        for (band, hz) in centres.into_iter().enumerate() {
            let l = levels(&sine(hz, 1.), RATE / 4);
            assert!((l[band] - TONE_DB).abs() < 0.1, "{hz} Hz: {l:?}");
            for (other, v) in l.iter().enumerate() {
                if other != band {
                    assert!(*v < TONE_DB - 35., "{hz} Hz leaks into band {other}: {l:?}");
                }
            }
        }
    }

    #[test]
    fn near_an_edge_a_tone_is_mostly_in_its_own_band() {
        for (i, edge) in EDGES.into_iter().enumerate() {
            // On the edge: -3 dB in both bands.
            let l = levels(&sine(edge, 1.), RATE / 4);
            assert!((l[i] - (TONE_DB - 3.01)).abs() < 0.2, "{edge}: {l:?}");
            assert!((l[i + 1] - (TONE_DB - 3.01)).abs() < 0.2, "{edge}: {l:?}");
            // A quarter of an octave above it: the band below is at least
            // 10 dB down and the band above within 0.3 dB of the tone.
            let up = levels(&sine(edge * 2f64.powf(0.25), 1.), RATE / 4);
            assert!(up[i] < TONE_DB - 10., "{edge}: {up:?}");
            assert!((up[i + 1] - TONE_DB).abs() < 0.3, "{edge}: {up:?}");
        }
    }

    /// Deterministic white noise.
    fn noise(frames: usize) -> Vec<f64> {
        let mut s = 0x9e37_79b9_7f4a_7c15_u64;
        (0..frames)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                (s >> 11) as f64 / (1u64 << 53) as f64 - 0.5
            })
            .collect()
    }

    /// An RBJ shelf (`high` or low), independent of the band filters.
    fn shelf(signal: &[f64], hz: f64, db: f64, high: bool) -> Vec<f64> {
        let a = 10f64.powf(db / 40.);
        let w = 2. * PI * hz / RATE as f64;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / 2. * 2f64.sqrt(); // shelf slope 1
        let r = 2. * a.sqrt() * alpha;
        let s = if high { -1. } else { 1. };
        let b0 = a * ((a + 1.) - s * (a - 1.) * cos + r);
        let b1 = 2. * s * a * ((a - 1.) - s * (a + 1.) * cos);
        let b2 = a * ((a + 1.) - s * (a - 1.) * cos - r);
        let a0 = (a + 1.) + s * (a - 1.) * cos + r;
        let a1 = -2. * s * ((a - 1.) + s * (a + 1.) * cos);
        let a2 = (a + 1.) + s * (a - 1.) * cos - r;
        let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
        signal
            .iter()
            .map(|&x| {
                let y = (b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2) / a0;
                (x2, x1, y2, y1) = (x1, x, y1, y);
                y
            })
            .collect()
    }

    #[test]
    fn a_shelf_shows_in_the_bands_it_covers_and_nowhere_else() {
        let white = noise(2 * RATE);
        let flat = levels(&white, RATE / 4);
        // A -12 dB high shelf at 10 kHz: the top band falls; the three
        // lowest bands do not move.
        let high = levels(&shelf(&white, 10_000., -12., true), RATE / 4);
        assert!(flat[4] - high[4] > 4., "{flat:?} {high:?}");
        for b in 0..3 {
            assert!(
                (flat[b] - high[b]).abs() < 0.1,
                "band {b}: {flat:?} {high:?}"
            );
        }
        // A -12 dB low shelf at 80 Hz: the lowest band falls; the two
        // highest do not move.
        let low = levels(&shelf(&white, 80., -12., false), RATE / 4);
        assert!(flat[0] - low[0] > 4., "{flat:?} {low:?}");
        for b in 3..5 {
            assert!(
                (flat[b] - low[b]).abs() < 0.05,
                "band {b}: {flat:?} {low:?}"
            );
        }
    }
}
