//! Mikrofonaufnahme (WASAPI unter Windows, CoreAudio auf dem Mac) auf 16 kHz mono.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SizedSample, Stream};

use crate::engine::RATE;

pub const BARS: usize = 64;

#[derive(Default)]
pub struct Buffer {
    pub recording: bool,
    pub samples: Vec<i16>,
    pub levels: Vec<f32>,
    frame: Vec<i16>,
    // Umrechnung auf 16 kHz: die letzten Eingangswerte und die Stelle des nächsten Ausgangswerts.
    history: Vec<f32>,
    position: f64,
    /// Mitlaufende Lautstärke je Kanal und der gewählte Kanal.
    energy: Vec<f32>,
    channel: usize,
    /// Überwachung: lautester Wert der Aufnahme, wann zuletzt Daten und zuletzt etwas außer Stille kam.
    pub peak: u16,
    pub data_at: Option<Instant>,
    pub alive_at: Option<Instant>,
    /// Wann der erste Ton der Aufnahme ankam.
    pub first_at: Option<Instant>,
    /// Der Treiber hat einen Fehler gemeldet; beim nächsten Öffnen neu aufbauen.
    failed: bool,
}

impl Buffer {
    /// Neue Aufnahme: alles zurücksetzen.
    pub fn start(&mut self) {
        self.samples.clear();
        self.recording = true;
        self.peak = 0;
        self.first_at = None;
        self.data_at = Some(Instant::now());
        self.alive_at = self.data_at;
    }
}

/// Ab dieser Lautstärke gilt, dass ein Mikrofon etwas hört (wie beim Fertigstellen).
const AUDIBLE: u16 = 150;

/// Zustand der laufenden Aufnahme: (warnen, Mikrofon neu öffnen). Zeiten in Sekunden.
pub fn watch(running: f32, peak: u16, since_data: f32, since_alive: f32) -> (bool, bool) {
    let dead = since_data >= 1.5 || since_alive >= 3.0;
    // Am Anfang zählt jede Stille, später nur ein toter Strom: Denkpausen sind erlaubt.
    let warn = running >= 3.0 && (peak < AUDIBLE || dead);
    (warn, since_data >= 1.5 || since_alive >= 2.0)
}

/// Halbe Filterlänge in Schwingungen der Grenzfrequenz.
const LOBES: f64 = 16.0;

impl Buffer {
    /// Nimmt für einen ganzen Block denselben Kanal. Interfaces legen das Mikrofon oft nur auf
    /// einen Eingang; je Abtastwert zu wechseln, würde den Ton verzerren.
    fn pick_channel(&mut self, block: &[f32], channels: usize) -> usize {
        self.energy.resize(channels, 0.0);
        let frames = (block.len() / channels).max(1) as f32;
        for (c, energy) in self.energy.iter_mut().enumerate() {
            let now = block.iter().skip(c).step_by(channels).map(|v| v * v).sum::<f32>() / frames;
            *energy = *energy * 0.9 + now * 0.1;
        }
        let best = (0..channels).max_by(|&a, &b| self.energy[a].total_cmp(&self.energy[b])).unwrap_or(0);
        // Erst wechseln, wenn ein anderer Kanal deutlich lauter ist.
        if self.channel >= channels || self.energy[best] > self.energy[self.channel] * 4.0 {
            self.channel = best;
        }
        self.channel
    }

    /// Umrechnen mit Tiefpass (gefensterte sinc-Funktion). `step` = Zielrate / Quellrate.
    fn push(&mut self, mono: f32, step: f64) {
        if step >= 1.0 {
            // Quelle hat höchstens 16 kHz: nichts zu filtern.
            self.position += step;
            while self.position >= 1.0 {
                self.out((mono.clamp(-1.0, 1.0) * 32767.0) as i16);
                self.position -= 1.0;
            }
            return;
        }
        // Grenzfrequenz knapp unter der halben Zielrate, bezogen auf die Quellrate.
        let cutoff = step * 0.45;
        let half = LOBES / (2.0 * cutoff);
        let taps = (half * 2.0).ceil() as usize + 1;
        self.history.push(mono);
        while self.history.len() >= taps {
            let centre = half + self.position;
            let (mut sum, mut weight) = (0.0f64, 0.0f64);
            for (i, &v) in self.history.iter().take(taps).enumerate() {
                let t = i as f64 - centre;
                if t.abs() >= half {
                    continue;
                }
                let x = 2.0 * std::f64::consts::PI * cutoff * t;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                let w = sinc * (0.5 + 0.5 * (std::f64::consts::PI * t / half).cos());
                sum += w * v as f64;
                weight += w;
            }
            self.out(((sum / weight).clamp(-1.0, 1.0) * 32767.0) as i16);
            self.position += 1.0 / step;
            let used = (self.position as usize).min(self.history.len());
            self.history.drain(..used);
            self.position -= used as f64;
        }
    }

    fn out(&mut self, v: i16) {
        let now = Instant::now();
        self.data_at = Some(now);
        if v.unsigned_abs() > 1 {
            self.alive_at = Some(now);
        }
        if self.recording {
            self.first_at.get_or_insert(now);
            self.peak = self.peak.max(v.unsigned_abs());
            self.samples.push(v);
        }
        self.frame.push(v);
        if self.frame.len() >= RATE / 50 {
            let rms = (self.frame.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / self.frame.len() as f64).sqrt() / 32768.0;
            let level = if rms > 0.0 { ((20.0 * rms.log10() + 56.0) / 56.0).clamp(0.0, 1.0) } else { 0.0 };
            if self.levels.len() != BARS {
                self.levels = vec![0.0; BARS];
            }
            self.levels.remove(0);
            self.levels.push(level as f32);
            self.frame.clear();
        }
    }
}

pub type Shared = Arc<Mutex<Buffer>>;

pub fn device_name(d: &Device) -> String {
    d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "Unbekanntes Gerät".into())
}

pub fn list_devices() -> Vec<String> {
    cpal::default_host().input_devices().map(|it| it.map(|d| device_name(&d)).collect()).unwrap_or_default()
}

/// Für die Kommandozeile: Name, Kanäle und Abtastrate.
pub fn describe_devices() -> Vec<String> {
    let host = cpal::default_host();
    let standard = host.default_input_device().map(|d| device_name(&d)).unwrap_or_default();
    let devices = host.input_devices().map(|it| it.collect::<Vec<_>>()).unwrap_or_default();
    devices
        .iter()
        .map(|d| match d.default_input_config() {
            Ok(c) => {
                let mark = if device_name(d) == standard { " | Standard" } else { "" };
                format!("{} | {} Kanäle | {} Hz{mark}", device_name(d), c.channels(), c.sample_rate())
            }
            Err(e) => format!("{} | {e}", device_name(d)),
        })
        .collect()
}

/// Treiber benennen Geräte gern um ("MAIN Mic …" statt "Mic …"): erst genau, dann enthalten.
fn best_match(names: &[String], wanted: &str) -> Option<usize> {
    names.iter().position(|n| n == wanted).or_else(|| names.iter().position(|n| n.contains(wanted)))
}

fn find_device(name: &str) -> Result<Device, String> {
    let host = cpal::default_host();
    if !name.is_empty() {
        let devices: Vec<Device> = host.input_devices().map_err(|e| e.to_string())?.collect();
        let at = best_match(&devices.iter().map(device_name).collect::<Vec<_>>(), name);
        if let Some(d) = at.and_then(|i| devices.into_iter().nth(i)) {
            return Ok(d);
        }
    }
    host.default_input_device().ok_or_else(|| "Kein Mikrofon gefunden".to_string())
}

fn build<T>(device: &Device, config: &cpal::StreamConfig, shared: Shared) -> Result<Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let step = RATE as f64 / config.sample_rate as f64;
    let broken = shared.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &_| {
                if let Ok(mut b) = shared.lock() {
                    let block: Vec<f32> = data.iter().map(|&s| f32::from_sample(s)).collect();
                    let channel = b.pick_channel(&block, channels);
                    for &v in block.iter().skip(channel).step_by(channels) {
                        b.push(v, step);
                    }
                }
            },
            move |e| {
                eprintln!("Mikrofon: {e}");
                if let Ok(mut b) = broken.lock() {
                    b.failed = true;
                }
            },
            None,
        )
        .map_err(|e| format!("Mikrofon ließ sich nicht öffnen: {e}"))
}

pub fn open(name: &str, shared: Shared) -> Result<Stream, String> {
    let device = find_device(name)?;
    let supported = device.default_input_config().map_err(|e| format!("Mikrofon ließ sich nicht öffnen: {e}"))?;
    let config = supported.config();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, shared),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, shared),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, shared),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, shared),
        f => Err(format!("Unbekanntes Audioformat: {f}")),
    }?;
    stream.play().map_err(|e| format!("Mikrofon ließ sich nicht starten: {e}"))?;
    Ok(stream)
}

fn simulate(file: &std::path::Path, shared: Shared) {
    let Ok(bytes) = std::fs::read(file) else { return };
    let samples: Vec<i16> = bytes.get(44..).unwrap_or_default().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    let step = RATE / 50;
    let (mut at, mut next) = (0, std::time::Instant::now());
    loop {
        next += std::time::Duration::from_millis(20);
        std::thread::sleep(next.saturating_duration_since(std::time::Instant::now()));
        let Ok(mut b) = shared.lock() else { return };
        if !b.recording {
            at = 0;
            continue;
        }
        for _ in 0..step {
            b.out(samples.get(at % samples.len().max(1)).copied().unwrap_or(0));
            at += 1;
        }
    }
}

enum Cmd {
    Open(String, Sender<Result<(), String>>),
    Close,
    Reopen(String),
}

/// Der Audiostrom darf den Thread nicht wechseln, deshalb läuft er in einem eigenen.
#[derive(Clone)]
pub struct Mic {
    tx: Sender<Cmd>,
    pub buffer: Shared,
}

impl Mic {
    pub fn start() -> Self {
        let (tx, rx) = channel::<Cmd>();
        let buffer: Shared = Default::default();
        let shared = buffer.clone();
        // Zum Messen: YT_SIM=datei.wav (16 kHz mono) spielt statt des Mikrofons in Echtzeit ein.
        let sim = std::env::var_os("YT_SIM");
        if let Some(file) = sim.clone() {
            let target = shared.clone();
            std::thread::spawn(move || simulate(std::path::Path::new(&file), target));
        }
        std::thread::spawn(move || {
            let mut current: Option<(String, Stream)> = None;
            for cmd in rx {
                match cmd {
                    Cmd::Open(name, reply) => {
                        if sim.is_some() {
                            let _ = reply.send(Ok(()));
                            continue;
                        }
                        let failed = shared.lock().is_ok_and(|mut b| std::mem::take(&mut b.failed));
                        if !failed && current.as_ref().is_some_and(|(n, _)| *n == name) {
                            let _ = reply.send(Ok(()));
                            continue;
                        }
                        current = None;
                        let _ = reply.send(open(&name, shared.clone()).map(|s| current = Some((name, s))));
                    }
                    Cmd::Reopen(name) => {
                        if sim.is_none() {
                            drop(current.take());
                            current = open(&name, shared.clone()).ok().map(|s| (name, s));
                        }
                    }
                    Cmd::Close => {
                        // Wer schließen will, kann eine eben gestartete Aufnahme übersehen haben.
                        if shared.lock().is_ok_and(|b| b.recording) {
                            continue;
                        }
                        current = None;
                        if let Ok(mut b) = shared.lock() {
                            b.levels.iter_mut().for_each(|v| *v = 0.0);
                        }
                    }
                }
            }
        });
        Mic { tx, buffer }
    }

    pub fn open(&self, name: &str) -> Result<(), String> {
        let (tx, rx) = channel();
        self.tx.send(Cmd::Open(name.to_string(), tx)).map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    /// Den Audiostrom neu aufbauen, ohne die Aufnahme zu verlieren.
    pub fn reopen(&self, name: &str) {
        let _ = self.tx.send(Cmd::Reopen(name.to_string()));
    }

    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64) -> f64 {
        let mut b = Buffer { recording: true, ..Default::default() };
        for i in 0..48_000 {
            b.push((2.0 * std::f64::consts::PI * hz * i as f64 / 48_000.0).sin() as f32 * 0.5, 1.0 / 3.0);
        }
        assert!(b.samples.len() > 15_800 && b.samples.len() <= 16_000, "{}", b.samples.len());
        let mid = &b.samples[1000..15_000];
        (mid.iter().map(|&v| (v as f64 / 32767.0).powi(2)).sum::<f64>() / mid.len() as f64).sqrt() / (0.5 / 2f64.sqrt())
    }

    #[test]
    fn resampling_keeps_speech_and_blocks_aliases() {
        assert!((tone(1_000.0) - 1.0).abs() < 0.02);
        assert!((tone(5_000.0) - 1.0).abs() < 0.05);
        assert!(tone(11_000.0) < 0.02);
    }

    #[test]
    fn warns_on_silence_at_the_start_and_on_a_dead_stream_later() {
        assert_eq!(watch(2.0, 0, 0.0, 2.0), (false, true));
        assert_eq!(watch(3.0, 40, 0.0, 0.0), (true, false));
        assert_eq!(watch(60.0, 9000, 0.0, 0.1), (false, false));
        assert_eq!(watch(60.0, 9000, 1.6, 1.6), (true, true));
        assert_eq!(watch(60.0, 9000, 0.0, 3.5), (true, true));
    }

    #[test]
    fn renamed_device_is_found() {
        let names = ["HDMI".to_string(), "MAIN Mic 1".to_string(), "Mic 1".to_string()];
        assert_eq!(best_match(&names, "Mic 1"), Some(2));
        assert_eq!(best_match(&names[..2], "Mic 1"), Some(1));
        assert_eq!(best_match(&names, "Webcam"), None);
    }

    #[test]
    fn one_channel_per_block() {
        let mut b = Buffer::default();
        let block: Vec<f32> = (0..200).map(|i| if i % 2 == 1 { 0.4 } else { 0.01 }).collect();
        assert_eq!(b.pick_channel(&block, 2), 1);
    }
}
