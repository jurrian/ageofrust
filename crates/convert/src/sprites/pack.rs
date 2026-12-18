//! Turns decoded frames into cropped images and packs them into a sheet.

use oar_data::SpriteFrame;

use crate::sld::SldFrame;

/// A frame's drawn pixels, cropped, with the anchor in its own coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Player colour strength per pixel, if any pixel has some.
    pub mask: Option<Vec<u8>>,
    pub anchor_x: i32,
    pub anchor_y: i32,
}

/// A packed sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub mask: Option<Vec<u8>>,
}

/// A frame's colour with its shadow baked in beneath, and its player colour
/// mask, cropped to the drawn pixels; `None` if nothing is drawn.
pub fn compose(frame: &SldFrame) -> Option<Image> {
    let rects = [
        frame.main.as_ref().map(|l| (l.x, l.y, l.width, l.height)),
        frame.shadow.as_ref().map(|l| (l.x, l.y, l.width, l.height)),
    ];
    let rects: Vec<_> = rects
        .into_iter()
        .flatten()
        .filter(|r| r.2 > 0 && r.3 > 0)
        .collect();
    let x0 = i32::from(rects.iter().map(|r| r.0).min()?);
    let y0 = i32::from(rects.iter().map(|r| r.1).min()?);
    let x1 = rects
        .iter()
        .map(|r| i32::from(r.0) + i32::from(r.2))
        .max()?;
    let y1 = rects
        .iter()
        .map(|r| i32::from(r.1) + i32::from(r.3))
        .max()?;
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut rgba = vec![0u8; w * h * 4];
    let mut mask = vec![0u8; w * h];
    let put = |lx: u16, ly: u16, lw: u16, i: usize, f: &mut dyn FnMut(usize)| {
        let (x, y) = (
            i32::from(lx) + (i % usize::from(lw)) as i32 - x0,
            i32::from(ly) + (i / usize::from(lw)) as i32 - y0,
        );
        f(y as usize * w + x as usize);
    };
    if let Some(s) = &frame.shadow {
        for (i, &v) in s.pixels.iter().enumerate() {
            put(s.x, s.y, s.width, i, &mut |p| rgba[p * 4 + 3] = v);
        }
    }
    if let Some(m) = &frame.main {
        for (i, px) in m.pixels.iter().enumerate() {
            if px[3] > 0 {
                put(m.x, m.y, m.width, i, &mut |p| {
                    rgba[p * 4..p * 4 + 4].copy_from_slice(px)
                });
            }
        }
        if let Some(pc) = &frame.player {
            for (i, &v) in pc.pixels.iter().enumerate() {
                put(m.x, m.y, m.width, i, &mut |p| mask[p] = v);
            }
        }
    }
    // Crop to the pixels with any alpha.
    let drawn = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3] > 0;
    let cols: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| drawn(x, y))).collect();
    let rows: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| drawn(x, y))).collect();
    let (&cx0, &cx1, &cy0, &cy1) = (cols.first()?, cols.last()?, rows.first()?, rows.last()?);
    let (cw, ch) = (cx1 - cx0 + 1, cy1 - cy0 + 1);
    let mut out = Vec::with_capacity(cw * ch * 4);
    let mut out_mask = Vec::with_capacity(cw * ch);
    for y in cy0..=cy1 {
        out.extend_from_slice(&rgba[(y * w + cx0) * 4..(y * w + cx1 + 1) * 4]);
        out_mask.extend_from_slice(&mask[y * w + cx0..y * w + cx1 + 1]);
    }
    Some(Image {
        width: cw as u32,
        height: ch as u32,
        rgba: out,
        mask: out_mask.iter().any(|&m| m > 0).then_some(out_mask),
        anchor_x: i32::from(frame.hotspot_x) - x0 - cx0 as i32,
        anchor_y: i32::from(frame.hotspot_y) - y0 - cy0 as i32,
    })
}

/// Packs images in rows at most `max_width` wide, one pixel apart; empty
/// frames get a zero-sized rectangle.
pub fn pack(images: &[Option<Image>], max_width: u32) -> (Sheet, Vec<SpriteFrame>) {
    let mut frames = Vec::with_capacity(images.len());
    let (mut x, mut y, mut row, mut width) = (0u32, 0u32, 0u32, 0u32);
    for image in images {
        let Some(image) = image else {
            frames.push(SpriteFrame::default());
            continue;
        };
        if x > 0 && x + image.width > max_width {
            x = 0;
            y += row + 1;
            row = 0;
        }
        frames.push(SpriteFrame {
            x,
            y,
            w: image.width,
            h: image.height,
            anchor_x: image.anchor_x,
            anchor_y: image.anchor_y,
        });
        x += image.width + 1;
        row = row.max(image.height);
        width = width.max(x - 1);
    }
    let height = if frames.iter().any(|f| f.w > 0) {
        y + row
    } else {
        0
    };
    let has_mask = images.iter().flatten().any(|i| i.mask.is_some());
    let mut sheet = Sheet {
        width,
        height,
        rgba: vec![0; (width * height * 4) as usize],
        mask: has_mask.then(|| vec![0; (width * height) as usize]),
    };
    for (image, frame) in images.iter().zip(&frames) {
        let Some(image) = image else { continue };
        for row in 0..image.height {
            let src = (row * image.width) as usize;
            let dst = ((frame.y + row) * width + frame.x) as usize;
            let n = image.width as usize;
            sheet.rgba[dst * 4..(dst + n) * 4].copy_from_slice(&image.rgba[src * 4..(src + n) * 4]);
            if let (Some(sheet_mask), Some(mask)) = (&mut sheet.mask, &image.mask) {
                sheet_mask[dst..dst + n].copy_from_slice(&mask[src..src + n]);
            }
        }
    }
    (sheet, frames)
}

#[cfg(test)]
mod tests {
    use super::{compose, pack};
    use crate::sld::{Layer, SldFrame};

    fn frame(
        main: Option<Layer<[u8; 4]>>,
        shadow: Option<Layer<u8>>,
        player: Option<Layer<u8>>,
    ) -> SldFrame {
        SldFrame {
            width: 64,
            height: 64,
            hotspot_x: 30,
            hotspot_y: 40,
            main,
            shadow,
            player,
        }
    }

    fn layer<T: Copy>(
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        fill: impl Fn(usize, usize) -> T,
    ) -> Layer<T> {
        let pixels = (0..usize::from(h))
            .flat_map(|py| (0..usize::from(w)).map(move |px| (px, py)))
            .map(|(px, py)| fill(px, py))
            .collect();
        Layer {
            x,
            y,
            width: w,
            height: h,
            pixels,
        }
    }

    #[test]
    fn frames_crop_to_drawn_pixels_and_keep_their_anchor() {
        // An 8x8 layer at (20, 30) with only a 2x3 patch drawn at (3, 4).
        let main = layer(20, 30, 8, 8, |x, y| {
            if (3..5).contains(&x) && (4..7).contains(&y) {
                [200, 10, 10, 255]
            } else {
                [0; 4]
            }
        });
        let image = compose(&frame(Some(main), None, None)).unwrap();
        assert_eq!((image.width, image.height), (2, 3));
        assert_eq!((image.anchor_x, image.anchor_y), (30 - 23, 40 - 34));
        assert!(image.mask.is_none());
    }

    #[test]
    fn shadows_are_baked_under_the_colour() {
        let main = layer(10, 10, 4, 4, |x, _| {
            if x == 0 { [255, 255, 255, 255] } else { [0; 4] }
        });
        let shadow = layer(10, 10, 4, 4, |_, _| 128u8);
        let image = compose(&frame(Some(main), Some(shadow), None)).unwrap();
        assert_eq!((image.width, image.height), (4, 4));
        assert_eq!(&image.rgba[0..4], &[255, 255, 255, 255], "colour wins");
        assert_eq!(
            &image.rgba[4..8],
            &[0, 0, 0, 128],
            "shadow where there is no colour"
        );
    }

    #[test]
    fn player_masks_follow_the_crop() {
        let main = layer(
            0,
            0,
            4,
            4,
            |_, y| if y >= 2 { [9, 9, 9, 255] } else { [0; 4] },
        );
        let player = layer(0, 0, 4, 4, |x, y| if x == 1 && y == 2 { 255u8 } else { 0 });
        let image = compose(&frame(Some(main), None, Some(player))).unwrap();
        let mask = image.mask.unwrap();
        assert_eq!((image.width, image.height), (4, 2));
        assert_eq!(mask[1], 255);
        assert_eq!(mask.iter().filter(|&&m| m > 0).count(), 1);
    }

    #[test]
    fn empty_frames_have_no_image() {
        assert!(compose(&frame(None, None, None)).is_none());
        let blank = layer(0, 0, 4, 4, |_, _| [0u8; 4]);
        assert!(compose(&frame(Some(blank), None, None)).is_none());
    }

    #[test]
    fn sheets_pack_rows_within_the_width() {
        let images: Vec<_> = (0..5)
            .map(|i| {
                compose(&frame(
                    Some(layer(0, 0, 40, 10 + i, |_, _| [1, 2, 3, 255])),
                    None,
                    None,
                ))
            })
            .collect();
        let (sheet, frames) = pack(&images, 100);
        assert!(sheet.width <= 100);
        assert_eq!(frames.len(), 5);
        assert_eq!((frames[0].x, frames[0].y), (0, 0));
        assert_eq!((frames[1].x, frames[1].y), (41, 0), "one pixel apart");
        assert_eq!(
            (frames[2].x, frames[2].y),
            (0, 12),
            "a new row below the tallest"
        );
        assert_eq!((frames[4].w, frames[4].h), (40, 14));
        let at = |f: &oar_data::SpriteFrame| ((f.y * sheet.width + f.x) * 4) as usize;
        assert_eq!(
            &sheet.rgba[at(&frames[3])..at(&frames[3]) + 4],
            &[1, 2, 3, 255]
        );
        assert!(sheet.mask.is_none());
        let (_, with_empty) = pack(&[None], 100);
        assert_eq!((with_empty[0].w, with_empty[0].h), (0, 0));
    }
}
