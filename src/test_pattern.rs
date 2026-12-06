//! A calibration aid: draws a big number on every slot of the device, so you can see which
//! slot is which physical key (or strip segment) and report it.

use image::{DynamicImage, Rgb, RgbImage};

/// How many device slots to draw on: 0-9 are the ten LCD keys, 10-13 are in case the
/// touch strip is addressed as extra slots
pub const TEST_SLOTS: u8 = 15;

// 3 wide by 5 tall, one string of rows per digit
const FONT: [[&str; 5]; 10] = [
    ["111", "101", "101", "101", "111"],
    ["010", "110", "010", "010", "111"],
    ["111", "001", "111", "100", "111"],
    ["111", "001", "111", "001", "111"],
    ["101", "101", "111", "001", "001"],
    ["111", "100", "111", "001", "111"],
    ["111", "100", "111", "101", "111"],
    ["111", "001", "001", "001", "001"],
    ["111", "101", "111", "101", "111"],
    ["111", "101", "111", "001", "111"],
];

const BACKGROUNDS: [[u8; 3]; 7] = [
    [180, 30, 30],
    [30, 130, 40],
    [30, 60, 180],
    [150, 100, 0],
    [120, 30, 150],
    [0, 120, 130],
    [90, 90, 90],
];

/// Builds a square picture showing `number` in white on a colour that depends on the number
pub fn render(number: u8, size: u32) -> DynamicImage {
    let bg = BACKGROUNDS[number as usize % BACKGROUNDS.len()];
    let mut img = RgbImage::from_pixel(size, size, Rgb(bg));

    let digits: Vec<usize> = number
        .to_string()
        .bytes()
        .map(|b| (b - b'0') as usize)
        .collect();

    // Work out how big one font "pixel" can be so the whole number fits with a margin
    let width_units = digits.len() as u32 * 3 + (digits.len() as u32 - 1);
    let unit = (size.saturating_sub(size / 5) / width_units.max(5)).max(1);

    let total_w = width_units * unit;
    let total_h = 5 * unit;
    let x0 = size.saturating_sub(total_w) / 2;
    let y0 = size.saturating_sub(total_h) / 2;

    for (d, digit) in digits.iter().enumerate() {
        let dx = x0 + d as u32 * 4 * unit;

        for (row, line) in FONT[*digit].iter().enumerate() {
            for (col, cell) in line.bytes().enumerate() {
                if cell != b'1' {
                    continue;
                }

                for py in 0..unit {
                    for px in 0..unit {
                        let x = dx + col as u32 * unit + px;
                        let y = y0 + row as u32 * unit + py;

                        if x < size && y < size {
                            img.put_pixel(x, y, Rgb([255, 255, 255]));
                        }
                    }
                }
            }
        }
    }

    DynamicImage::ImageRgb8(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_renders_a_distinct_white_on_colour_picture() {
        let mut seen = Vec::new();

        for n in 0..super::TEST_SLOTS {
            let img = render(n, 112).to_rgb8();
            assert_eq!(img.dimensions(), (112, 112));
            assert!(img.pixels().any(|p| p.0 == [255, 255, 255]), "slot {n} has no digits");
            seen.push(img.into_raw());
        }

        for i in 0..seen.len() {
            for j in (i + 1)..seen.len() {
                assert_ne!(seen[i], seen[j], "slots {i} and {j} look identical");
            }
        }
    }

    #[test]
    fn works_at_odd_sizes() {
        for size in [16, 64, 100, 126, 200] {
            let img = render(13, size);
            assert_eq!(img.width(), size);
        }
    }
}
