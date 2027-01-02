//! Images in memory and their PNG files.

use std::io::Cursor;

/// An RGBA image with 8 bits per channel.
#[derive(Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Image {
    /// Creates a transparent image.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0; width * height * 4],
        }
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        self.data.as_chunks().0
    }

    pub fn pixels_mut(&mut self) -> &mut [[u8; 4]] {
        self.data.as_chunks_mut().0
    }

    pub fn decode_png(input: &[u8]) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(Cursor::new(input));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;

        let size = reader
            .output_buffer_size()
            .ok_or("The image is too large")?;
        let mut buffer = vec![0; size];
        let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
        buffer.truncate(info.buffer_size());

        let data = match info.color_type {
            png::ColorType::Rgba => buffer,
            png::ColorType::Rgb => to_rgba(&buffer, |&[r, g, b]| [r, g, b, 255]),
            png::ColorType::GrayscaleAlpha => to_rgba(&buffer, |&[y, a]| [y, y, y, a]),
            png::ColorType::Grayscale => to_rgba(&buffer, |&[y]| [y, y, y, 255]),
            // `normalize_to_color8` expands palettes to RGB(A).
            png::ColorType::Indexed => return Err("Unexpected indexed image".into()),
        };

        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            data,
        })
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut output = Vec::new();
        let mut encoder = png::Encoder::new(&mut output, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Balanced);

        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(&self.data)
            .map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;

        Ok(output)
    }
}

fn to_rgba<const N: usize>(data: &[u8], f: impl Fn(&[u8; N]) -> [u8; 4]) -> Vec<u8> {
    data.as_chunks().0.iter().flat_map(f).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trips() {
        let mut image = Image::new(64, 32);
        for (i, byte) in image.data.iter_mut().enumerate() {
            *byte = (i * 7 % 256) as u8;
        }
        let png = image.encode_png().unwrap();
        let decoded = Image::decode_png(&png).unwrap();
        assert_eq!((decoded.width, decoded.height), (64, 32));
        assert_eq!(decoded.data, image.data);

        assert!(Image::decode_png(&png[..100]).is_err());
        assert!(Image::decode_png(b"not a png").is_err());
    }

    #[test]
    fn all_color_types_are_decoded() {
        for (color, data, pixel) in [
            (png::ColorType::Rgba, &[1, 2, 3, 4][..], [1, 2, 3, 4]),
            (png::ColorType::Rgb, &[1, 2, 3], [1, 2, 3, 255]),
            (png::ColorType::GrayscaleAlpha, &[1, 2], [1, 1, 1, 2]),
            (png::ColorType::Grayscale, &[1], [1, 1, 1, 255]),
            (png::ColorType::Indexed, &[1], [7, 8, 9, 255]),
        ] {
            let mut png = Vec::new();
            let mut encoder = png::Encoder::new(&mut png, 1, 1);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_palette(&[0, 0, 0, 7, 8, 9]);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();

            assert_eq!(Image::decode_png(&png).unwrap().pixels(), [pixel]);
        }
    }
}
