//! ITU-R BS.1770-4 integrated loudness and sample peak, for 48 kHz stereo.
//!
//! K-weighting is the standard's two biquads at 48 kHz (a high shelf, then a
//! high pass). Mean squares are taken over 400 ms blocks every 100 ms, so
//! consecutive blocks overlap by 75%. Blocks at or below −70 LUFS are dropped
//! (absolute gate), then blocks at or below the mean of the rest minus 10 LU
//! (relative gate); the integrated loudness is the mean of what remains.
//! Left and right have weight 1. Only complete blocks count, as in libebur128.
//!
//! The peak is the largest absolute **sample**, not an oversampled true peak.
use serde::Serialize;

const RATE: usize = 48_000;
/// 24-bit full scale: a word divided by this is a sample in [-1, 1).
pub(crate) const FULL_SCALE: f64 = 8_388_608.;
const STEP: usize = RATE / 10; // 100 ms
const BLOCK: usize = 4; // steps per 400 ms block

/// BS.1770-4, table 1 (stage 1, the head's high shelf) at 48 kHz.
const SHELF: Biquad = Biquad {
    b: [
        1.535_124_859_586_97,
        -2.691_696_189_406_38,
        1.198_392_810_852_85,
    ],
    a: [-1.690_659_293_182_41, 0.732_480_774_215_85],
};
/// BS.1770-4, table 2 (stage 2, the RLB high pass) at 48 kHz.
const HIGH_PASS: Biquad = Biquad {
    b: [1., -2., 1.],
    a: [-1.990_047_454_833_98, 0.990_072_250_366_21],
};

#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    /// a1 and a2; a0 is 1.
    a: [f64; 2],
}

/// Transposed direct form II state.
#[derive(Clone, Copy, Default)]
struct State([f64; 2]);

impl State {
    fn tick(&mut self, f: &Biquad, x: f64) -> f64 {
        let y = f.b[0] * x + self.0[0];
        self.0[0] = f.b[1] * x - f.a[0] * y + self.0[1];
        self.0[1] = f.b[2] * x - f.a[1] * y;
        y
    }
}

/// What the meter reports for a stretch of audio.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub(crate) struct Reading {
    /// LUFS. `None` when no 400 ms block passes the −70 LUFS absolute gate:
    /// shorter than 400 ms, digital silence, or quieter than −70 throughout.
    /// libebur128 reports −∞ in those cases; JSON has no −∞, so this is null.
    pub integrated_lufs: Option<f64>,
    /// Largest absolute sample, dBFS. `None` for digital silence.
    pub sample_peak_dbfs: Option<f64>,
    /// Gated 400 ms blocks that formed the integrated figure, and all blocks.
    pub blocks_gated: usize,
    pub blocks: usize,
}

/// Meter samples given as full-scale fractions (1.0 is 0 dBFS).
pub(crate) fn measure(frames: impl ExactSizeIterator<Item = [f64; 2]>) -> Reading {
    let steps = frames.len() / STEP;
    // Per-step sums of K-weighted squares, left plus right.
    let mut sums = Vec::with_capacity(steps);
    let mut state = [[State::default(); 2]; 2];
    let mut sum = 0.;
    let mut in_step = 0;
    let mut peak = 0f64;
    for frame in frames {
        for (ch, &x) in frame.iter().enumerate() {
            peak = peak.max(x.abs());
            let [shelf, high] = &mut state[ch];
            let y = high.tick(&HIGH_PASS, shelf.tick(&SHELF, x));
            sum += y * y;
        }
        in_step += 1;
        if in_step == STEP {
            sums.push(sum);
            sum = 0.;
            in_step = 0;
        }
    }
    // Mean square of each complete block: four consecutive steps.
    let energies: Vec<f64> = sums
        .windows(BLOCK)
        .map(|w| w.iter().sum::<f64>() / (BLOCK * STEP) as f64)
        .collect();
    let absolute = energy(-70.);
    // BS.1770-4 keeps blocks whose loudness is *above* each gate, hence `>`
    // here and below; libebur128 uses `>=`, which differs only at equality.
    let loud: Vec<f64> = energies.iter().copied().filter(|&e| e > absolute).collect();
    let mut integrated = None;
    let mut gated = 0;
    if !loud.is_empty() {
        // Γr is the loudness of the mean energy of these blocks, minus 10 LU:
        // as an energy, a tenth of that mean.
        let relative = loud.iter().sum::<f64>() / loud.len() as f64 * 0.1;
        let kept: Vec<f64> = loud.into_iter().filter(|&e| e > relative).collect();
        gated = kept.len();
        if !kept.is_empty() {
            integrated = Some(lufs(kept.iter().sum::<f64>() / kept.len() as f64));
        }
    }
    Reading {
        integrated_lufs: integrated,
        sample_peak_dbfs: (peak > 0.).then(|| 20. * peak.log10()),
        blocks_gated: gated,
        blocks: energies.len(),
    }
}

/// Meter signed 24-bit words, as written to a PHYZOME WAV.
pub(crate) fn measure_words(words: &[[i32; 2]]) -> Reading {
    measure(
        words
            .iter()
            .map(|w| [f64::from(w[0]) / FULL_SCALE, f64::from(w[1]) / FULL_SCALE]),
    )
}

/// Loudness of a mean-square energy (summed over both channels).
fn lufs(energy: f64) -> f64 {
    -0.691 + 10. * energy.log10()
}

/// The energy whose loudness is `lufs`.
fn energy(lufs: f64) -> f64 {
    10f64.powf((lufs + 0.691) / 10.)
}

/// Sample peak of words, in dBFS, or `None` for silence.
pub(crate) fn peak_dbfs(peak_word: u32) -> Option<f64> {
    (peak_word > 0).then(|| 20. * (f64::from(peak_word) / FULL_SCALE).log10())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn sine(hz: f64, dbfs: f64, seconds: f64, channels: [bool; 2]) -> Vec<[f64; 2]> {
        let amp = 10f64.powf(dbfs / 20.);
        (0..(seconds * RATE as f64) as usize)
            .map(|i| {
                let x = amp * (TAU * hz * i as f64 / RATE as f64).sin();
                [
                    x * f64::from(u8::from(channels[0])),
                    x * f64::from(u8::from(channels[1])),
                ]
            })
            .collect()
    }

    fn read(frames: &[[f64; 2]]) -> Reading {
        measure(frames.iter().copied())
    }

    #[test]
    fn a_1khz_sine_at_minus_20_dbfs_reads_about_minus_20_lufs_per_channel() {
        // BS.1770's calibration: a 0 dBFS 1 kHz sine in one channel reads
        // −3.01 LKFS, since K-weighting is about +0.69 dB at 1 kHz and
        // −0.691 cancels it. Both channels add 3 dB.
        let one = read(&sine(1000., -20., 5., [true, false]));
        let both = read(&sine(1000., -20., 5., [true, true]));
        let one = one.integrated_lufs.unwrap();
        let both = both.integrated_lufs.unwrap();
        assert!((one - -23.01).abs() < 0.02, "{one}");
        assert!((both - one - 10. * 2f64.log10()).abs() < 1e-6, "{both}");
    }

    #[test]
    fn the_ebu_tech_3341_stereo_sine_cases_read_as_published() {
        // EBU Tech 3341 test cases 1 and 2: 1 kHz stereo sine at −23 and
        // −33 dBFS read −23 and −33 LUFS (±0.1 LU).
        for level in [-23., -33.] {
            let got = read(&sine(1000., level, 20., [true, true]))
                .integrated_lufs
                .unwrap();
            assert!((got - level).abs() < 0.1, "{level}: {got}");
        }
    }

    #[test]
    fn the_relative_gate_ignores_a_quiet_passage() {
        // EBU Tech 3341 case 3: −36, −23, −36 dBFS for 10, 60, 10 s.
        let mut audio = sine(1000., -36., 10., [true, true]);
        audio.extend(sine(1000., -23., 60., [true, true]));
        audio.extend(sine(1000., -36., 10., [true, true]));
        let got = read(&audio).integrated_lufs.unwrap();
        assert!((got - -23.).abs() < 0.1, "{got}");
        // Case 5: −26, −20, −26 for 20.1, 20.2 and 20.1 s gives −23.
        let mut audio = sine(1000., -26., 20.1, [true, true]);
        audio.extend(sine(1000., -20., 20.2, [true, true]));
        audio.extend(sine(1000., -26., 20.1, [true, true]));
        let got = read(&audio).integrated_lufs.unwrap();
        assert!((got - -23.).abs() < 0.1, "{got}");
    }

    #[test]
    fn the_absolute_gate_drops_near_silence() {
        // Case 4: −72, −36, −23, −36, −72 dBFS for 10, 10, 60, 10, 10 s.
        let mut audio = vec![];
        for (level, s) in [
            (-72., 10.),
            (-36., 10.),
            (-23., 60.),
            (-36., 10.),
            (-72., 10.),
        ] {
            audio.extend(sine(1000., level, s, [true, true]));
        }
        let got = read(&audio).integrated_lufs.unwrap();
        assert!((got - -23.).abs() < 0.1, "{got}");
    }

    #[test]
    fn silence_and_short_audio_have_no_integrated_loudness() {
        let silent = read(&vec![[0.; 2]; RATE]);
        assert_eq!(silent.integrated_lufs, None);
        assert_eq!(silent.sample_peak_dbfs, None);
        assert_eq!(silent.blocks, 7);
        // 399.98 ms of a loud sine: not one complete block.
        let short = read(&sine(1000., -6., 0.39998, [true, true]));
        assert_eq!((short.integrated_lufs, short.blocks), (None, 0));
        assert!((short.sample_peak_dbfs.unwrap() - -6.).abs() < 0.01);
        // Exactly 400 ms: one block.
        let one = read(&sine(1000., -6., 0.4, [true, true]));
        assert_eq!(one.blocks, 1);
        assert!(one.integrated_lufs.is_some());
        // Below −70 LUFS throughout.
        let quiet = read(&sine(1000., -75., 2., [true, true]));
        assert_eq!(quiet.integrated_lufs, None);
        assert!(quiet.sample_peak_dbfs.is_some());
        assert_eq!(read(&[]).blocks, 0);
    }

    #[test]
    fn words_are_fractions_of_24_bit_full_scale() {
        let words = [[-8_388_608, 4_194_304], [0, 0]];
        let r = measure_words(&words);
        assert_eq!(r.sample_peak_dbfs, Some(0.));
        assert_eq!(
            peak_dbfs(4_194_304).map(|d| (d * 1e6).round()),
            Some(-6_020_600.)
        );
        assert_eq!(peak_dbfs(0), None);
    }

    #[test]
    fn a_gain_moves_the_loudness_by_the_same_decibels() {
        let audio = sine(440., -18., 3., [true, true]);
        let base = read(&audio).integrated_lufs.unwrap();
        let g = 10f64.powf(-7.25 / 20.);
        let quieter: Vec<_> = audio.iter().map(|f| [f[0] * g, f[1] * g]).collect();
        let got = read(&quieter).integrated_lufs.unwrap();
        assert!((got - (base - 7.25)).abs() < 1e-9, "{base} {got}");
    }
}
