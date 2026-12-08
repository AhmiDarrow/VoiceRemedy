//! Pitch detection (YIN) and note arithmetic.

pub fn frequency(midi: f64) -> f64 {
    440.0 * 2f64.powf((midi - 69.0) / 12.0)
}

pub fn midi_number(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// JavaScript's rounding (halves go up), so scores match the previous releases.
pub fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn note_name(midi: f64) -> String {
    const NAMES: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
    let n = round(midi) as i32;
    format!("{}{}", NAMES[n.rem_euclid(12) as usize], octave_number(midi))
}

pub fn octave_number(midi: f64) -> i32 {
    (round(midi) as i32).div_euclid(12) - 1
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pitch {
    pub hz: f64,
    pub clarity: f64,
    pub level: f64,
    /// One of the readings that count toward a score (`audio::Listener`).
    pub scored: bool,
}

/// The lowest pitch heard: A1. The lowest note a lesson can ask for is C2 (65.4 Hz), and a
/// voice that sings it flat has to be heard as flat, not as silence.
const LOWEST: f64 = 55.0;

/// YIN's cumulative normalized difference rejects harmonics and silence.
pub fn detect_pitch(buffer: &[f32], sample_rate: f64) -> Pitch {
    let len = buffer.len().max(1) as f64;
    let mean = buffer.iter().map(|&v| f64::from(v)).sum::<f64>() / len;
    let energy = buffer.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>();
    let level = (energy / len).sqrt();
    let none = Pitch { hz: 0.0, clarity: 0.0, level, scored: false };
    if level < 0.008 {
        return none;
    }
    let min = (sample_rate / 1100.0).floor() as usize;
    let max = ((sample_rate / LOWEST).ceil() as usize).min((buffer.len() / 2).saturating_sub(1));
    if max < 3 {
        return none;
    }
    let size = buffer.len() - max;
    let mut diff = vec![0f32; max + 1];
    let mut cumulative = 0.0f64;
    for tau in 1..=max {
        let sum: f64 = (0..size).map(|i| f64::from(buffer[i] - buffer[i + tau]).powi(2)).sum();
        cumulative += sum;
        diff[tau] = if cumulative != 0.0 { (sum * tau as f64 / cumulative) as f32 } else { 1.0 };
    }
    let mut tau = min.max(1);
    while tau < max - 1 {
        if diff[tau] <= 0.16 {
            while tau + 1 < max && diff[tau + 1] < diff[tau] {
                tau += 1;
            }
            let (a, b, c) = (f64::from(diff[tau - 1]), f64::from(diff[tau]), f64::from(diff[tau + 1]));
            let shift = (a - c) / (2.0 * (a - 2.0 * b + c));
            let shift = if shift.is_nan() { 0.0 } else { shift };
            let hz = sample_rate / (tau as f64 + shift);
            return if (LOWEST..=1100.0).contains(&hz) { Pitch { hz, clarity: 1.0 - b, level, scored: false } } else { none };
        }
        tau += 1;
    }
    none
}

/// Detection is tuned for 2048-sample windows at 44.1-48 kHz. Higher rates are averaged down
/// so low voices stay in range.
pub fn analysis_factor(sample_rate: u32) -> usize {
    if sample_rate > 48_000 {
        let power = (f64::from(sample_rate) / 48_000.0).log2().round();
        (2f64.powf(power) as usize).min(16)
    } else {
        1
    }
}

pub fn decimate(buffer: &[f32], factor: usize) -> Vec<f32> {
    buffer.chunks_exact(factor.max(1)).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect()
}
