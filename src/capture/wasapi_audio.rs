use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

const FFT_SIZE: usize = 512;

#[derive(Debug, Clone)]
pub struct AudioAnalysisSnapshot {
    pub level: f64,
    pub bass: f64,
    pub mid: f64,
    pub treble: f64,
    pub bands: [f64; 32],
}

impl Default for AudioAnalysisSnapshot {
    fn default() -> Self {
        Self {
            level: 0.0,
            bass: 0.0,
            mid: 0.0,
            treble: 0.0,
            bands: [0.0; 32],
        }
    }
}

struct RingBuffer {
    data: [f64; FFT_SIZE],
    pos: usize,
}

pub struct WasapiAudioCapturer {
    ring: Arc<Mutex<RingBuffer>>,
    running: Arc<AtomicBool>,
    thread_handle: Option<JoinHandle<()>>,

    hann: [f64; FFT_SIZE],
    fft_real: [f64; FFT_SIZE],
    fft_imag: [f64; FFT_SIZE],

    smooth_bass: f64,
    smooth_mid: f64,
    smooth_treble: f64,
    smooth_level: f64,
    smooth_bands: [f64; 32],
    agc_peak: f64,
}

impl Default for WasapiAudioCapturer {
    fn default() -> Self {
        Self::new()
    }
}

impl WasapiAudioCapturer {
    pub fn new() -> Self {
        let mut hann = [0.0; FFT_SIZE];
        for (i, slot) in hann.iter_mut().enumerate() {
            *slot = 0.5 * (1.0 - (2.0 * PI * i as f64 / (FFT_SIZE - 1) as f64).cos());
        }
        Self {
            ring: Arc::new(Mutex::new(RingBuffer {
                data: [0.0; FFT_SIZE],
                pos: 0,
            })),
            running: Arc::new(AtomicBool::new(false)),
            thread_handle: None,
            hann,
            fft_real: [0.0; FFT_SIZE],
            fft_imag: [0.0; FFT_SIZE],
            smooth_bass: 0.0,
            smooth_mid: 0.0,
            smooth_treble: 0.0,
            smooth_level: 0.0,
            smooth_bands: [0.0; 32],
            agc_peak: 0.15,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn start(&mut self) {
        if self.is_running() {
            return;
        }
        self.running.store(true, Ordering::Release);
        let running = Arc::clone(&self.running);
        let ring = Arc::clone(&self.ring);
        self.thread_handle = Some(thread::spawn(move || {
            wasapi_capture_loop(running, ring);
        }));
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(jh) = self.thread_handle.take() {
            let _ = jh.join();
        }
    }

    pub fn read_snapshot(&mut self, sensitivity: f64, dest: &mut AudioAnalysisSnapshot) {
        let mut rms = 0.0f64;
        if let Ok(rb) = self.ring.lock() {
            for i in 0..FFT_SIZE {
                let s = rb.data[(rb.pos + i) % FFT_SIZE];
                rms += s * s;
                self.fft_real[i] = s * self.hann[i];
                self.fft_imag[i] = 0.0;
            }
        }
        rms = (rms / FFT_SIZE as f64).sqrt();

        self.agc_peak = (self.agc_peak * 0.992).max(0.05);
        if rms > self.agc_peak {
            self.agc_peak = rms;
        }

        fft_in_place(&mut self.fft_real, &mut self.fft_imag);

        let mut bass = 0.0f64;
        let mut mid = 0.0f64;
        let mut treble = 0.0f64;
        let half = FFT_SIZE / 2;
        let gain = sensitivity / (self.agc_peak * 18.0).max(0.08);

        for b in 0..32 {
            let start_bin = ((half as f64).powf(b as f64 / 32.0) as usize).max(1);
            let end_bin = ((half as f64).powf((b + 1) as f64 / 32.0) as usize)
                .max(start_bin + 1)
                .min(half);

            let mut sum = 0.0f64;
            for k in start_bin..end_bin {
                sum += (self.fft_real[k] * self.fft_real[k] + self.fft_imag[k] * self.fft_imag[k])
                    .sqrt();
            }

            let val = ((sum / (end_bin - start_bin) as f64) * gain).clamp(0.0, 1.0);
            self.smooth_bands[b] = if val > self.smooth_bands[b] {
                self.smooth_bands[b] * 0.35 + val * 0.65
            } else {
                self.smooth_bands[b] * 0.80 + val * 0.20
            };
            dest.bands[b] = self.smooth_bands[b];

            if b < 8 {
                bass += self.smooth_bands[b];
            } else if b < 20 {
                mid += self.smooth_bands[b];
            } else {
                treble += self.smooth_bands[b];
            }
        }

        bass /= 8.0;
        mid /= 12.0;
        treble /= 12.0;
        let level = ((rms / self.agc_peak) * (sensitivity * 0.65)).clamp(0.0, 1.0);

        self.smooth_bass = if bass > self.smooth_bass {
            bass
        } else {
            self.smooth_bass * 0.82 + bass * 0.18
        };
        self.smooth_mid = if mid > self.smooth_mid {
            mid
        } else {
            self.smooth_mid * 0.82 + mid * 0.18
        };
        self.smooth_treble = if treble > self.smooth_treble {
            treble
        } else {
            self.smooth_treble * 0.82 + treble * 0.18
        };
        self.smooth_level = if level > self.smooth_level {
            level
        } else {
            self.smooth_level * 0.82 + level * 0.18
        };

        dest.bass = self.smooth_bass;
        dest.mid = self.smooth_mid;
        dest.treble = self.smooth_treble;
        dest.level = self.smooth_level;
    }
}

impl Drop for WasapiAudioCapturer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wasapi_capture_loop(running: Arc<AtomicBool>, ring: Arc<Mutex<RingBuffer>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let result: windows::core::Result<()> = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix_format_ptr = audio_client.GetMixFormat()?;
            if mix_format_ptr.is_null() {
                return Ok(());
            }

            let channels = (*mix_format_ptr).nChannels.max(1) as usize;
            let bytes_per_sample = ((*mix_format_ptr).wBitsPerSample / 8) as usize;

            // 50ms buffer duration in 100-ns units
            let hns_buffer_duration: i64 = 500_000;
            let init_res = audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                hns_buffer_duration,
                0,
                mix_format_ptr,
                None,
            );
            CoTaskMemFree(Some(mix_format_ptr as *const _));
            init_res?;

            let capture_client: IAudioCaptureClient = audio_client.GetService()?;
            audio_client.Start()?;

            while running.load(Ordering::Acquire) {
                let Ok(mut packet_len) = capture_client.GetNextPacketSize() else {
                    break;
                };
                if packet_len == 0 {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }

                while packet_len > 0 && running.load(Ordering::Acquire) {
                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut flags = 0u32;
                    if capture_client
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }

                    let silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                    if let Ok(mut rb) = ring.lock() {
                        if silent || data_ptr.is_null() {
                            for _ in 0..num_frames {
                                let p = rb.pos;
                                rb.data[p] = 0.0;
                                rb.pos = (p + 1) % FFT_SIZE;
                            }
                        } else if bytes_per_sample == 4 {
                            let samples = std::slice::from_raw_parts(
                                data_ptr as *const f32,
                                num_frames as usize * channels,
                            );
                            for frame in samples.chunks_exact(channels) {
                                let sum: f32 = frame.iter().copied().sum();
                                let p = rb.pos;
                                rb.data[p] = (sum / channels as f32) as f64;
                                rb.pos = (p + 1) % FFT_SIZE;
                            }
                        } else if bytes_per_sample == 2 {
                            let samples = std::slice::from_raw_parts(
                                data_ptr as *const i16,
                                num_frames as usize * channels,
                            );
                            for frame in samples.chunks_exact(channels) {
                                let sum: f64 = frame.iter().map(|&s| s as f64 / 32768.0).sum();
                                let p = rb.pos;
                                rb.data[p] = sum / channels as f64;
                                rb.pos = (p + 1) % FFT_SIZE;
                            }
                        }
                    }

                    let _ = capture_client.ReleaseBuffer(num_frames);
                    packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
                }
            }

            let _ = audio_client.Stop();
            Ok(())
        })();

        let _ = result;
        CoUninitialize();
    }
    running.store(false, Ordering::Release);
}

fn fft_in_place(real: &mut [f64], imag: &mut [f64]) {
    let n = real.len();
    let mut j = 0usize;
    for i in 0..n {
        if i < j {
            real.swap(i, j);
            imag.swap(i, j);
        }
        let mut m = n >> 1;
        while m >= 1 && j >= m {
            j -= m;
            m >>= 1;
        }
        j += m;
    }

    let mut len = 2usize;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let half = len >> 1;
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0;
            let mut w_im = 0.0;
            for k in 0..half {
                let u = i + k;
                let v = u + half;
                let t_re = real[v] * w_re - imag[v] * w_im;
                let t_im = real[v] * w_im + imag[v] * w_re;
                real[v] = real[u] - t_re;
                imag[v] = imag[u] - t_im;
                real[u] += t_re;
                imag[u] += t_im;

                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}
