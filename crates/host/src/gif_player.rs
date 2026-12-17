//! Animated GIF playback: decodes frames, composites them onto a canvas with
//! the GIF disposal rules, and loops seamlessly.
//!
//! The canvas is RGBA and always the logical screen size of the file, so the
//! presenter can blit it without caring about sub-frame rectangles.

use gif::{DecodeOptions, DisposalMethod};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default delay when a GIF declares 0 ms (viewer-defined by the spec).
const ZERO_DELAY_FALLBACK: Duration = Duration::from_millis(100);

#[cfg_attr(not(windows), allow(dead_code))]
pub struct GifFrame<'a> {
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub delay: Duration,
}

struct PendingDispose {
    method: DisposalMethod,
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    snapshot: Option<Vec<u8>>,
}

pub struct GifPlayer {
    path: PathBuf,
    decoder: gif::Decoder<BufReader<File>>,
    canvas: Vec<u8>,
    canvas_width: u16,
    canvas_height: u16,
    pending: Option<PendingDispose>,
}

impl GifPlayer {
    pub fn open(path: &Path) -> Result<Self, String> {
        let (decoder, canvas_width, canvas_height) = open_decoder(path)?;
        let canvas = vec![0u8; canvas_width as usize * canvas_height as usize * 4];
        Ok(Self {
            path: path.to_path_buf(),
            decoder,
            canvas,
            canvas_width,
            canvas_height,
            pending: None,
        })
    }

    pub fn width(&self) -> u32 {
        self.canvas_width as u32
    }

    pub fn height(&self) -> u32 {
        self.canvas_height as u32
    }

    /// Decode and composite the next frame. Loops back to the first frame
    /// when the animation ends. Returns `None` only for an empty file.
    pub fn next_frame(&mut self) -> Result<Option<GifFrame<'_>>, String> {
        // The previous frame's disposal rule applies before the next frame
        // is composited (GIF spec). Doing it first also keeps the decoder
        // borrow short.
        self.apply_pending_dispose();
        let delay = loop {
            let raw = match self.decoder.read_next_frame().map_err(|e| e.to_string())? {
                Some(frame) => frame,
                None => {
                    self.restart()?;
                    continue;
                }
            };

            let delay = Duration::from_millis(u64::from(raw.delay) * 10);
            let delay = if delay.is_zero() {
                ZERO_DELAY_FALLBACK
            } else {
                delay
            };
            let (left, top) = (raw.left as usize, raw.top as usize);
            let (frame_width, frame_height) = (raw.width as usize, raw.height as usize);
            let dispose = raw.dispose;
            let transparent = raw.transparent;
            let buffer = &raw.buffer;

            let stride = self.canvas_width as usize;
            let rows = self.canvas_height as usize;
            for y in 0..frame_height {
                let dst_y = top + y;
                if dst_y >= rows {
                    break;
                }
                for x in 0..frame_width {
                    let dst_x = left + x;
                    if dst_x >= stride {
                        break;
                    }
                    let src_offset = (y * frame_width + x) * 4;
                    let dst_offset = (dst_y * stride + dst_x) * 4;
                    let alpha = buffer[src_offset + 3];
                    // Fully transparent pixels reveal the canvas below;
                    // opaque pixels replace it. Semi-transparency is blended.
                    if alpha == 0 || Some(alpha) == transparent {
                        continue;
                    }
                    if alpha == 255 {
                        self.canvas[dst_offset..dst_offset + 4]
                            .copy_from_slice(&buffer[src_offset..src_offset + 4]);
                    } else {
                        for channel in 0..3 {
                            let src = u16::from(buffer[src_offset + channel]);
                            let dst = u16::from(self.canvas[dst_offset + channel]);
                            let a = u16::from(alpha);
                            self.canvas[dst_offset + channel] =
                                ((src * a + dst * (255 - a)) / 255) as u8;
                        }
                        self.canvas[dst_offset + 3] = 255;
                    }
                }
            }

            let snapshot = if dispose == DisposalMethod::Previous {
                Some(self.canvas.clone())
            } else {
                None
            };
            self.pending = Some(PendingDispose {
                method: dispose,
                left,
                top,
                width: frame_width,
                height: frame_height,
                snapshot,
            });

            break delay;
        };

        Ok(Some(GifFrame {
            rgba: &self.canvas,
            width: self.canvas_width as u32,
            height: self.canvas_height as u32,
            delay,
        }))
    }

    /// Apply the disposal rule of the previously shown frame, per the GIF
    /// specification, before the next frame is composited.
    fn apply_pending_dispose(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match pending.method {
            DisposalMethod::Background => {
                let stride = self.canvas_width as usize;
                let rows = self.canvas_height as usize;
                for y in pending.top..(pending.top + pending.height).min(rows) {
                    for x in pending.left..(pending.left + pending.width).min(stride) {
                        let offset = (y * stride + x) * 4;
                        self.canvas[offset..offset + 4].fill(0);
                    }
                }
            }
            DisposalMethod::Previous => {
                if let Some(snapshot) = pending.snapshot {
                    self.canvas.copy_from_slice(&snapshot);
                }
            }
            // Keep / Any: leave the canvas as is.
            _ => {}
        }
    }

    fn restart(&mut self) -> Result<(), String> {
        let (decoder, width, height) = open_decoder(&self.path)?;
        self.decoder = decoder;
        self.canvas_width = width;
        self.canvas_height = height;
        self.canvas = vec![0u8; width as usize * height as usize * 4];
        self.pending = None;
        Ok(())
    }
}

fn open_decoder(path: &Path) -> Result<(gif::Decoder<BufReader<File>>, u16, u16), String> {
    let file = File::open(path).map_err(|e| format!("cannot open GIF {}: {e}", path.display()))?;
    let mut options = DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let decoder = options
        .read_info(BufReader::new(file))
        .map_err(|e| format!("invalid GIF {}: {e}", path.display()))?;
    let (width, height) = (decoder.width(), decoder.height());
    if width == 0 || height == 0 {
        return Err(format!("GIF {} has an empty canvas", path.display()));
    }
    Ok((decoder, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gif::{Encoder, Frame};
    use std::io::BufWriter;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wispwall-gif-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rgba_frame(width: u16, height: u16, color: [u8; 3], delay: u16) -> Frame<'static> {
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..(width as usize * height as usize) {
            pixels.extend_from_slice(&[color[0], color[1], color[2], 255]);
        }
        let mut frame = Frame::from_rgba_speed(width, height, &mut pixels, 10);
        frame.delay = delay;
        frame
    }

    fn write_gif(path: &Path, width: u16, height: u16, frames: &mut [Frame]) {
        let file = File::create(path).unwrap();
        let mut encoder = Encoder::new(BufWriter::new(file), width, height, &[]).unwrap();
        for frame in frames.iter_mut() {
            encoder.write_frame(frame).unwrap();
        }
    }

    #[test]
    fn plays_frames_with_their_delays() {
        let dir = temp_dir("delays");
        let path = dir.join("a.gif");
        write_gif(
            &path,
            4,
            4,
            &mut [
                rgba_frame(4, 4, [255, 0, 0], 5),
                rgba_frame(4, 4, [0, 255, 0], 10),
            ],
        );

        let mut player = GifPlayer::open(&path).unwrap();
        assert_eq!(player.width(), 4);
        assert_eq!(player.height(), 4);

        let first = player.next_frame().unwrap().unwrap();
        assert_eq!(first.delay, Duration::from_millis(50));
        assert_eq!(&first.rgba[0..4], &[255, 0, 0, 255]);

        let second = player.next_frame().unwrap().unwrap();
        assert_eq!(second.delay, Duration::from_millis(100));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn loops_back_to_the_first_frame() {
        let dir = temp_dir("loop");
        let path = dir.join("a.gif");
        write_gif(&path, 2, 2, &mut [rgba_frame(2, 2, [10, 20, 30], 5)]);

        let mut player = GifPlayer::open(&path).unwrap();
        let first = player.next_frame().unwrap().unwrap();
        let first_pixel = first.rgba[0..4].to_vec();
        let second = player.next_frame().unwrap().unwrap();
        assert_eq!(second.rgba[0..4].to_vec(), first_pixel);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn zero_delay_uses_the_fallback() {
        let dir = temp_dir("zero");
        let path = dir.join("a.gif");
        write_gif(&path, 2, 2, &mut [rgba_frame(2, 2, [1, 2, 3], 0)]);

        let mut player = GifPlayer::open(&path).unwrap();
        let frame = player.next_frame().unwrap().unwrap();
        assert_eq!(frame.delay, ZERO_DELAY_FALLBACK);

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_non_gif_files() {
        let dir = temp_dir("invalid");
        let path = dir.join("fake.gif");
        std::fs::write(&path, b"not a gif at all").unwrap();
        assert!(GifPlayer::open(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
