use egui::{Color32, Pos2, Ui, Vec2};

/// Generates NMEA Studio vector toolbar emblems and raster RGBA / PNG / ICO application icons.
pub struct AppBranding;

impl AppBranding {
    pub fn generate_logo_rgba(size: u32) -> egui::IconData {
        let size = size.max(16);
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        let s = size as f32;
        let half = s * 0.5;
        let aa = 2.0 / s;

        for y in 0..size {
            for x in 0..size {
                let nx = ((x as f32 + 0.5) - half) / half;
                let ny = ((y as f32 + 0.5) - half) / half;
                let pix = Self::shade_logo_pixel(nx, ny, half, aa);
                let idx = ((y * size + x) * 4) as usize;
                rgba[idx..idx + 4].copy_from_slice(&pix);
            }
        }

        egui::IconData {
            rgba,
            width: size,
            height: size,
        }
    }

    fn shade_logo_pixel(nx: f32, ny: f32, half: f32, aa: f32) -> [u8; 4] {
        let r = (nx * nx + ny * ny).sqrt();
        let box_half = 0.88;
        let corner_r = 0.24;
        let qx = nx.abs() - (box_half - corner_r);
        let qy = ny.abs() - (box_half - corner_r);
        let squircle_sdf =
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - corner_r;

        let bg_alpha = ((0.0 - squircle_sdf) / aa + 0.5).clamp(0.0, 1.0);
        if bg_alpha <= 0.0 {
            return [0u8; 4];
        }

        let mut pix = [0u8; 4];
        Self::paint_background_and_rings(&mut pix, nx, ny, r, squircle_sdf, aa, bg_alpha);
        Self::paint_compass_star(&mut pix, nx, ny, half, bg_alpha);
        Self::paint_blip_and_hub(&mut pix, nx, ny, r, aa, bg_alpha);
        pix
    }

    fn paint_background_and_rings(
        pix: &mut [u8; 4],
        nx: f32,
        ny: f32,
        r: f32,
        squircle_sdf: f32,
        aa: f32,
        bg_alpha: f32,
    ) {
        let vignette = (1.0 - (r * 0.72).clamp(0.0, 1.0)).powf(1.2);
        Self::blend(
            pix,
            0.02 + 0.06 * vignette,
            0.07 + 0.16 * vignette,
            0.14 + 0.28 * vignette,
            bg_alpha,
        );

        let rim_alpha = ((0.022 - (squircle_sdf + 0.025).abs()) / aa).clamp(0.0, 1.0) * bg_alpha;
        Self::blend(pix, 0.20, 0.78, 0.96, rim_alpha * 0.85);

        if r < 0.74 {
            let bearing_deg = nx.atan2(-ny).to_degrees().rem_euclid(360.0);
            if bearing_deg <= 72.0 {
                let sweep_t = (bearing_deg / 72.0).powf(1.5);
                let radial_fade = (1.0 - (r / 0.74)).clamp(0.0, 1.0).powf(0.6);
                Self::blend(pix, 0.08, 0.88, 0.72, sweep_t * radial_fade * 0.34 * bg_alpha);
            }
        }

        for &(ring_r, thick, alpha_mul) in &[
            (0.74_f32, 0.016_f32, 0.90_f32),
            (0.52_f32, 0.011_f32, 0.50_f32),
            (0.30_f32, 0.010_f32, 0.40_f32),
        ] {
            let a_ring = ((thick - (r - ring_r).abs()) / aa).clamp(0.0, 1.0) * alpha_mul * bg_alpha;
            Self::blend(pix, 0.22, 0.82, 1.0, a_ring);
        }

        if (0.66..=0.75).contains(&r) {
            let deg = nx.atan2(-ny).to_degrees().rem_euclid(360.0);
            let angle_rad = ((deg / 30.0).round() * 30.0).to_radians();
            let d_tick = Self::dist_to_segment(
                nx,
                ny,
                angle_rad.sin() * 0.67,
                -angle_rad.cos() * 0.67,
                angle_rad.sin() * 0.74,
                -angle_rad.cos() * 0.74,
            );
            let a_tick = ((0.012 - d_tick) / aa).clamp(0.0, 1.0) * 0.75 * bg_alpha;
            Self::blend(pix, 0.55, 0.92, 1.0, a_tick);
        }

        if r < 0.74 {
            let d_cross = nx.abs().min(ny.abs());
            let a_cross = ((0.008 - d_cross) / aa).clamp(0.0, 1.0) * 0.28 * bg_alpha;
            Self::blend(pix, 0.30, 0.85, 1.0, a_cross);
        }
    }

    fn paint_compass_star(pix: &mut [u8; 4], nx: f32, ny: f32, half: f32, bg_alpha: f32) {
        for &deg in &[45.0_f32, 135.0, 225.0, 315.0] {
            Self::paint_star_arm(
                pix,
                nx,
                ny,
                half,
                deg,
                0.45,
                90.0,
                0.085,
                (0.18, 0.68, 0.86, 0.85 * bg_alpha),
                (0.09, 0.42, 0.62, 0.85 * bg_alpha),
            );
        }
        for &deg in &[90.0_f32, 180.0, 270.0] {
            Self::paint_star_arm(
                pix,
                nx,
                ny,
                half,
                deg,
                0.66,
                45.0,
                0.145,
                (0.88, 0.97, 1.00, bg_alpha),
                (0.18, 0.62, 0.84, bg_alpha),
            );
        }
        Self::paint_star_arm(
            pix,
            nx,
            ny,
            half,
            0.0,
            0.68,
            45.0,
            0.155,
            (1.00, 0.46, 0.18, bg_alpha),
            (0.86, 0.24, 0.08, bg_alpha),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_star_arm(
        pix: &mut [u8; 4],
        nx: f32,
        ny: f32,
        half: f32,
        deg: f32,
        tip_len: f32,
        wing_deg: f32,
        wing_w: f32,
        left_col: (f32, f32, f32, f32),
        right_col: (f32, f32, f32, f32),
    ) {
        let rad = deg.to_radians();
        let tip_x = rad.sin() * tip_len;
        let tip_y = -rad.cos() * tip_len;
        let left_rad = (deg - wing_deg).to_radians();
        let right_rad = (deg + wing_deg).to_radians();

        let cov_l = Self::triangle_coverage(
            nx,
            ny,
            half,
            (0.0, 0.0),
            (tip_x, tip_y),
            (left_rad.sin() * wing_w, -left_rad.cos() * wing_w),
        );
        let cov_r = Self::triangle_coverage(
            nx,
            ny,
            half,
            (0.0, 0.0),
            (tip_x, tip_y),
            (right_rad.sin() * wing_w, -right_rad.cos() * wing_w),
        );
        Self::blend(pix, left_col.0, left_col.1, left_col.2, cov_l * left_col.3);
        Self::blend(pix, right_col.0, right_col.1, right_col.2, cov_r * right_col.3);
    }

    fn paint_blip_and_hub(pix: &mut [u8; 4], nx: f32, ny: f32, r: f32, aa: f32, bg_alpha: f32) {
        let blip_d = ((nx - 0.37).powi(2) + (ny + 0.32).powi(2)).sqrt();
        let blip_glow = ((0.085 - blip_d) / 0.085).clamp(0.0, 1.0).powi(2);
        Self::blend(pix, 0.20, 1.0, 0.55, blip_glow * 0.75 * bg_alpha);
        let blip_core = ((0.036 - blip_d) / aa).clamp(0.0, 1.0);
        Self::blend(pix, 0.75, 1.0, 0.88, blip_core * bg_alpha);

        Self::blend(pix, 0.05, 0.14, 0.24, ((0.095 - r) / aa).clamp(0.0, 1.0) * bg_alpha);
        Self::blend(pix, 0.30, 0.90, 1.00, ((0.062 - r) / aa).clamp(0.0, 1.0) * bg_alpha);
        Self::blend(pix, 1.0, 1.0, 1.0, ((0.025 - r) / aa).clamp(0.0, 1.0) * bg_alpha);
    }

    fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
        let vx = bx - ax;
        let vy = by - ay;
        let len_sq = vx * vx + vy * vy;
        let t = if len_sq > 1e-6 {
            (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = px - (ax + t * vx);
        let dy = py - (ay + t * vy);
        (dx * dx + dy * dy).sqrt()
    }

    fn triangle_coverage(
        px: f32,
        py: f32,
        half: f32,
        (ax, ay): (f32, f32),
        (bx, by): (f32, f32),
        (cx, cy): (f32, f32),
    ) -> f32 {
        let e0 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
        let e1 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
        let e2 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
        let inside = (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0);
        let min_d = Self::dist_to_segment(px, py, ax, ay, bx, by)
            .min(Self::dist_to_segment(px, py, bx, by, cx, cy))
            .min(Self::dist_to_segment(px, py, cx, cy, ax, ay));
        let signed_d = if inside { min_d } else { -min_d };
        (signed_d * half + 0.5).clamp(0.0, 1.0)
    }

    fn blend(dst: &mut [u8; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
        let sa = sa.clamp(0.0, 1.0);
        if sa <= 0.0 {
            return;
        }
        let da = dst[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a > 1e-5 {
            let dr = dst[0] as f32 / 255.0;
            let dg = dst[1] as f32 / 255.0;
            let db = dst[2] as f32 / 255.0;
            dst[0] = (((sr * sa + dr * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round()
                as u8;
            dst[1] = (((sg * sa + dg * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round()
                as u8;
            dst[2] = (((sb * sa + db * da * (1.0 - sa)) / out_a).clamp(0.0, 1.0) * 255.0).round()
                as u8;
            dst[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    pub fn draw_toolbar_badge(ui: &mut Ui, size: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter_at(rect);
        let c = rect.center();
        let r = size * 0.46;
        let cr = egui::CornerRadius::same((size * 0.22) as u8);

        painter.rect_filled(rect.shrink(1.0), cr, Color32::from_rgb(10, 28, 48));
        painter.rect_stroke(
            rect.shrink(1.0),
            cr,
            egui::Stroke::new(1.2, Color32::from_rgb(50, 195, 245)),
            egui::StrokeKind::Inside,
        );
        painter.circle_stroke(c, r * 0.80, egui::Stroke::new(1.0, Color32::from_rgb(45, 175, 225)));

        let w = r * 0.22;
        let triangles = [
            (
                vec![Pos2::new(c.x, c.y + r * 0.78), Pos2::new(c.x - w, c.y), Pos2::new(c.x + w, c.y)],
                Color32::from_rgb(210, 240, 255),
            ),
            (
                vec![Pos2::new(c.x - r * 0.75, c.y), Pos2::new(c.x, c.y - w * 0.85), Pos2::new(c.x, c.y + w * 0.85)],
                Color32::from_rgb(75, 195, 240),
            ),
            (
                vec![Pos2::new(c.x + r * 0.75, c.y), Pos2::new(c.x, c.y - w * 0.85), Pos2::new(c.x, c.y + w * 0.85)],
                Color32::from_rgb(75, 195, 240),
            ),
            (
                vec![Pos2::new(c.x, c.y - r * 0.82), Pos2::new(c.x + w, c.y), Pos2::new(c.x - w, c.y)],
                Color32::from_rgb(255, 110, 45),
            ),
        ];
        for (pts, col) in triangles {
            painter.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        }
        painter.circle_filled(c, r * 0.18, Color32::from_rgb(80, 230, 255));
    }

    pub fn encode_rgba_to_png(icon: &egui::IconData) -> Vec<u8> {
        let (w, h) = (icon.width, icon.height);
        let mut raw_scanlines = Vec::with_capacity(((w * 4 + 1) * h) as usize);
        for y in 0..h {
            raw_scanlines.push(0u8);
            let row_start = (y * w * 4) as usize;
            raw_scanlines.extend_from_slice(&icon.rgba[row_start..row_start + (w * 4) as usize]);
        }

        let zlib = Self::zlib_stored(&raw_scanlines);
        let mut png = Vec::with_capacity(zlib.len() + 128);
        png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        Self::write_png_chunk(&mut png, b"IHDR", &ihdr);
        Self::write_png_chunk(&mut png, b"IDAT", &zlib);
        Self::write_png_chunk(&mut png, b"IEND", &[]);
        png
    }

    pub fn encode_logo_ico(sizes: &[u32]) -> Vec<u8> {
        let payloads: Vec<(u32, Vec<u8>)> = sizes
            .iter()
            .map(|&sz| (sz, Self::encode_ico_dib(sz)))
            .collect();

        let count = payloads.len() as u16;
        let mut ico = Vec::new();
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&count.to_le_bytes());

        let mut offset = 6 + (payloads.len() as u32) * 16;
        for (sz, data) in &payloads {
            let dim_byte = if *sz >= 256 { 0u8 } else { *sz as u8 };
            ico.push(dim_byte);
            ico.push(dim_byte);
            ico.push(0);
            ico.push(0);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in payloads {
            ico.extend_from_slice(&data);
        }
        ico
    }

    fn encode_ico_dib(sz: u32) -> Vec<u8> {
        let icon = Self::generate_logo_rgba(sz);
        let xor_bytes = (sz * sz * 4) as usize;
        let mask_row_bytes = (sz.div_ceil(32) * 4) as usize;
        let mut dib = Vec::with_capacity(40 + xor_bytes + mask_row_bytes * sz as usize);

        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&(sz as i32).to_le_bytes());
        dib.extend_from_slice(&((sz * 2) as i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&0u32.to_le_bytes());
        dib.extend_from_slice(&(xor_bytes as u32).to_le_bytes());
        dib.extend_from_slice(&[0u8; 16]);

        for y in (0..sz).rev() {
            for x in 0..sz {
                let idx = ((y * sz + x) * 4) as usize;
                dib.extend_from_slice(&[
                    icon.rgba[idx + 2],
                    icon.rgba[idx + 1],
                    icon.rgba[idx],
                    icon.rgba[idx + 3],
                ]);
            }
        }
        for y in (0..sz).rev() {
            let mut row_mask = vec![0u8; mask_row_bytes];
            for x in 0..sz {
                let idx = ((y * sz + x) * 4) as usize;
                if icon.rgba[idx + 3] == 0 {
                    row_mask[(x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
            dib.extend_from_slice(&row_mask);
        }
        dib
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        let mut crc_buf = Vec::with_capacity(4 + data.len());
        crc_buf.extend_from_slice(tag);
        crc_buf.extend_from_slice(data);
        out.extend_from_slice(&Self::crc32(&crc_buf).to_be_bytes());
    }

    fn zlib_stored(raw: &[u8]) -> Vec<u8> {
        let mut zlib = Vec::with_capacity(raw.len() + 64);
        zlib.extend_from_slice(&[0x78, 0x01]);
        let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            zlib.push(if i + 1 == chunks.len() { 0x01 } else { 0x00 });
            let len = chunk.len() as u16;
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(chunk);
        }
        let (mut s1, mut s2) = (1u32, 0u32);
        for &b in raw {
            s1 = (s1 + b as u32) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
        zlib
    }
}

pub fn generate_app_logo_rgba(size: u32) -> egui::IconData {
    AppBranding::generate_logo_rgba(size)
}

pub fn draw_app_logo_badge(ui: &mut Ui, size: f32) {
    AppBranding::draw_toolbar_badge(ui, size);
}

pub fn encode_rgba_to_png(icon: &egui::IconData) -> Vec<u8> {
    AppBranding::encode_rgba_to_png(icon)
}

pub fn encode_app_logo_ico(sizes: &[u32]) -> Vec<u8> {
    AppBranding::encode_logo_ico(sizes)
}
