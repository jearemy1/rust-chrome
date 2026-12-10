//! Local ISO 18004 Byte-mode QR code SVG generator (zero external dependencies).

#[derive(Clone, Copy)]
struct VersionSpec {
    version: usize,
    ec_level_bits: u8, // M = 0b00, L = 0b01
    ec_per_block: usize,
    g1_blocks: usize,
    g1_data_cw: usize,
    g2_blocks: usize,
    g2_data_cw: usize,
    align: &'static [usize],
}

const SPECS: &[VersionSpec] = &[
    VersionSpec { version: 1,  ec_level_bits: 0b00, ec_per_block: 10, g1_blocks: 1, g1_data_cw: 16, g2_blocks: 0, g2_data_cw: 0,  align: &[] },
    VersionSpec { version: 2,  ec_level_bits: 0b00, ec_per_block: 16, g1_blocks: 1, g1_data_cw: 28, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 18] },
    VersionSpec { version: 3,  ec_level_bits: 0b00, ec_per_block: 26, g1_blocks: 1, g1_data_cw: 44, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 22] },
    VersionSpec { version: 4,  ec_level_bits: 0b00, ec_per_block: 18, g1_blocks: 2, g1_data_cw: 32, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 26] },
    VersionSpec { version: 5,  ec_level_bits: 0b00, ec_per_block: 24, g1_blocks: 2, g1_data_cw: 43, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 30] },
    VersionSpec { version: 6,  ec_level_bits: 0b00, ec_per_block: 16, g1_blocks: 4, g1_data_cw: 27, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 34] },
    VersionSpec { version: 7,  ec_level_bits: 0b00, ec_per_block: 18, g1_blocks: 4, g1_data_cw: 31, g2_blocks: 0, g2_data_cw: 0,  align: &[6, 22, 38] },
    VersionSpec { version: 8,  ec_level_bits: 0b00, ec_per_block: 22, g1_blocks: 2, g1_data_cw: 38, g2_blocks: 2, g2_data_cw: 39, align: &[6, 24, 42] },
    VersionSpec { version: 9,  ec_level_bits: 0b00, ec_per_block: 22, g1_blocks: 3, g1_data_cw: 36, g2_blocks: 2, g2_data_cw: 37, align: &[6, 26, 46] },
    VersionSpec { version: 10, ec_level_bits: 0b00, ec_per_block: 26, g1_blocks: 4, g1_data_cw: 43, g2_blocks: 1, g2_data_cw: 44, align: &[6, 28, 50] },
    VersionSpec { version: 11, ec_level_bits: 0b00, ec_per_block: 30, g1_blocks: 1, g1_data_cw: 50, g2_blocks: 4, g2_data_cw: 51, align: &[6, 30, 54] },
    VersionSpec { version: 12, ec_level_bits: 0b00, ec_per_block: 22, g1_blocks: 6, g1_data_cw: 36, g2_blocks: 2, g2_data_cw: 37, align: &[6, 32, 58] },
    VersionSpec { version: 13, ec_level_bits: 0b00, ec_per_block: 22, g1_blocks: 8, g1_data_cw: 37, g2_blocks: 1, g2_data_cw: 38, align: &[6, 34, 62] },
    VersionSpec { version: 14, ec_level_bits: 0b00, ec_per_block: 24, g1_blocks: 4, g1_data_cw: 40, g2_blocks: 5, g2_data_cw: 41, align: &[6, 26, 46, 66] },
    VersionSpec { version: 14, ec_level_bits: 0b01, ec_per_block: 30, g1_blocks: 3, g1_data_cw: 115, g2_blocks: 1, g2_data_cw: 116, align: &[6, 26, 46, 66] },
];

fn gf_mul(mut x: u8, mut y: u8) -> u8 {
    let mut r = 0u8;
    for _ in 0..8 {
        if y & 1 != 0 {
            r ^= x;
        }
        let hi = x & 0x80;
        x <<= 1;
        if hi != 0 {
            x ^= 0x1D; // 0x11D mod 256
        }
        y >>= 1;
    }
    r
}

fn gf_pow(exp: usize) -> u8 {
    let mut v = 1u8;
    for _ in 0..exp {
        v = gf_mul(v, 2);
    }
    v
}

fn rs_generator(degree: usize) -> Vec<u8> {
    let mut g = vec![1u8];
    for i in 0..degree {
        let root = gf_pow(i);
        let mut next = vec![0u8; g.len() + 1];
        for (j, &coef) in g.iter().enumerate() {
            next[j] ^= coef;
            next[j + 1] ^= gf_mul(coef, root);
        }
        g = next;
    }
    g
}

fn rs_remainder(data: &[u8], ec_len: usize) -> Vec<u8> {
    let poly = rs_generator(ec_len);
    let mut rem = vec![0u8; ec_len];
    for &b in data {
        let factor = b ^ rem[0];
        rem.copy_within(1.., 0);
        rem[ec_len - 1] = 0;
        for (r, &g) in rem.iter_mut().zip(poly.iter().skip(1)) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

fn push_bits(buf: &mut Vec<u8>, bit_len: &mut usize, val: u32, width: usize) {
    for shift in (0..width).rev() {
        let bit = ((val >> shift) & 1) as u8;
        let idx = *bit_len / 8;
        if idx >= buf.len() {
            buf.push(0);
        }
        if bit != 0 {
            buf[idx] |= 1 << (7 - (*bit_len % 8));
        }
        *bit_len += 1;
    }
}

fn encode_data(bytes: &[u8], spec: &VersionSpec) -> Vec<u8> {
    let data_cw = spec.g1_blocks * spec.g1_data_cw + spec.g2_blocks * spec.g2_data_cw;
    let total_bits = data_cw * 8;
    let mut buf = Vec::with_capacity(data_cw);
    let mut bit_len = 0usize;

    // Byte mode = 0100
    push_bits(&mut buf, &mut bit_len, 0b0100, 4);
    let count_bits = if spec.version <= 9 { 8 } else { 16 };
    push_bits(&mut buf, &mut bit_len, bytes.len() as u32, count_bits);
    for &b in bytes {
        push_bits(&mut buf, &mut bit_len, b as u32, 8);
    }
    let term = (total_bits - bit_len).min(4);
    push_bits(&mut buf, &mut bit_len, 0, term);
    while !bit_len.is_multiple_of(8) {
        push_bits(&mut buf, &mut bit_len, 0, 1);
    }
    buf.resize(buf.len().max(data_cw.min(bit_len / 8)), 0);
    let mut pad_idx = 0usize;
    while buf.len() < data_cw {
        buf.push(if pad_idx.is_multiple_of(2) { 0xEC } else { 0x11 });
        pad_idx += 1;
    }

    // Split into blocks + compute RS EC + interleave.
    let mut blocks: Vec<&[u8]> = Vec::new();
    let mut ec_blocks: Vec<Vec<u8>> = Vec::new();
    let mut off = 0usize;
    for _ in 0..spec.g1_blocks {
        let slice = &buf[off..off + spec.g1_data_cw];
        off += spec.g1_data_cw;
        ec_blocks.push(rs_remainder(slice, spec.ec_per_block));
        blocks.push(slice);
    }
    for _ in 0..spec.g2_blocks {
        let slice = &buf[off..off + spec.g2_data_cw];
        off += spec.g2_data_cw;
        ec_blocks.push(rs_remainder(slice, spec.ec_per_block));
        blocks.push(slice);
    }

    let max_d = spec.g1_data_cw.max(spec.g2_data_cw);
    let mut out = Vec::with_capacity(data_cw + blocks.len() * spec.ec_per_block);
    for col in 0..max_d {
        for blk in &blocks {
            if col < blk.len() {
                out.push(blk[col]);
            }
        }
    }
    for col in 0..spec.ec_per_block {
        for ec in &ec_blocks {
            out.push(ec[col]);
        }
    }
    out
}

fn format_bits(ec_level_bits: u8, mask: u8) -> u16 {
    let data = ((ec_level_bits as u16) << 3) | (mask as u16);
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if (rem >> (i + 10)) & 1 != 0 {
            rem ^= 0x537 << i;
        }
    }
    ((data << 10) | rem) ^ 0x5412
}

fn version_bits(version: usize) -> u32 {
    let mut rem = (version as u32) << 12;
    for i in (0..6).rev() {
        if (rem >> (i + 12)) & 1 != 0 {
            rem ^= 0x1F25 << i;
        }
    }
    ((version as u32) << 12) | rem
}

struct Matrix {
    n: usize,
    mods: Vec<bool>,
    func: Vec<bool>,
}

impl Matrix {
    fn new(n: usize) -> Self {
        Self {
            n,
            mods: vec![false; n * n],
            func: vec![false; n * n],
        }
    }

    fn set_func(&mut self, r: usize, c: usize, dark: bool) {
        let idx = r * self.n + c;
        self.mods[idx] = dark;
        self.func[idx] = true;
    }

    fn get(&self, r: usize, c: usize) -> bool {
        self.mods[r * self.n + c]
    }

    fn draw_finder(&mut self, r0: isize, c0: isize) {
        for dr in -1..=7 {
            for dc in -1..=7 {
                let rr = r0 + dr;
                let cc = c0 + dc;
                if rr >= 0 && cc >= 0 && (rr as usize) < self.n && (cc as usize) < self.n {
                    let in_border = dr == 0 || dr == 6 || dc == 0 || dc == 6;
                    let in_core = (2..=4).contains(&dr) && (2..=4).contains(&dc);
                    let in_box = (0..=6).contains(&dr) && (0..=6).contains(&dc);
                    self.set_func(rr as usize, cc as usize, in_box && (in_border || in_core));
                }
            }
        }
    }

    fn draw_alignment(&mut self, cr: usize, cc: usize) {
        for dr in -2isize..=2 {
            for dc in -2isize..=2 {
                let r = (cr as isize + dr) as usize;
                let c = (cc as isize + dc) as usize;
                if self.func[r * self.n + c] {
                    continue;
                }
                let dark = dr.abs() == 2 || dc.abs() == 2 || (dr == 0 && dc == 0);
                self.set_func(r, c, dark);
            }
        }
    }

    fn draw_functions(&mut self, spec: &VersionSpec) {
        let n = self.n;
        self.draw_finder(0, 0);
        self.draw_finder(0, (n - 7) as isize);
        self.draw_finder((n - 7) as isize, 0);

        for i in 8..(n - 8) {
            self.set_func(6, i, i.is_multiple_of(2));
            self.set_func(i, 6, i.is_multiple_of(2));
        }

        for &ar in spec.align {
            for &ac in spec.align {
                if !self.func[ar * n + ac] {
                    self.draw_alignment(ar, ac);
                }
            }
        }

        // Dark module
        self.set_func(4 * spec.version + 9, 8, true);

        // Reserve format areas (actual bits written per mask)
        for i in 0..9 {
            if i != 6 {
                self.set_func(8, i, false);
                self.set_func(i, 8, false);
            }
        }
        for i in 0..8 {
            self.set_func(8, n - 1 - i, false);
            if i < 7 {
                self.set_func(n - 1 - i, 8, false);
            }
        }

        // Version info for >= 7
        if spec.version >= 7 {
            let vbits = version_bits(spec.version);
            for i in 0..18 {
                let dark = (vbits >> i) & 1 != 0;
                let a = n - 11 + (i % 3);
                let b = i / 3;
                self.set_func(a, b, dark);
                self.set_func(b, a, dark);
            }
        }
    }

    fn place_codewords(&mut self, codewords: &[u8]) {
        let n = self.n;
        let mut bit_idx = 0usize;
        let total_data_bits = codewords.len() * 8;
        let mut right_col = (n as isize) - 1;
        let mut upward = true;
        while right_col > 0 {
            if right_col == 6 {
                right_col -= 1;
            }
            for step in 0..n {
                let r = if upward { n - 1 - step } else { step };
                for dx in 0..=1 {
                    let c = (right_col - dx) as usize;
                    let idx = r * n + c;
                    if !self.func[idx] {
                        let bit = if bit_idx < total_data_bits {
                            (codewords[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1 != 0
                        } else {
                            false
                        };
                        self.mods[idx] = bit;
                        bit_idx += 1;
                    }
                }
            }
            upward = !upward;
            right_col -= 2;
        }
    }

    fn write_format(&mut self, ec_level_bits: u8, mask: u8) {
        let bits = format_bits(ec_level_bits, mask);
        let n = self.n;
        for i in 0..=5 {
            self.set_func(8, i, (bits >> i) & 1 != 0);
        }
        self.set_func(8, 7, (bits >> 6) & 1 != 0);
        self.set_func(8, 8, (bits >> 7) & 1 != 0);
        self.set_func(7, 8, (bits >> 8) & 1 != 0);
        for i in 9..15 {
            self.set_func(14 - i, 8, (bits >> i) & 1 != 0);
        }
        for i in 0..8 {
            self.set_func(n - 1 - i, 8, (bits >> i) & 1 != 0);
        }
        for i in 8..15 {
            self.set_func(8, n - 15 + i, (bits >> i) & 1 != 0);
        }
    }

    fn apply_mask(&mut self, mask: u8) {
        let n = self.n;
        for r in 0..n {
            for c in 0..n {
                let idx = r * n + c;
                if self.func[idx] {
                    continue;
                }
                let flip = match mask {
                    0 => (r + c).is_multiple_of(2),
                    1 => r.is_multiple_of(2),
                    2 => c.is_multiple_of(3),
                    3 => (r + c).is_multiple_of(3),
                    4 => (r / 2 + c / 3).is_multiple_of(2),
                    5 => (r * c).is_multiple_of(2) && (r * c).is_multiple_of(3),
                    6 => ((r * c) % 2 + (r * c) % 3).is_multiple_of(2),
                    _ => ((r + c) % 2 + (r * c) % 3).is_multiple_of(2),
                };
                if flip {
                    self.mods[idx] = !self.mods[idx];
                }
            }
        }
    }

    fn penalty(&self) -> usize {
        let n = self.n;
        let mut score = 0usize;
        // Rule 1: runs of >= 5 same-color modules
        for r in 0..n {
            let mut run_h = 0usize;
            let mut prev_h = false;
            let mut run_v = 0usize;
            let mut prev_v = false;
            for c in 0..n {
                let h = self.get(r, c);
                if c == 0 || h != prev_h {
                    if run_h >= 5 {
                        score += 3 + (run_h - 5);
                    }
                    run_h = 1;
                    prev_h = h;
                } else {
                    run_h += 1;
                }
                let v = self.get(c, r);
                if c == 0 || v != prev_v {
                    if run_v >= 5 {
                        score += 3 + (run_v - 5);
                    }
                    run_v = 1;
                    prev_v = v;
                } else {
                    run_v += 1;
                }
            }
            if run_h >= 5 {
                score += 3 + (run_h - 5);
            }
            if run_v >= 5 {
                score += 3 + (run_v - 5);
            }
        }
        // Rule 2: 2x2 blocks
        for r in 0..(n - 1) {
            for c in 0..(n - 1) {
                let b = self.get(r, c);
                if b == self.get(r, c + 1)
                    && b == self.get(r + 1, c)
                    && b == self.get(r + 1, c + 1)
                {
                    score += 3;
                }
            }
        }
        // Rule 4: dark ratio
        let dark = self.mods.iter().filter(|&&b| b).count();
        let pct = (dark * 100) / (n * n);
        let diff = pct.abs_diff(50);
        score += (diff / 5) * 10;
        score
    }
}

/// Encode `text` (UTF-8 bytes, trimmed safely at 458 bytes max) as an ISO 18004 QR SVG string.
pub fn qr_svg(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Truncate cleanly on UTF-8 char boundary to max supported byte capacity (458 bytes).
    let mut end = trimmed.len().min(458);
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &trimmed.as_bytes()[..end];

    let spec = SPECS.iter().find(|s| {
        let cap = s.g1_blocks * s.g1_data_cw + s.g2_blocks * s.g2_data_cw;
        let overhead = if s.version <= 9 { 2 } else { 3 }; // 4+8+4 bits vs 4+16+4 bits
        cap >= bytes.len() + overhead
    })?;

    let codewords = encode_data(bytes, spec);
    let n = spec.version * 4 + 17;
    let mut base = Matrix::new(n);
    base.draw_functions(spec);
    base.place_codewords(&codewords);

    let mut best_mods = Vec::new();
    let mut best_pen = usize::MAX;
    for mask in 0..8u8 {
        let mut m = Matrix {
            n: base.n,
            mods: base.mods.clone(),
            func: base.func.clone(),
        };
        m.apply_mask(mask);
        m.write_format(spec.ec_level_bits, mask);
        let p = m.penalty();
        if p < best_pen {
            best_pen = p;
            best_mods = m.mods;
        }
    }

    let quiet = 4usize;
    let size = n + quiet * 2;
    let mut path = String::with_capacity(n * n * 8);
    for r in 0..n {
        for c in 0..n {
            if best_mods[r * n + c] {
                use std::fmt::Write;
                let _ = write!(path, "M{},{}h1v1h-1z", c + quiet, r + quiet);
            }
        }
    }

    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges"><rect width="{size}" height="{size}" fill="#ffffff"/><path d="{path}" fill="#111111"/></svg>"##
    ))
}

#[cfg(test)]
mod tests {
    use super::qr_svg;

    #[test]
    fn generates_valid_qr_svg_with_finder_corners() {
        assert!(qr_svg("").is_none());
        assert!(qr_svg("   ").is_none());

        let svg = qr_svg("https://www.google.com/search?q=rust").expect("qr svg");
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("viewBox=\"0 0 "));
        assert!(svg.contains("fill=\"#ffffff\""));
        assert!(svg.contains("fill=\"#111111\""));
        // Top-left finder top-left corner at quiet offset (4,4) must be dark.
        assert!(svg.contains("M4,4h1v1h-1z"));

        // Long URL uses higher version (up to V14 ECC-L).
        let long_url = format!("https://example.com/{}", "a".repeat(380));
        let long_svg = qr_svg(&long_url).expect("long url qr");
        assert!(long_svg.contains("viewBox=\"0 0 81 81\"")); // V14 = 73 + 8 quiet
    }
}
