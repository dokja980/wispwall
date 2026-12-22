//! Video wallpaper playback through Media Foundation.
//!
//! Uses `IMFSourceReader` with RGB32 output: Media Foundation does the YUV to
//! RGB conversion (using the GPU video processor when the hardware decoder is
//! available) and hands us ready-to-blit frames. Audio is not rendered yet.

use std::path::Path;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_RGB32, MFSTARTUP_FULL,
    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_STREAMTICK,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

pub struct VideoFrame<'a> {
    /// Media Foundation `RGB32` is B, G, R, X in memory (the layout of a
    /// Windows DIB), not R, G, B, A.
    pub bgra: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub delay: Duration,
}

pub struct VideoPlayer {
    reader: Option<IMFSourceReader>,
    url: Vec<u16>,
    width: u32,
    height: u32,
    /// Row pitch in bytes; negative means bottom-up rows (the RGB32 default).
    stride: i32,
    buffer: Vec<u8>,
    last_timestamp: Option<i64>,
    fallback_interval: Duration,
    com_initialized: bool,
    mf_started: bool,
}

impl VideoPlayer {
    pub fn open(path: &Path, fps: u32) -> Result<Self, String> {
        let url: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut player = Self {
            reader: None,
            url,
            width: 0,
            height: 0,
            stride: 0,
            buffer: Vec::new(),
            last_timestamp: None,
            fallback_interval: Duration::from_secs_f64(1.0 / fps.clamp(1, 240) as f64),
            com_initialized: false,
            mf_started: false,
        };

        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                player.com_initialized = true;
            }
            MFStartup(MF_VERSION, MFSTARTUP_FULL)
                .map_err(|e| format!("Media Foundation startup failed: {e}"))?;
            player.mf_started = true;
        }
        player.open_reader()?;
        Ok(player)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn open_reader(&mut self) -> Result<(), String> {
        unsafe {
            // Options are set at creation time through an attributes store.
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1).map_err(|e| e.to_string())?;
            let attributes = attributes.ok_or("Media Foundation returned no attributes")?;
            attributes
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .map_err(|e| format!("cannot enable video processing: {e}"))?;

            let reader = MFCreateSourceReaderFromURL(PCWSTR(self.url.as_ptr()), &attributes)
                .map_err(|e| format!("cannot open video: {e}"))?;

            // Video only: audio is not rendered yet.
            reader
                .SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true)
                .map_err(|e| format!("cannot select the video stream: {e}"))?;

            // Ask for RGB32 so the video processor converts YUV for us.
            let media_type = MFCreateMediaType().map_err(|e| e.to_string())?;
            media_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| e.to_string())?;
            media_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|e| e.to_string())?;
            reader
                .SetCurrentMediaType(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    None,
                    &media_type,
                )
                .map_err(|e| format!("the video decoder rejected RGB32 output: {e}"))?;

            let current = reader
                .GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
                .map_err(|e| e.to_string())?;
            let frame_size = current
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| e.to_string())?;
            self.width = (frame_size >> 32) as u32;
            self.height = (frame_size & 0xffff_ffff) as u32;
            if self.width == 0 || self.height == 0 {
                return Err("the video has invalid dimensions".into());
            }
            // RGB32 is usually bottom-up with a padded pitch; the stride
            // attribute tells us which (negative = bottom-up).
            let stride = current
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|value| value as i32)
                .unwrap_or((self.width * 4) as i32);
            self.stride = if stride == 0 {
                (self.width * 4) as i32
            } else {
                stride
            };
            self.last_timestamp = None;
            self.reader = Some(reader);
        }
        Ok(())
    }

    /// Decode the next video frame. Loops when the file ends.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame<'_>>, String> {
        loop {
            let reader = self.reader.as_ref().ok_or("the video reader is not open")?;
            let mut stream_flags = 0u32;
            let mut timestamp = 0i64;
            let mut sample = None;
            unsafe {
                reader
                    .ReadSample(
                        MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                        0,
                        None,
                        Some(&mut stream_flags),
                        Some(&mut timestamp),
                        Some(&mut sample),
                    )
                    .map_err(|e| format!("cannot decode the video: {e}"))?;
            }

            if stream_flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                self.reopen()?;
                continue;
            }
            if stream_flags & MF_SOURCE_READERF_STREAMTICK.0 as u32 != 0 || sample.is_none() {
                continue;
            }
            let sample = sample.unwrap();

            let media_buffer = unsafe {
                sample
                    .ConvertToContiguousBuffer()
                    .map_err(|e| format!("cannot read the decoded frame: {e}"))?
            };
            let mut raw: *mut u8 = std::ptr::null_mut();
            let mut length = 0u32;
            unsafe {
                media_buffer
                    .Lock(&mut raw, None, Some(&mut length))
                    .map_err(|e| format!("cannot lock the decoded frame: {e}"))?;
            }
            let row_bytes = self.width as usize * 4;
            let pitch = self.stride.unsigned_abs() as usize;
            let bottom_up = self.stride < 0;
            let expected = pitch * self.height as usize;
            let available = length as usize;
            if available >= expected {
                self.buffer.resize(row_bytes * self.height as usize, 0);
                unsafe {
                    for row in 0..self.height as usize {
                        let source_row = if bottom_up {
                            self.height as usize - 1 - row
                        } else {
                            row
                        };
                        let source = raw.add(source_row * pitch);
                        let destination = self.buffer.as_mut_ptr().add(row * row_bytes);
                        std::ptr::copy_nonoverlapping(source, destination, row_bytes);
                    }
                    let _ = media_buffer.Unlock();
                }
            } else {
                unsafe {
                    let _ = media_buffer.Unlock();
                }
                return Err(format!(
                    "decoded frame is smaller than expected ({available} < {expected} bytes)"
                ));
            }

            // Pace by presentation timestamps (100 ns units), clamped so a
            // missing or odd timestamp cannot freeze or spin the loop.
            let delay = match self.last_timestamp {
                Some(previous) if timestamp > previous => {
                    let delta = Duration::from_nanos((timestamp - previous) as u64 * 100);
                    delta.min(Duration::from_millis(500))
                }
                _ => self.fallback_interval,
            };
            self.last_timestamp = Some(timestamp);

            return Ok(Some(VideoFrame {
                bgra: &self.buffer,
                width: self.width,
                height: self.height,
                delay,
            }));
        }
    }

    fn reopen(&mut self) -> Result<(), String> {
        self.reader = None;
        self.open_reader()
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.reader = None;
        unsafe {
            if self.mf_started {
                let _ = MFShutdown();
            }
            if self.com_initialized {
                CoUninitialize();
            }
        }
    }
}

use std::os::windows::ffi::OsStrExt;
