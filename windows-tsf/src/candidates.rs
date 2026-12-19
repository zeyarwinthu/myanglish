use crate::keys::PAGE_SIZE;

pub const WORD_FONT_SIZE: f32 = 18.0;
pub const NUMBER_FONT_SIZE: f32 = 14.0;
pub const GAP: f32 = 4.0;
pub const ROW_RADIUS: f32 = 4.0;

const PADDING: f32 = 4.0;
const ROW_MIN: f32 = 36.0;
const ROW_EXTRA: f32 = 10.0;
const BAR_LEFT: f32 = 3.0;
const BAR_WIDTH: f32 = 3.0;
const BAR_HEIGHT: f32 = 16.0;
const NUMBER_LEFT: f32 = 12.0;
const NUMBER_WIDTH: f32 = 16.0;
const WORD_GAP: f32 = 10.0;
const WORD_RIGHT: f32 = 14.0;
const DOTS_WIDTH: f32 = 12.0;
const DOT_SPACING: f32 = 10.0;
const MIN_WIDTH: f32 = 140.0;
const MAX_WIDTH: f32 = 560.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub start: usize,
    pub end: usize,
    pub index: usize,
    pub count: usize,
}

pub fn page(selected: usize, len: usize) -> Page {
    let count = len.div_ceil(PAGE_SIZE);
    let index = (selected / PAGE_SIZE).min(count.saturating_sub(1));
    let start = index * PAGE_SIZE;
    Page {
        start: start.min(len),
        end: (start + PAGE_SIZE).min(len),
        index,
        count,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub row_height: f32,
    dots: bool,
}

impl Layout {
    pub fn new(word_widths: &[f32], text_height: f32, pages: usize) -> Layout {
        let row_height = (text_height + ROW_EXTRA).max(ROW_MIN);
        let widest = word_widths.iter().copied().fold(0.0, f32::max);
        let dots = pages > 1;
        let width = (word_left() + widest + WORD_RIGHT + dots_width(dots) + PADDING)
            .clamp(MIN_WIDTH, MAX_WIDTH);
        let height = PADDING * 2.0 + row_height * word_widths.len() as f32;
        Layout {
            width,
            height,
            row_height,
            dots,
        }
    }

    pub fn row(&self, index: usize) -> RectF {
        let top = PADDING + self.row_height * index as f32;
        RectF {
            left: PADDING,
            top,
            right: self.width - PADDING - dots_width(self.dots),
            bottom: top + self.row_height,
        }
    }

    pub fn bar(&self, index: usize) -> RectF {
        let row = self.row(index);
        let top = row.top + (self.row_height - BAR_HEIGHT) / 2.0;
        RectF {
            left: row.left + BAR_LEFT,
            top,
            right: row.left + BAR_LEFT + BAR_WIDTH,
            bottom: top + BAR_HEIGHT,
        }
    }

    pub fn number(&self, index: usize) -> RectF {
        let row = self.row(index);
        RectF {
            left: row.left + NUMBER_LEFT,
            right: row.left + NUMBER_LEFT + NUMBER_WIDTH,
            ..row
        }
    }

    pub fn word(&self, index: usize) -> RectF {
        let row = self.row(index);
        RectF {
            left: word_left(),
            ..row
        }
    }

    pub fn dot_center(&self, page: usize, pages: usize) -> (f32, f32) {
        let spacing = if pages > 1 {
            DOT_SPACING.min((self.height - PADDING * 2.0) / pages as f32)
        } else {
            0.0
        };
        let first = self.height / 2.0 - spacing * pages.saturating_sub(1) as f32 / 2.0;
        (
            self.width - PADDING - DOTS_WIDTH / 2.0,
            first + spacing * page as f32,
        )
    }
}

fn word_left() -> f32 {
    PADDING + NUMBER_LEFT + NUMBER_WIDTH + WORD_GAP
}

fn dots_width(dots: bool) -> f32 {
    if dots { DOTS_WIDTH } else { 0.0 }
}

pub fn to_pixels(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).ceil() as i32
}

pub fn place(anchor: Rect, width: i32, height: i32, gap: i32, work: Rect) -> (i32, i32) {
    let x = anchor.left.min(work.right - width).max(work.left);
    let below = anchor.bottom + gap;
    let above = anchor.top - gap - height;
    let y = if below + height <= work.bottom {
        below
    } else if above >= work.top {
        above
    } else {
        (work.bottom - height).max(work.top)
    };
    (x, y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Rgb,
    pub selected: Rgb,
    pub text: Rgb,
    pub number: Rgb,
    pub accent: Rgb,
    pub dot: Rgb,
    pub dot_current: Rgb,
}

pub fn colors(light: bool, palette: Option<&[u8]>) -> Colors {
    let entry = if light { 4 } else { 1 };
    let accent = palette
        .and_then(|p| p.get(entry * 4..entry * 4 + 3))
        .and_then(|c| match c {
            [r, g, b] => Some(Rgb(*r, *g, *b)),
            _ => None,
        });
    if light {
        Colors {
            background: Rgb(0xF9, 0xF9, 0xF9),
            selected: Rgb(0xEA, 0xEA, 0xEA),
            text: Rgb(0x1A, 0x1A, 0x1A),
            number: Rgb(0x5C, 0x5C, 0x5C),
            accent: accent.unwrap_or(Rgb(0x00, 0x67, 0xC0)),
            dot: Rgb(0xA0, 0xA0, 0xA0),
            dot_current: Rgb(0x5C, 0x5C, 0x5C),
        }
    } else {
        Colors {
            background: Rgb(0x2C, 0x2C, 0x2C),
            selected: Rgb(0x3D, 0x3D, 0x3D),
            text: Rgb(0xFF, 0xFF, 0xFF),
            number: Rgb(0xC5, 0xC5, 0xC5),
            accent: accent.unwrap_or(Rgb(0x4C, 0xC2, 0xFF)),
            dot: Rgb(0x8A, 0x8A, 0x8A),
            dot_current: Rgb(0xD0, 0xD0, 0xD0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_hold_nine_words() {
        assert_eq!(
            page(0, 5),
            Page {
                start: 0,
                end: 5,
                index: 0,
                count: 1
            }
        );
        assert_eq!(
            page(10, 20),
            Page {
                start: 9,
                end: 18,
                index: 1,
                count: 3
            }
        );
        assert_eq!(
            page(19, 20),
            Page {
                start: 18,
                end: 20,
                index: 2,
                count: 3
            }
        );
        assert_eq!(page(40, 20).index, 2);
        assert_eq!(
            page(0, 0),
            Page {
                start: 0,
                end: 0,
                index: 0,
                count: 0
            }
        );
    }

    #[test]
    fn the_window_fits_the_widest_word() {
        let narrow = Layout::new(&[20.0, 30.0], 24.0, 1);
        assert_eq!(narrow.width, MIN_WIDTH);
        assert_eq!(narrow.row_height, ROW_MIN);
        assert_eq!(narrow.height, PADDING * 2.0 + ROW_MIN * 2.0);

        let wide = Layout::new(&[200.0], 40.0, 1);
        assert_eq!(wide.width, word_left() + 200.0 + WORD_RIGHT + PADDING);
        assert_eq!(wide.row_height, 50.0);

        let huge = Layout::new(&[2000.0], 24.0, 1);
        assert_eq!(huge.width, MAX_WIDTH);

        let paged = Layout::new(&[200.0], 24.0, 3);
        assert_eq!(paged.width, wide.width + DOTS_WIDTH);
    }

    #[test]
    fn rows_stack_inside_the_window() {
        let layout = Layout::new(&[100.0; 9], 24.0, 2);
        for i in 0..9 {
            let row = layout.row(i);
            assert!(row.left >= 0.0 && row.right <= layout.width);
            assert!(row.top >= 0.0 && row.bottom <= layout.height);
            if i > 0 {
                assert_eq!(row.top, layout.row(i - 1).bottom);
            }
            let bar = layout.bar(i);
            assert!(bar.top > row.top && bar.bottom < row.bottom);
            let number = layout.number(i);
            let word = layout.word(i);
            assert!(number.right <= word.left);
            assert!(word.right <= row.right);
        }
        assert_eq!(layout.row(8).bottom + PADDING, layout.height);
    }

    #[test]
    fn page_dots_sit_in_their_own_column() {
        let layout = Layout::new(&[100.0; 9], 24.0, 3);
        let row = layout.row(0);
        let mut last = 0.0;
        for p in 0..3 {
            let (x, y) = layout.dot_center(p, 3);
            assert!(x > row.right && x < layout.width);
            assert!(y > last && y < layout.height);
            last = y;
        }
        let (_, middle) = layout.dot_center(1, 3);
        assert_eq!(middle, layout.height / 2.0);
    }

    #[test]
    fn sizes_follow_the_monitor_scaling() {
        assert_eq!(to_pixels(140.0, 96), 140);
        assert_eq!(to_pixels(140.0, 144), 210);
        assert_eq!(to_pixels(36.5, 120), 46);
    }

    #[test]
    fn the_window_goes_under_the_word_and_stays_on_screen() {
        let work = Rect {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 800,
        };
        let word = Rect {
            left: 100,
            top: 200,
            right: 180,
            bottom: 220,
        };
        assert_eq!(place(word, 150, 300, 4, work), (100, 224));

        let low = Rect {
            top: 700,
            bottom: 720,
            ..word
        };
        assert_eq!(place(low, 150, 300, 4, work), (100, 396));

        let right = Rect {
            left: 950,
            right: 990,
            ..word
        };
        assert_eq!(place(right, 150, 300, 4, work).0, 850);

        let left = Rect {
            left: -50,
            right: 10,
            ..word
        };
        assert_eq!(place(left, 150, 300, 4, work).0, 0);

        let tall_work = Rect {
            bottom: 400,
            ..work
        };
        let middle = Rect {
            top: 150,
            bottom: 170,
            ..word
        };
        assert_eq!(place(middle, 150, 300, 4, tall_work), (100, 100));
    }

    #[test]
    fn colours_follow_the_theme_and_the_accent_palette() {
        let dark = colors(false, None);
        assert_eq!(dark.background, Rgb(0x2C, 0x2C, 0x2C));
        assert_eq!(dark.accent, Rgb(0x4C, 0xC2, 0xFF));
        let light = colors(true, None);
        assert_eq!(light.background, Rgb(0xF9, 0xF9, 0xF9));
        assert_eq!(light.accent, Rgb(0x00, 0x67, 0xC0));

        let palette: Vec<u8> = (0..8u8).flat_map(|i| [i, i + 10, i + 20, 0xFF]).collect();
        assert_eq!(colors(false, Some(&palette)).accent, Rgb(1, 11, 21));
        assert_eq!(colors(true, Some(&palette)).accent, Rgb(4, 14, 24));
        assert_eq!(colors(true, Some(&palette[..8])).accent, light.accent);
    }
}
