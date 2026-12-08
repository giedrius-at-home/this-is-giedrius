//! Figures about whole numbers in bits: a register to flip, the tree of
//! patterns, the number wheel, and bytes in memory.

use learn_types::FigureSpec;

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// A row of bits to flip, read as a number.
#[derive(Clone, Debug)]
pub struct BitRegister {
    bits: u32,
    value: u64,
    /// Also read it as two's complement.
    signed: bool,
    /// Group the bits in fours and show the hex digits.
    hex: bool,
    /// Buttons to add and take one.
    count: bool,
    /// A button to flip every bit.
    flip: bool,
    /// The bits the last button changed, to show a carry rippling.
    changed: u64,
}

impl BitRegister {
    pub fn new(spec: &FigureSpec) -> Self {
        let bits = u32::try_from(spec.whole("bits", 8).clamp(1, 16)).unwrap_or(8);
        let mut me = Self {
            bits,
            value: 0,
            signed: spec.flag("signed"),
            hex: spec.flag("hex"),
            count: spec.flag("count"),
            flip: spec.flag("flip"),
            changed: 0,
        };
        me.value = me.wrapped(spec.whole("value", 0));
        me
    }

    fn mask(&self) -> u64 {
        (1_u64 << self.bits) - 1
    }

    /// `value` as this many bits hold it (negatives as two's complement).
    #[allow(clippy::cast_sign_loss)]
    fn wrapped(&self, value: i64) -> u64 {
        (value as u64) & self.mask()
    }

    /// The bits read as two's complement.
    #[allow(clippy::cast_possible_wrap)]
    pub fn as_signed(&self) -> i64 {
        let top = 1_u64 << (self.bits - 1);
        if self.value & top == 0 {
            self.value as i64
        } else {
            self.value as i64 - (1_i64 << self.bits)
        }
    }

    fn binary(&self) -> String {
        format!("{:0width$b}", self.value, width = self.bits as usize)
    }

    fn hex_text(&self) -> String {
        let digits = self.bits.div_ceil(4) as usize;
        format!("0x{:0digits$X}", self.value)
    }

    fn set(&mut self, to: u64) {
        let to = to & self.mask();
        self.changed = self.value ^ to;
        self.value = to;
    }
}

impl Figure for BitRegister {
    fn size(&self) -> (u32, u32) {
        (400, if self.hex { 176 } else { 146 })
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let bits = f64::from(self.bits);
        let cell = (392.0 / bits).min(44.0);
        let left = (400.0 - cell * bits) / 2.0;
        let small = self.bits > 8;
        for i in (0..self.bits).rev() {
            let x = left + f64::from(self.bits - 1 - i) * cell;
            let on = self.value >> i & 1 == 1;
            let top = self.signed && i == self.bits - 1;
            let weight = 1_u64 << i;
            let label = match (small, top) {
                (false, true) => format!("−{weight}"),
                (false, false) => weight.to_string(),
                (true, _) => format!("2{}", superscript(i)),
            };
            svg.text(
                (x + cell / 2.0, 16.0),
                if small {
                    "lf-mid lf-tiny lf-muted"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &label,
            );
            let flashed = self.changed >> i & 1 == 1;
            let class = match (on, flashed) {
                (true, true) => "lf-bit lf-on lf-flash",
                (true, false) => "lf-bit lf-on",
                (false, true) => "lf-bit lf-flash",
                (false, false) => "lf-bit",
            };
            let name = format!("Bit {i}, worth {weight}: {}", if on { "on" } else { "off" });
            svg.hit(&format!("bit:{i}"), &name, |s| {
                s.rect((x + 2.0, 24.0, cell - 4.0, 46.0), 6.0, class);
                s.text(
                    (x + cell / 2.0, 54.0),
                    if on {
                        "lf-mid lf-digit lf-on-ink"
                    } else {
                        "lf-mid lf-digit"
                    },
                    if on { "1" } else { "0" },
                );
            });
        }
        let mut y = 92.0;
        if self.hex {
            // A bracket under each group of four, with its hex digit.
            let groups = self.bits.div_ceil(4);
            for g in 0..groups {
                let low = g * 4;
                let high = (low + 3).min(self.bits - 1);
                let x1 = left + f64::from(self.bits - 1 - high) * cell + 4.0;
                let x2 = left + f64::from(self.bits - low) * cell - 4.0;
                let digit = self.value >> low & 0xF;
                svg.path(&format!("M{x1} 76 v6 H{x2} v-6"), "lf-none lf-line");
                svg.text(
                    ((x1 + x2) / 2.0, 102.0),
                    "lf-mid lf-digit",
                    &format!("{digit:X}"),
                );
            }
            y = 126.0;
        }
        if !small && !self.hex {
            // The sum of the places that are on.
            let parts: Vec<String> = (0..self.bits)
                .rev()
                .filter(|i| self.value >> i & 1 == 1)
                .map(|i| {
                    if self.signed && i == self.bits - 1 {
                        format!("−{}", 1_u64 << i)
                    } else {
                        (1_u64 << i).to_string()
                    }
                })
                .collect();
            let total = if self.signed {
                self.as_signed().to_string()
            } else {
                self.value.to_string()
            };
            let sum = match parts.len() {
                0 => "no bit is on".to_owned(),
                1 => format!("= {}", total.replace('-', "−")),
                _ => format!(
                    "{} = {}",
                    parts.join(" + ").replace("+ −", "− "),
                    total.replace('-', "−")
                ),
            };
            svg.text((200.0, y), "lf-mid lf-muted", &sum);
            y += 30.0;
        }
        let mut reading = format!("{}", self.value);
        if self.signed {
            reading = format!(
                "unsigned {}  ·  signed {}",
                self.value,
                minus(self.as_signed())
            );
        }
        if self.hex {
            reading = format!("{reading}  ·  hex {}", self.hex_text());
        }
        svg.text((200.0, y), "lf-mid lf-big", &reading);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = Vec::new();
        if self.count {
            controls.push(button("dec", "− 1", true));
            controls.push(button("inc", "+ 1", true));
        }
        if self.flip {
            controls.push(button("flip", "Flip every bit", true));
        }
        controls
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("bit:").and_then(|i| i.parse::<u32>().ok())
            && i < self.bits
        {
            self.value ^= 1 << i;
            self.changed = 0;
        }
        match action.pressed() {
            Some("inc") => self.set(self.value.wrapping_add(1)),
            Some("dec") => self.set(self.value.wrapping_sub(1)),
            Some("flip") => self.set(!self.value),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let mut out = format!("{} bits {}: {}", self.bits, self.binary(), self.value);
        if self.signed {
            out.push_str(&format!(
                " unsigned, {} as two's complement",
                minus(self.as_signed())
            ));
        }
        if self.hex {
            out.push_str(&format!(", {} in hex", self.hex_text()));
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "value" => want.parse() == Ok(self.value),
            "signed" => want.parse() == Ok(self.as_signed()),
            "hex" => u64::from_str_radix(want.trim_start_matches("0x"), 16) == Ok(self.value),
            "ones" => want.parse() == Ok(self.value.count_ones()),
            _ => false,
        })
    }
}

/// A number with a real minus sign.
pub fn minus(value: i64) -> String {
    value.to_string().replace('-', "−")
}

/// A number with a real minus sign and its thousands apart, for a value
/// that is read and not typed ("−2 147 483 648").
pub fn minus_grouped(value: i64) -> String {
    let size = grouped(u128::from(value.unsigned_abs()));
    if value < 0 {
        format!("−{size}")
    } else {
        size
    }
}

/// `n` as superscript digits.
pub fn superscript(n: u32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    n.to_string()
        .chars()
        .filter_map(|c| c.to_digit(10).map(|d| DIGITS[d as usize]))
        .collect()
}

/// Every pattern `n` bits can make, as a tree that doubles at each bit.
#[derive(Clone, Debug)]
pub struct Patterns {
    bits: u32,
}

impl Patterns {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bits: u32::try_from(spec.whole("bits", 3).clamp(1, 64)).unwrap_or(3),
        }
    }

    fn count(&self) -> u128 {
        1_u128 << self.bits
    }

    /// Something of about that size.
    fn like(&self) -> &'static str {
        match self.bits {
            1 => "a switch: off or on",
            2..=3 => "few enough to list",
            4 => "one hex digit",
            5..=7 => "the letters of an alphabet, with room",
            8 => "a byte: one character, or one colour channel of a pixel",
            9..=10 => "about a thousand",
            11..=15 => "thousands",
            16 => "enough to number every token of a 50 000 word vocabulary",
            17..=20 => "about a million at 20 bits",
            21..=30 => "about a billion at 30 bits",
            31..=32 => "every IPv4 address; every byte of 4 GiB of memory",
            33..=40 => "about a trillion at 40 bits",
            41..=48 => "the 48-bit addresses most x86-64 systems use",
            49..=59 => "counted in bytes, petabytes: a large storage system",
            _ => "about 18 quintillion at 64 bits: the size of a u64",
        }
    }
}

impl Figure for Patterns {
    fn size(&self) -> (u32, u32) {
        (400, 230)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let depth = self.bits.min(6);
        let row = 150.0 / f64::from(depth.max(1));
        // The tree: every pattern splits in two at each new bit.
        for level in 0..=depth {
            let nodes = 1_u32 << level;
            let y = 20.0 + f64::from(level) * row;
            for node in 0..nodes {
                let x = 400.0 * (f64::from(node) + 0.5) / f64::from(nodes);
                if level < depth {
                    for child in 0..2 {
                        let below = 1_u32 << (level + 1);
                        let cx = 400.0 * (f64::from(node * 2 + child) + 0.5) / f64::from(below);
                        svg.line((x, y), (cx, y + row), "lf-line lf-thin");
                    }
                }
                let r = if nodes > 16 { 2.0 } else { 3.5 };
                svg.circle(
                    (x, y),
                    r,
                    if level == depth {
                        "lf-dot lf-on"
                    } else {
                        "lf-dot"
                    },
                );
            }
        }
        if self.bits <= 4 {
            // Few enough to write each one under its leaf.
            let leaves = 1_u32 << self.bits;
            for leaf in 0..leaves {
                let x = 400.0 * (f64::from(leaf) + 0.5) / f64::from(leaves);
                let text = format!("{leaf:0width$b}", width = self.bits as usize);
                svg.text((x, 190.0), "lf-mid lf-mono lf-tiny", &text);
            }
        } else if self.bits > depth {
            svg.text(
                (200.0, 190.0),
                "lf-mid lf-small lf-muted",
                &format!(
                    "… and it doubles {} more times below this",
                    self.bits - depth
                ),
            );
        }
        svg.text(
            (200.0, 220.0),
            "lf-mid lf-big",
            &format!("{} bits → {} patterns", self.bits, grouped(self.count())),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "bits",
            "Bits",
            (1.0, 64.0, 1.0),
            f64::from(self.bits),
            format!("{}", self.bits),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bits) = action.set("bits") {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                self.bits = (bits.round() as u32).clamp(1, 64);
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} bits make {} patterns: {}.",
            self.bits,
            grouped(self.count()),
            self.like()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            key == "bits" && want.parse() == Ok(self.bits)
        })
    }
}

/// Four bits on a wheel: adding one steps round it, and somewhere it wraps.
#[derive(Clone, Debug)]
pub struct NumberWheel {
    value: u8,
    signed: bool,
    /// The step just taken wrapped past the seam.
    wrapped: bool,
    last: Option<(u8, bool)>,
    /// The owner may switch between the two readings.
    switch: bool,
}

impl NumberWheel {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            value: u8::try_from(spec.whole("value", 0).rem_euclid(16)).unwrap_or(0),
            signed: spec.flag("signed"),
            wrapped: false,
            last: None,
            switch: !spec.flag("fixed"),
        }
    }

    fn read(&self, value: u8) -> i32 {
        if self.signed && value >= 8 {
            i32::from(value) - 16
        } else {
            i32::from(value)
        }
    }

    fn step(&mut self, up: bool) {
        let from = self.value;
        let to = if up {
            (from + 1) % 16
        } else {
            (from + 15) % 16
        };
        let (before, after) = (self.read(from), self.read(to));
        self.wrapped = if up { after < before } else { after > before };
        self.last = Some((from, up));
        self.value = to;
    }
}

impl Figure for NumberWheel {
    fn size(&self) -> (u32, u32) {
        (360, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (cx, cy, r) = (180.0, 160.0, 104.0);
        svg.circle((cx, cy), r, "lf-none lf-line");
        // The seam: where one more step jumps to the far end of the range.
        let seam = if self.signed { 8.0 } else { 0.0 };
        let angle =
            |position: f64| (position / 16.0) * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        let a = angle(seam - 0.5);
        svg.line(
            (cx + (r - 16.0) * a.cos(), cy + (r - 16.0) * a.sin()),
            (cx + (r + 16.0) * a.cos(), cy + (r + 16.0) * a.sin()),
            "lf-bad-line",
        );
        for v in 0..16_u8 {
            let a = angle(f64::from(v));
            let here = v == self.value;
            let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
            svg.hit(&format!("at:{v}"), &format!("Go to {v:04b}"), |s| {
                s.circle(
                    (x, y),
                    if here { 15.0 } else { 12.0 },
                    if here { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (x, y + 4.5),
                    if here {
                        "lf-mid lf-small lf-bold lf-on-ink"
                    } else {
                        "lf-mid lf-small"
                    },
                    &minus(i64::from(self.read(v))),
                );
            });
            let (bx, by) = (cx + (r + 34.0) * a.cos(), cy + (r + 34.0) * a.sin());
            svg.text(
                (bx, by + 4.0),
                if here {
                    "lf-mid lf-mono lf-small lf-bold"
                } else {
                    "lf-mid lf-mono lf-tiny lf-muted"
                },
                &format!("{v:04b}"),
            );
        }
        svg.text(
            (cx, cy - 6.0),
            "lf-mid lf-big lf-mono",
            &format!("{:04b}", self.value),
        );
        svg.text(
            (cx, cy + 22.0),
            "lf-mid lf-big",
            &minus(i64::from(self.read(self.value))),
        );
        if self.wrapped {
            svg.text((cx, cy + 46.0), "lf-mid lf-small lf-bad", "wrapped");
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = vec![button("dec", "− 1", true), button("inc", "+ 1", true)];
        if self.switch {
            controls.push(toggle("signed", "Read as two's complement", self.signed));
        }
        controls
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("inc") => self.step(true),
            Some("dec") => self.step(false),
            Some("signed") if self.switch => {
                self.signed = !self.signed;
                self.wrapped = false;
                self.last = None;
            }
            _ => {}
        }
        if let Some(v) = action.hit("at:").and_then(|v| v.parse::<u8>().ok())
            && v < 16
        {
            self.value = v;
            self.wrapped = false;
            self.last = None;
        }
    }

    fn readout(&self) -> String {
        let now = minus(i64::from(self.read(self.value)));
        let kind = if self.signed {
            "two's complement"
        } else {
            "unsigned"
        };
        match self.last {
            Some((from, up)) => {
                let before = minus(i64::from(self.read(from)));
                let step = if up { "+ 1" } else { "− 1" };
                if self.wrapped {
                    format!(
                        "{from:04b} {step} = {:04b}. Read as {kind}, {before} {step} wrapped round to {now}: an overflow.",
                        self.value
                    )
                } else {
                    format!(
                        "{from:04b} {step} = {:04b}: {before} {step} = {now} ({kind}).",
                        self.value
                    )
                }
            }
            None => format!("{:04b} is {now} ({kind}).", self.value),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "value" => want.parse() == Ok(self.value),
            "signed" => self.signed && want.parse() == Ok(self.read(self.value)),
            "wrapped" => (want == "1") == self.wrapped,
            "reading" => (want == "signed") == self.signed,
            _ => false,
        })
    }
}

const BYTE_CLASS: [&str; 4] = ["lf-c1", "lf-c2", "lf-c4", "lf-c5"];

/// One 32-bit number laid into four bytes of memory, either way round.
#[derive(Clone, Debug)]
pub struct ByteOrder {
    preset: usize,
    little: bool,
}

const ORDER_VALUES: [u32; 4] = [0x1234_5678, 0x0000_0001, 0xDEAD_BEEF, 0x0000_0102];

impl ByteOrder {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            preset: usize::try_from(spec.whole("preset", 0).clamp(0, 3)).unwrap_or(0),
            little: !spec.flag("big"),
        }
    }

    fn value(&self) -> u32 {
        ORDER_VALUES[self.preset]
    }

    /// The bytes as memory holds them, lowest address first, each with its
    /// rank in the number (0 = most significant).
    fn laid(&self) -> Vec<(u8, usize)> {
        let big = self.value().to_be_bytes();
        let mut bytes: Vec<(u8, usize)> = big.iter().copied().zip(0..).collect();
        if self.little {
            bytes.reverse();
        }
        bytes
    }
}

impl Figure for ByteOrder {
    fn size(&self) -> (u32, u32) {
        (400, 220)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-small lf-muted",
            "the number, as you write it",
        );
        let big = self.value().to_be_bytes();
        let slot = |i: usize| 88.0 + 58.0 * i as f64;
        for (i, byte) in big.iter().enumerate() {
            svg.rect((slot(i), 24.0, 52.0, 38.0), 6.0, BYTE_CLASS[i]);
            svg.text(
                (slot(i) + 26.0, 49.0),
                "lf-mid lf-digit",
                &format!("{byte:02X}"),
            );
        }
        svg.text((80.0, 48.0), "lf-end lf-mono lf-muted", "0x");
        svg.text((88.0, 78.0), "lf-tiny lf-muted", "most significant");
        svg.text(
            (314.0, 78.0),
            "lf-end lf-tiny lf-muted",
            "least significant",
        );
        for (at, (byte, rank)) in self.laid().into_iter().enumerate() {
            svg.line(
                (slot(rank) + 26.0, 84.0),
                (slot(at) + 26.0, 134.0),
                "lf-line lf-thin",
            );
            svg.rect((slot(at), 136.0, 52.0, 38.0), 6.0, BYTE_CLASS[rank]);
            svg.text(
                (slot(at) + 26.0, 161.0),
                "lf-mid lf-digit",
                &format!("{byte:02X}"),
            );
            svg.text(
                (slot(at) + 26.0, 190.0),
                "lf-mid lf-mono lf-tiny lf-muted",
                &format!("0x100{at}"),
            );
        }
        svg.text(
            (200.0, 212.0),
            "lf-mid lf-small lf-muted",
            "memory, lowest address on the left",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "preset",
                "Number",
                &["0x12345678", "1", "0xDEADBEEF", "258"],
                self.preset,
            ),
            pick(
                "order",
                "Byte order",
                &["Little-endian", "Big-endian"],
                usize::from(!self.little),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(preset) = action.picked("preset") {
            self.preset = preset.min(3);
        }
        if let Some(order) = action.picked("order") {
            self.little = order == 0;
        }
    }

    fn readout(&self) -> String {
        let laid = self.laid();
        let (first, rank) = laid[0];
        format!(
            "{}: the lowest address holds 0x{first:02X}, the {} significant byte of 0x{:08X}.",
            if self.little {
                "Little-endian"
            } else {
                "Big-endian"
            },
            if rank == 3 { "least" } else { "most" },
            self.value()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "order" => (want == "little") == self.little,
            "first" => u8::from_str_radix(want, 16) == Ok(self.laid()[0].0),
            _ => false,
        })
    }
}

/// Four bytes, read four ways: the bits do not say what they mean.
#[derive(Clone, Debug)]
pub struct Reinterpret {
    /// As memory holds them, lowest address first.
    bytes: [u8; 4],
    /// The hex digit a pressed key replaces: 0 is the first byte's high
    /// digit, 7 the last byte's low one.
    selected: usize,
}

const REINTERPRET: [[u8; 4]; 4] = [
    [0x48, 0x69, 0x21, 0x00],
    [0x00, 0x00, 0x80, 0x3F],
    [0xFF, 0xFF, 0xFF, 0xFF],
    [0x00, 0x00, 0x00, 0x80],
];

impl Reinterpret {
    pub fn new(spec: &FigureSpec) -> Self {
        let preset = usize::try_from(spec.whole("preset", 0).clamp(0, 3)).unwrap_or(0);
        Self {
            bytes: REINTERPRET[preset],
            selected: 0,
        }
    }

    fn text(&self) -> String {
        self.bytes
            .iter()
            .map(|b| {
                if b.is_ascii_graphic() || *b == b' ' {
                    char::from(*b)
                } else {
                    '·'
                }
            })
            .collect()
    }

    fn float(&self) -> String {
        let f = f32::from_le_bytes(self.bytes);
        if f.is_nan() {
            "NaN (not a number)".to_owned()
        } else if f != 0.0 && (f.abs() < 1e-4 || f.abs() >= 1e9) {
            format!("{f:e}").replace('-', "−")
        } else {
            f.to_string().replace('-', "−")
        }
    }
}

impl Figure for Reinterpret {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            "four bytes in memory: press a digit, then give it a value",
        );
        for (i, byte) in self.bytes.iter().enumerate() {
            let x = 62.0 + 72.0 * i as f64;
            svg.rect((x, 22.0, 60.0, 40.0), 6.0, BYTE_CLASS[i]);
            for (n, digit) in [byte >> 4, byte & 0xF].into_iter().enumerate() {
                let id = format!("nibble:{}", i * 2 + n);
                let chosen = self.selected == i * 2 + n;
                svg.hit(&id, &format!("Byte {i}, digit {digit:X}: choose it"), |s| {
                    s.rect(
                        (x + 4.0 + 26.0 * n as f64, 26.0, 26.0, 32.0),
                        4.0,
                        if chosen {
                            "lf-clear lf-chosen"
                        } else {
                            "lf-clear"
                        },
                    );
                    s.text(
                        (x + 17.0 + 26.0 * n as f64, 49.0),
                        "lf-mid lf-digit",
                        &format!("{digit:X}"),
                    );
                });
            }
            svg.text(
                (x + 30.0, 78.0),
                "lf-mid lf-mono lf-tiny lf-muted",
                &format!("0x100{i}"),
            );
        }
        let rows = [
            ("as text (ASCII)", format!("\"{}\"", self.text())),
            (
                "as u32",
                grouped(u128::from(u32::from_le_bytes(self.bytes))),
            ),
            (
                "as i32",
                minus_grouped(i64::from(i32::from_le_bytes(self.bytes))),
            ),
            ("as f32", self.float()),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 112.0 + 34.0 * i as f64;
            svg.line((40.0, y - 22.0), (360.0, y - 22.0), "lf-rule");
            svg.text((48.0, y), "lf-muted", label);
            svg.text((352.0, y), "lf-end lf-bold lf-mono", value);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let preset = REINTERPRET.iter().position(|p| *p == self.bytes);
        let byte = self.bytes[self.selected / 2];
        let digit = if self.selected.is_multiple_of(2) {
            byte >> 4
        } else {
            byte & 0xF
        };
        vec![
            pick(
                "digit",
                "Chosen digit",
                &[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F",
                ],
                usize::from(digit),
            ),
            pick(
                "preset",
                "Start from",
                &["48 69 21 00", "00 00 80 3F", "FF FF FF FF", "00 00 00 80"],
                preset.unwrap_or(usize::MAX),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(preset) = action.picked("preset") {
            self.bytes = REINTERPRET[preset.min(3)];
            self.selected = 0;
        }
        if let Some(n) = action.hit("nibble:").and_then(|n| n.parse::<usize>().ok())
            && n < 8
        {
            self.selected = n;
        }
        if let Some(digit) = action.picked("digit").and_then(|d| u8::try_from(d).ok())
            && digit < 16
        {
            // Set the chosen digit and move on to the next, as typing does.
            let byte = &mut self.bytes[self.selected / 2];
            *byte = if self.selected.is_multiple_of(2) {
                (*byte & 0x0F) | digit << 4
            } else {
                (*byte & 0xF0) | digit
            };
            self.selected = (self.selected + 1).min(7);
        }
    }

    fn readout(&self) -> String {
        format!(
            "Bytes {:02X} {:02X} {:02X} {:02X}: text \"{}\", u32 {}, i32 {}, f32 {}.",
            self.bytes[0],
            self.bytes[1],
            self.bytes[2],
            self.bytes[3],
            self.text(),
            u32::from_le_bytes(self.bytes),
            minus(i64::from(i32::from_le_bytes(self.bytes))),
            self.float()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "u32" => want.parse() == Ok(u32::from_le_bytes(self.bytes)),
            "i32" => want.parse() == Ok(i32::from_le_bytes(self.bytes)),
            "f32" => want
                .parse::<f32>()
                .is_ok_and(|f| f == f32::from_le_bytes(self.bytes)),
            "text" => self.text().trim_end_matches('·') == want,
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::fig;

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn a_register_reads_its_bits() {
        let mut r = BitRegister::new(&fig("bit-register").set("bits", 8).set("signed", 1));
        for bit in ["bit:5", "bit:2", "bit:0"] {
            r.act(&hit(bit));
        }
        assert!(r.reached("value=37"));
        assert!(r.reached("ones=3&hex=0x25"));
        r.act(&press("flip"));
        r.act(&press("inc"));
        assert!(r.reached("signed=-37"), "{}", r.readout());
        assert!(r.draw().contains("data-hit=\"bit:7\""));
        let wide = BitRegister::new(
            &fig("bit-register")
                .set("bits", 16)
                .set("value", -1)
                .set("hex", 1),
        );
        assert!(wide.reached("hex=FFFF"));
        assert!(wide.readout().contains("0xFFFF"));
    }

    #[test]
    fn a_carry_ripples() {
        let mut r = BitRegister::new(
            &fig("bit-register")
                .set("bits", 4)
                .set("value", 7)
                .set("count", 1),
        );
        r.act(&press("inc"));
        assert!(r.reached("value=8"));
        assert_eq!(r.changed, 0b1111);
        r.act(&press("dec"));
        r.act(&press("dec"));
        assert!(r.reached("value=6"));
    }

    #[test]
    fn patterns_double() {
        let mut p = Patterns::new(&fig("patterns"));
        assert!(p.readout().starts_with("3 bits make 8 patterns"));
        p.act(&Action::Set("bits".into(), 64.0));
        assert!(
            p.readout()
                .contains("18\u{202f}446\u{202f}744\u{202f}073\u{202f}709\u{202f}551\u{202f}616")
        );
        assert!(!p.draw().is_empty());
    }

    #[test]
    fn the_wheel_wraps_at_its_seam() {
        let mut w = NumberWheel::new(&fig("number-wheel").set("value", 15));
        w.act(&press("inc"));
        assert!(w.reached("value=0&wrapped=1"));
        w.act(&press("signed"));
        w.act(&hit("at:7"));
        w.act(&press("inc"));
        assert!(w.reached("signed=-8&wrapped=1"), "{}", w.readout());
        w.act(&press("inc"));
        assert!(w.reached("signed=-7&wrapped=0"));
        assert!(w.draw().contains("−8"));
    }

    #[test]
    fn bytes_lie_either_way_round() {
        let mut b = ByteOrder::new(&fig("byte-order"));
        assert!(b.reached("order=little&first=78"));
        b.act(&Action::Pick("order".into(), 1));
        assert!(b.reached("order=big&first=12"));
        assert!(b.readout().contains("most significant"));
    }

    #[test]
    fn bytes_mean_what_the_reader_says() {
        let mut r = Reinterpret::new(&fig("reinterpret"));
        assert!(r.reached("text=Hi!"));
        r.act(&Action::Pick("preset".into(), 1));
        assert!(r.reached("f32=1"), "{}", r.readout());
        r.act(&Action::Pick("preset".into(), 2));
        assert!(r.reached("i32=-1&u32=4294967295"));
        r.act(&Action::Pick("preset".into(), 3));
        r.act(&hit("nibble:0"));
        for digit in [0x4, 0xF, 0x4, 0xB] {
            r.act(&Action::Pick("digit".into(), digit));
        }
        r.act(&hit("nibble:7"));
        r.act(&Action::Pick("digit".into(), 0));
        r.act(&hit("nibble:6"));
        r.act(&Action::Pick("digit".into(), 0));
        assert_eq!(r.bytes, [0x4F, 0x4B, 0x00, 0x00]);
        assert!(r.reached("text=OK"), "{}", r.readout());
    }
}
