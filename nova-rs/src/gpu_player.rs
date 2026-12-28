//! Native music, volume and ducking tiles. Paint only the visible surface;
//! the waveform keeps peak values, not PCM or a growing playback history.
use super::*;
use crate::native::Deck;
use serde_json::json;

const TXT: Color32 = rgb(255, 249, 245);
const SUB: Color32 = rgb(199, 195, 195);
const BINS: usize = 448;
const WHITE: Color32 = Color32::WHITE;

fn shade(c: Color32, k: f32) -> Color32 {
    c.gamma_multiply(k.clamp(0., 1.))
}
fn stroke(ui: &Ui, a: Pos2, b: Pos2, width: f32, c: Color32) {
    ui.painter().line_segment([a, b], (width, c));
}
fn badge(ui: &Ui, r: Rect, s: &str, size: f32, c: Color32, align: Align) {
    if r.width() < 1. || s.is_empty() {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(
        s.replace(['\r', '\n'], " "),
        FontId::new(size, FontFamily::Name("boss".into())),
        c,
    );
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.sections[0].format.extra_letter_spacing = if size > 22. {
        -size * 0.04
    } else {
        -size * 0.024
    };
    let text = ui.painter().layout_job(job);
    let x = match align {
        Align::Min => r.left(),
        Align::Center => r.center().x - text.size().x / 2.,
        Align::Max => r.right() - text.size().x,
    };
    ui.painter()
        .galley(pos2(x, r.center().y - text.size().y / 2.), text, c)
}
fn fill_stop(mesh: &mut Mesh, x: f32, top: f32, bottom: f32, color: Color32) {
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(x, top), color);
    mesh.colored_vertex(pos2(x, bottom), Color32::TRANSPARENT);
    if idx > 0 {
        mesh.add_triangle(idx - 2, idx - 1, idx);
        mesh.add_triangle(idx - 1, idx, idx + 1)
    }
}
fn gradient(ui: &Ui, r: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for &(y, c) in stops {
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(r.left(), y), c);
        mesh.colored_vertex(pos2(r.right(), y), c);
        if i > 0 {
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i, i + 1)
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
fn star(ui: &Ui, c: Pos2, s: f32, k: Color32) {
    for i in 0..4 {
        let v = Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32) * s;
        stroke(ui, c - v, c + v, s * 0.27, k)
    }
}
fn wave_icon(ui: &Ui, c: Pos2, size: f32, k: Color32) {
    for (i, len) in [0.27, 0.68, 1., 0.46, 0.2].iter().enumerate() {
        let x = c.x + size * 0.23 * (i as f32 - 2.);
        let h = size * len * 0.5;
        stroke(ui, pos2(x, c.y - h), pos2(x, c.y + h), 1.6, k);
    }
}
fn eq_icon(ui: &Ui, c: Pos2, k: Color32) {
    for (i, offset) in [1., 5., -4.].iter().enumerate() {
        let x = c.x + (i as f32 - 1.) * 6.;
        stroke(ui, pos2(x, c.y - 8.), pos2(x, c.y + 8.), 1.4, k);
        stroke(
            ui,
            pos2(x - 2., c.y + offset),
            pos2(x + 2., c.y + offset),
            2.,
            k,
        );
    }
}
fn chevron(ui: &Ui, c: Pos2, axis: Vec2, k: Color32) {
    let a = axis.rot90() * 4.5;
    let b = axis * 2.;
    ui.painter()
        .add(Shape::line(vec![c + a - b, c + b, c - a - b], (1., k)));
}
fn triangle(ui: &Ui, c: Pos2, s: f32, dir: f32, k: Color32) {
    ui.painter().add(Shape::convex_polygon(
        vec![
            c + vec2(-s * 0.65 * dir, -s),
            c + vec2(-s * 0.65 * dir, s),
            c + vec2(s * dir, 0.),
        ],
        k,
        Stroke::NONE,
    ));
}
fn controls(ui: &Ui, c: Pos2, icon: &str, s: f32, k: Color32) {
    match icon {
        "add" => {
            stroke(ui, c - vec2(s, 0.), c + vec2(s, 0.), 1.6, k);
            stroke(ui, c - vec2(0., s), c + vec2(0., s), 1.6, k);
        }
        "pause" => {
            for dx in [-0.46, 0.46] {
                let u = vec2(dx * s, 0.);
                fill(
                    ui,
                    Rect::from_center_size(c + u, vec2(s * 0.47, s * 1.95)),
                    2,
                    k,
                );
            }
        }
        "play" => triangle(ui, c, s, 1., k),
        _ => {
            let sign = if icon == "prev" { -1. } else { 1. };
            let v = vec2(sign * s, 0.);
            let h = vec2(0., s * 0.9);
            triangle(ui, c - v * 0.2, s * 0.85, sign, k);
            stroke(ui, c + v - h, c + v + h, s * 0.3, k);
        }
    }
}
const SCENES: [&[u8]; 4] = [
    include_bytes!("../assets/local0.webp"),
    include_bytes!("../assets/local1.webp"),
    include_bytes!("../assets/local2.webp"),
    include_bytes!("../assets/local3.webp"),
];

/// Keep just the current landscape on the GPU. A channel with no media
/// session never creates a texture or shows a previous local cover.
pub fn landscape(ctx: &Context, index: Option<usize>) -> Option<TextureHandle> {
    type Scene = (usize, Option<TextureHandle>);
    let id = Id::new("local-landscape");
    let Some(index) = index.map(|i| i % SCENES.len()) else {
        ctx.data_mut(|m| m.remove::<Scene>(id));
        return None;
    };
    if let Some((key, t)) = ctx.data(|m| m.get_temp::<Scene>(id))
        && key == index
    {
        return t;
    }
    let tex = ::image::load_from_memory(SCENES[index]).ok().map(|img| {
        let rgba = img.into_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        ctx.load_texture(
            "local-art",
            ColorImage::from_rgba_unmultiplied(size, &rgba),
            TextureOptions::LINEAR,
        )
    });
    ctx.data_mut(|m| m.insert_temp(id, (index, tex.clone())));
    tex
}
fn album(ui: &Ui, r: Rect, n: &Nova, d: &Deck, compact: bool, tiny: bool) {
    let (w, h) = (r.width(), r.height());
    let rad = if w >= 250. { 26 } else { 20 };
    let b = if d.joined { 0 } else { rad };
    let corners = CornerRadius {
        nw: rad,
        ne: rad,
        sw: b,
        se: b,
    };
    let whole = |t: &TextureHandle, tint: Color32| {
        Image::new((t.id(), r.size()))
            .tint(tint)
            .corner_radius(corners)
            .paint_at(ui, r)
    };
    ui.painter().rect_filled(r, corners, d.base);
    if let Some(t) = &n.backdrop {
        whole(t, WHITE)
    }
    let (iw, ih) = content_size(w, h);
    let start = r.top() + h * 0.34;
    let scene = landscape(ui.ctx(), d.current.filter(|_| n.cover.is_none()));
    if let Some(t) = scene {
        let size = t.size_vec2();
        let scale = (w / size.x).max(h / size.y);
        let uv_size = r.size() / (size * scale);
        let offset = (Vec2::splat(1.) - uv_size) * vec2(0.5, 0.55);
        Image::new((t.id(), r.size()))
            .uv(Rect::from_min_size(offset.to_pos2(), uv_size))
            .corner_radius(corners)
            .paint_at(ui, r);
    } else if let Some(t) = &n.cover {
        let track = Id::new("album-fade");
        let fade = if n.p.motion {
            let now = ui.input(|i| i.time);
            let start = ui.data_mut(|m| {
                let pair = m.get_temp_mut_or_insert_with(track, || (t.id(), now));
                if pair.0 != t.id() {
                    *pair = (t.id(), now)
                }
                pair.1
            });
            let amount = ((now - start) as f32 / 0.32).clamp(0., 1.);
            if amount < 1. {
                ui.ctx().request_repaint()
            }
            amount
        } else {
            1.
        };
        if iw <= 250. {
            let width = (0.96 * iw).min(ih);
            let size = vec2(width, width);
            let tr = Rect::from_center_size(pos2(r.center().x, r.top() + h * 0.35), size);
            let visible = tr.intersect(r);
            let uv = Rect::from_min_max(
                ((visible.min - tr.min) / size).to_pos2(),
                ((visible.max - tr.min) / size).to_pos2(),
            );
            let round = (width * 0.08) as u8;
            Image::new((t.id(), visible.size()))
                .uv(uv)
                .tint(shade(WHITE, fade))
                .corner_radius(round)
                .paint_at(ui, visible);
        } else {
            let height_limit = if ih <= 255. { ih * 0.47 } else { ih * 0.56 };
            let width_limit = if ih <= 255. { iw * 0.33 } else { iw * 0.51 };
            let image_size = t.size_vec2() / ui.ctx().pixels_per_point();
            let scale = height_limit.min(width_limit) / image_size.max_elem().max(1.);
            let size = image_size * scale.min(1.);
            let center = pos2(
                r.center().x,
                if ih <= 255. {
                    r.top() + h * 0.33
                } else {
                    start
                },
            );
            let cover = Rect::from_center_size(center, size);
            let radius = (size.min_elem() * 0.08).round() as u8;
            for k in 1..=4 {
                let b = cover
                    .translate(vec2(0., k as f32 * 1.6))
                    .expand(k as f32 * 1.6);
                fill(ui, b, radius + 2 * k, shade(Color32::BLACK, 0.038 * fade));
            }
            Image::new((t.id(), size))
                .tint(shade(WHITE, fade))
                .corner_radius(radius)
                .paint_at(ui, cover);
            ui.painter()
                .rect_stroke(cover, radius, (1., shade(WHITE, 0.09)), StrokeKind::Outside);
        }
    } else {
        // A small triangle fan keeps the empty state soft without allocating a texture.
        let mut mesh = Mesh::default();
        let center = pos2(r.center().x, r.top() + h * 0.34);
        mesh.colored_vertex(center, shade(d.ac, 0.22));
        for i in 0..=32 {
            let t = Vec2::angled(std::f32::consts::TAU * i as f32 / 32.);
            mesh.colored_vertex(center + t * vec2(w * 0.50, h * 0.34), Color32::TRANSPARENT);
            if i > 0 {
                mesh.add_triangle(0, i, i + 1)
            }
        }
        ui.painter().add(Shape::mesh(mesh));
        let sz = (ih * 0.14).clamp(28., 64.);
        glyph(
            ui,
            Rect::from_center_size(pos2(r.center().x, start), Vec2::splat(sz + 4.)),
            "\u{e8d6}",
            sz,
            shade(d.ac, 0.42),
        )
    }
    let y = r.bottom();
    let bottom = y - (b as f32).max(h.min(200.) * 0.1);
    let (fade_start, half) = if compact || tiny {
        (r.top() + h * 0.25, y - h * 0.36)
    } else {
        (y - 190., y - 115.)
    };
    gradient(
        ui,
        r,
        &[
            (fade_start.max(r.top() + rad as f32), Color32::TRANSPARENT),
            (half, shade(d.base, if tiny { 0.65 } else { 0.72 })),
            (bottom, d.base),
        ],
    );
    let rc = CornerRadius {
        nw: 0,
        ne: 0,
        sw: b,
        se: b,
    };
    ui.painter()
        .with_clip_rect(Rect::from_min_max(pos2(r.left(), bottom), r.max))
        .rect_filled(r, rc, d.base);
    if !compact {
        let compact_logo = w < 376.;
        let pad = if w <= 465. { 18. } else { 25. };
        let p = r.min + vec2(pad, if w <= 465. { 27. } else { 30. });
        star(
            ui,
            p + vec2(11., 0.),
            if compact_logo { 8. } else { 10. },
            d.ac,
        );
        badge(
            ui,
            Rect::from_min_size(p + vec2(31., -13.), vec2(78., 26.)),
            "NOVA",
            if compact_logo { 16. } else { 19. },
            TXT,
            Align::Min,
        );
    }
}

fn app_name(s: &str) -> String {
    let key = s
        .to_lowercase()
        .trim_end_matches(".exe")
        .replace([' ', '\t', '.', '_', '-'], "");
    match key.as_str() {
        "яндексмузыка" => "yandexmusic".to_owned(),
        "googlechrome" => "chrome".to_owned(),
        "microsoftedge" => "msedge".to_owned(),
        "медиаплеер" => "musicui".to_owned(),
        _ => key,
    }
}
fn update_wave(ui: &Ui, m: &media::Snapshot, apps: &[audio::Channel], wave: &mut Vec<f32>) -> f32 {
    let stamp = Id::new((&m.source, &m.title, &m.artist, m.duration.to_bits()));
    let track = ui.id().with("wave-track");
    if wave.len() != BINS || ui.data(|s| s.get_temp::<Id>(track)) != Some(stamp) {
        ui.data_mut(|s| s.insert_temp(track, stamp));
        wave.clear();
        wave.resize(BINS, 0.)
    }
    if !m.playing || m.duration <= 0. || m.source.is_empty() {
        return 0.;
    }
    let source = app_name(&m.source);
    let peak = apps
        .iter()
        .filter(|a| !a.muted && a.volume > 0. && app_name(&a.app) == source)
        .map(|a| a.peak)
        .fold(0., f32::max)
        .clamp(0., 1.);
    let bin = ((m.position / m.duration * BINS as f64) as usize).min(BINS - 1);
    let id = ui.id().with("seek-track");
    let pending = ui.data(|s| s.get_temp::<(Id, f64, f64)>(id));
    let now = ui.input(|i| i.time);
    if !ui.ctx().is_being_dragged(id)
        && !pending.is_some_and(|(key, start, _)| key == stamp && now - start < 0.6)
        && let Some(v) = wave.get_mut(bin)
    {
        *v = v.max(peak)
    }
    (peak.sqrt() * 2.).min(1.)
}
// Analyze only a selected local track, on first hover. Source Reader operates
// on a worker; no COM object, sample buffer or open file survives the job.
mod local_wave {
    use super::*;
    use std::{
        path::Path,
        sync::{Arc, OnceLock},
    };
    use windows::{
        Win32::{
            Media::MediaFoundation::*,
            System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        },
        core::HSTRING,
    };
    const N: usize = 110;
    type Peaks = [f32; N];
    type ResultCell = Arc<OnceLock<Peaks>>;
    type Cache = (usize, ResultCell);
    fn key() -> Id {
        Id::new("local-waveform")
    }
    pub fn invalidate(c: &Context, index: Option<usize>) {
        c.data_mut(|s| {
            if s.get_temp::<Cache>(key())
                .is_some_and(|(id, _)| Some(id) != index)
            {
                s.remove::<Cache>(key())
            }
        });
    }
    pub fn on_hover(c: &Context, d: &Deck, duration: f64) -> Option<ResultCell> {
        let id = d.current?;
        if !duration.is_finite() || duration <= 0. {
            return None;
        }
        if let Some((cached, cell)) = c.data(|s| s.get_temp::<Cache>(key()))
            && cached == id
        {
            return Some(cell);
        }
        let file = d.files.get(id)?.clone();
        let cell: ResultCell = Arc::new(OnceLock::new());
        c.data_mut(|s| s.insert_temp(key(), (id, Arc::clone(&cell))));
        let destination = Arc::downgrade(&cell);
        let _ = thread::Builder::new()
            .name("NOVA waveform".into())
            .spawn(move || {
                if let Some(peaks) = decode(&file, duration, || destination.strong_count() == 0)
                    && let Some(cache) = destination.upgrade()
                {
                    let _ = cache.set(peaks);
                }
            });
        Some(cell)
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: created only after both initializations succeed. All
            // Source Reader objects are released on this same thread first.
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }
    pub(super) fn decode(path: &Path, duration: f64, cancel: impl Fn() -> bool) -> Option<Peaks> {
        if cancel() || !path.is_absolute() || path.metadata().ok()?.len() >= 100 * 1024 * 1024 {
            return None;
        }
        let start = Instant::now();
        // SAFETY: independent MTA worker. Reads the local path selected by
        // the user. Source Reader owns the PCM buffers during each iteration.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
            if MFStartup(MF_VERSION, MFSTARTUP_LITE).is_err() {
                CoUninitialize();
                return None;
            }
            let _runtime = Apartment;
            let file = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&file, None).ok()?;
            let audio = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .ok()?;
            reader.SetStreamSelection(audio, true).ok()?;
            let pcm = MFCreateMediaType().ok()?;
            pcm.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
            pcm.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
            pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
            reader.SetCurrentMediaType(audio, None, &pcm).ok()?;
            let actual = reader.GetCurrentMediaType(audio).ok()?;
            if actual.GetGUID(&MF_MT_SUBTYPE).ok()? != MFAudioFormat_PCM
                || actual.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).ok()? != 16
            {
                return None;
            }
            let rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).ok()? as usize;
            let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).ok()? as usize;
            if rate == 0 || !(1..=32).contains(&channels) {
                return None;
            }
            let mut out = [0f32; N];
            let mut counts = [0u32; N];
            let stride = (rate / 3200).max(1);
            let mut received = false;
            loop {
                if cancel() || start.elapsed() > Duration::from_secs(30) {
                    return None;
                }
                let (mut flags, mut time, mut sample) = (0, 0, None);
                reader
                    .ReadSample(
                        audio,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut time),
                        Some(&mut sample),
                    )
                    .ok()?;
                if flags
                    & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0)
                        as u32
                    != 0
                {
                    return None;
                }
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer().ok()?;
                    let (mut ptr, mut len) = (std::ptr::null_mut(), 0);
                    buffer.Lock(&mut ptr, None, Some(&mut len)).ok()?;
                    if !ptr.is_null() && len > 0 {
                        // SAFETY: Lock provided exactly len readable bytes, no
                        // alignment assumed. The slice ends before Unlock.
                        let bytes = std::slice::from_raw_parts(ptr, len as usize);
                        let offset = time.max(0) as f64 * 1e-7;
                        for (frame, pcm) in
                            bytes.chunks_exact(2 * channels).enumerate().step_by(stride)
                        {
                            let t = offset + frame as f64 / rate as f64;
                            let bin = ((t / duration * N as f64) as usize).min(N - 1);
                            let amplitude = i16::from_le_bytes([pcm[0], pcm[1]]) as f32 / 32768.;
                            out[bin] += amplitude * amplitude;
                            counts[bin] += 1;
                            received = true;
                        }
                    }
                    buffer.Unlock().ok()?;
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
            }
            if !received {
                return None;
            }
            for (v, n) in out.iter_mut().zip(counts) {
                *v = (*v / n.max(1) as f32).sqrt()
            }
            let max = out.iter().copied().fold(0.001, f32::max);
            Some(out.map(|v| 0.1 + 0.85 * v / max))
        }
    }
}

fn wave(ui: &Ui, r: Rect, data: &[f32], ac: Color32, normalized: bool) {
    if data.is_empty() {
        return;
    }
    let count = (r.width() / 5.).clamp(8., 94.) as usize;
    let mut mesh = Mesh::default();
    let mut pts = Vec::with_capacity(count * 2 + 2);
    let mut prev = r.left_bottom();
    let mut cursor = prev;
    for i in 0..=count {
        let end = if i == count {
            r.right_bottom()
        } else {
            let a = i * data.len() / count;
            let b = (i + 1) * data.len() / count;
            let sum = data[a..b]
                .iter()
                .map(|v| {
                    if normalized {
                        *v
                    } else {
                        (v * 2.).min(1.).powf(0.6)
                    }
                })
                .sum::<f32>();
            let y = r.bottom() - r.height() * sum / (b - a).max(1) as f32;
            pos2(r.left() + (i as f32 + 0.5) * r.width() / count as f32, y)
        };
        let next = if i == count { end } else { prev.lerp(end, 0.5) };
        let mid = cursor.lerp(prev, 0.5).lerp(prev.lerp(next, 0.5), 0.5);
        for p in [mid, next] {
            pts.push(p);
            fill_stop(&mut mesh, p.x, p.y, r.bottom(), shade(ac, 0.62))
        }
        cursor = next;
        prev = end;
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().add(Shape::line(pts, (1., shade(ac, 0.7))));
}

fn keyboard_range(response: &Response, ui: &Ui, level: f32, step: f32) -> Option<f32> {
    if !response.has_focus() {
        return None;
    }
    ui.input(|i| {
        if i.key_pressed(Key::Home) {
            Some(0.)
        } else if i.key_pressed(Key::End) {
            Some(1.)
        } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
            Some((level - step).max(0.))
        } else if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
            Some((level + step).min(1.))
        } else {
            None
        }
    })
}
fn fraction(r: Rect, p: Pos2) -> f32 {
    ((p.x - r.left()) / r.width().max(1.)).clamp(0., 1.)
}
fn timeline(ui: &mut Ui, r: Rect, n: &mut Nova, d: &mut Deck, compact: bool, pulse: f32) {
    let m = &n.m;
    let length = m.duration.max(0.);
    let can_seek = m.can_seek && length > 0.;
    let long = length >= 3600.;
    let tsize = if compact {
        11.
    } else if r.width() < 405. {
        12.
    } else {
        13.
    };
    let side = tsize
        * (if long {
            4.25
        } else if length >= 600. {
            3.05
        } else {
            2.45
        });
    let bar = r.shrink2(vec2(side + if tsize == 13. { 10. } else { 5. }, 0.));
    if bar.width() < 10. {
        return;
    }
    let id = ui.id().with("seek-track");
    let response = ui.interact(
        bar,
        id,
        if can_seek {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let active = response.hovered() || response.has_focus() || response.dragged();
    let pointer = response
        .interact_pointer_pos()
        .or_else(|| response.hover_pos())
        .map(|p| fraction(bar, p));
    let now = ui.input(|i| i.time);
    let stamp = Id::new((&m.source, &m.title, &m.artist, m.duration.to_bits()));
    let mut sec = m.position;
    if let Some((track, t, pos)) = ui.data(|s| s.get_temp::<(Id, f64, f64)>(id)) {
        if track == stamp && now - t < 0.6 {
            sec = pos
        }
    }
    let mut seek = None;
    if can_seek {
        if response.dragged()
            || response.clicked()
            || response.drag_stopped()
            || response.is_pointer_button_down_on()
        {
            if let Some(p) = pointer {
                sec = p as f64 * length;
                if response.clicked() || response.drag_stopped() {
                    seek = Some(sec)
                }
            }
        }
        if let Some(p) = keyboard_range(&response, ui, (sec / length) as f32, 5. / length as f32) {
            sec = p as f64 * length;
            seek = Some(sec)
        }
    }
    let part = if length > 0. {
        (sec / length).clamp(0., 1.) as f32
    } else {
        0.
    };
    let y = bar.center().y;
    let a = pos2(bar.left(), y);
    let b = pos2(bar.right(), y);
    let cursor = a.lerp(b, part);
    badge(
        ui,
        Rect::from_min_size(r.min, vec2(side, r.height())),
        &media::time(sec),
        tsize,
        SUB,
        Align::Min,
    );
    badge(
        ui,
        Rect::from_min_size(pos2(r.right() - side, r.top()), vec2(side, r.height())),
        &media::time(length),
        tsize,
        SUB,
        Align::Max,
    );
    if active {
        let cached = local_wave::on_hover(ui.ctx(), d, length);
        let local = cached.as_ref().and_then(|cell| cell.get());
        wave(
            ui,
            Rect::from_min_max(bar.left_top(), pos2(bar.right(), y - 1.)),
            local.map(|v| v.as_slice()).unwrap_or(&d.wave),
            d.ac,
            local.is_some(),
        );
    }
    let rail = Rect::from_center_size(bar.center(), vec2(bar.width(), 4.));
    fill(ui, rail, 2, shade(WHITE, 0.22));
    if part > 0. {
        ui.painter()
            .with_clip_rect(Rect::from_min_max(rail.min, pos2(cursor.x, rail.bottom())))
            .rect_filled(rail, 2, d.ac);
    }
    let radius = if active { 5.6 } else { 4.5 };
    if pulse > 0. && n.p.motion {
        ui.painter()
            .circle_filled(cursor, radius + 5. * pulse, shade(d.ac, 0.18));
    }
    ui.painter().circle_filled(cursor, radius, d.ac);
    if can_seek {
        if let Some(p) = pointer.filter(|_| active) {
            let label = media::time(p as f64 * length);
            let width = if long { 61. } else { 48. };
            let x = (a.x + (b.x - a.x) * p).clamp(r.left() + width / 2., r.right() - width / 2.);
            let tip = Rect::from_center_size(pos2(x, y - 24.), vec2(width, 21.));
            fill(ui, tip, 6, d.plate);
            badge(ui, tip, &label, 11., TXT, Align::Center)
        }
        response.on_hover_cursor(CursorIcon::PointingHand);
        if let Some(pos) = seek {
            ui.data_mut(|s| s.insert_temp(id, (stamp, now, pos)));
            d.cmd(n, ui, "seek", json!({"value":pos}));
        }
    }
}
fn content_size(w: f32, h: f32) -> (f32, f32) {
    if w <= 265. || h <= 226. {
        (w - 24., h - 20.)
    } else if w <= 465. {
        (w - 36., h - 28.)
    } else {
        (w - 50., h - 37.)
    }
}
pub fn player(ui: &mut Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let (w, h) = (r.width(), r.height());
    let (iw, ih) = content_size(w, h);
    let tiny = ih <= 178. || iw <= 175.;
    let compact = tiny || iw <= 265. || ih <= 226.;
    local_wave::invalidate(ui.ctx(), d.current);
    let pulse = update_wave(ui, &n.m, &n.s.apps, &mut d.wave);
    album(ui, r, n, d, compact, tiny);
    let idle = n.m.title.is_empty() && n.m.source.is_empty();
    let title = if idle {
        "Нет музыки"
    } else if n.m.title.is_empty() {
        &n.m.source
    } else {
        &n.m.title
    };
    let artist = if idle {
        "Выбрать источник"
    } else if n.m.artist.is_empty() {
        &n.m.source
    } else {
        &n.m.artist
    };
    let narrow = w <= 465.;
    let small = w <= 265. || h <= 226.;
    let padding = (w - iw) / 2.;
    let tw = w - 2. * padding;
    let (ts, asize, dt, play_sz) = if tiny {
        (15., 0., 0., 32.)
    } else if compact {
        (18., 14., 0., 32.)
    } else if w <= 374. {
        (24., 14., 27., 43.)
    } else if w <= 426. {
        (24., 14., 35., 43.)
    } else if w <= 515. {
        (28., 14., 35., 43.)
    } else {
        (36., 16., 48., 52.)
    };
    let cy = if tiny {
        h - 26.
    } else if compact {
        h - if small {
            53.
        } else if narrow {
            57.
        } else {
            63.
        }
    } else if !narrow {
        h - if w > 515. { 101. } else { 95. }
    } else {
        h - 86.
    };
    let cx = if compact {
        w / 2.
    } else {
        w - padding - play_sz * 0.5 - dt
    };
    let delta = if compact {
        (tw + 1.) / 3.
    } else {
        dt + if dt == 48. {
            16.
        } else if dt == 35. {
            6.
        } else {
            8.
        }
    };
    let title_w = if compact {
        tw
    } else {
        cx - delta - padding - if w <= 374. { 17. } else { 28. }
    };
    let top = if compact {
        cy - if tiny { 39. } else { 64. }
    } else {
        cy - (ts * 1.14 + asize * 1.35 + 2.) * 0.5
    };
    let title_r = at(r, padding, top, title_w, ts * 1.14);
    let artist_r = at(r, padding, top + ts * 1.14 + 2., title_w, asize * 1.35);
    let label_r = if tiny {
        title_r
    } else {
        title_r.union(artist_r)
    };
    let title_hit = hit(ui, label_r.expand(1.), "Открыть музыку");
    badge(
        ui,
        title_r,
        title,
        ts,
        if title_hit.hovered() { d.ac } else { TXT },
        if tiny { Align::Center } else { Align::Min },
    );
    if !tiny {
        badge(ui, artist_r, artist, asize, SUB, Align::Min)
    }
    if title_hit.on_hover_text("Открыть музыку").clicked() {
        d.open("queue");
    }
    let play_tip = if idle {
        "Выбрать музыку"
    } else if n.m.playing {
        "Пауза"
    } else {
        "Воспроизвести"
    };
    let play_icon = if idle {
        "add"
    } else if n.m.playing {
        "pause"
    } else {
        "play"
    };
    for (offset, cmd, icon, tip, enabled) in [
        (-delta, "prev", "prev", "Предыдущий трек", n.m.can_prev),
        (0., "play", play_icon, play_tip, n.m.can_toggle || idle),
        (delta, "next", "next", "Следующий трек", n.m.can_next),
    ] {
        let main = offset == 0.;
        if idle && !main {
            continue;
        }
        let center = r.min + vec2(cx + offset, cy);
        let dim = if main {
            play_sz
        } else if compact {
            30.
        } else {
            36.
        };
        let button = Rect::from_center_size(center, Vec2::splat(dim));
        let resp = if enabled {
            hit(ui, button, tip)
        } else {
            ui.interact(button, ui.id().with(cmd), Sense::hover())
        };
        let over = enabled && resp.hovered();
        let k = if enabled { 1. } else { 0.38 };
        if main {
            ui.painter().circle_filled(
                center,
                play_sz / 2. + if over { 1. } else { 0. },
                shade(d.ac, k),
            );
        } else if over {
            ui.painter().circle_filled(center, dim / 2., HOVER);
        }
        let side = if main {
            play_sz * 0.155
        } else if compact {
            4.8
        } else {
            6.5
        };
        controls(
            ui,
            center,
            icon,
            side,
            if main { d.ink } else { shade(TXT, k) },
        );
        if resp.on_hover_text(tip).clicked() && enabled {
            if idle {
                d.open("queue");
            } else {
                d.cmd(n, ui, cmd, json!({}));
            }
        }
    }
    if !tiny && !idle {
        let y = if compact {
            h - if small { 21. } else { 25. }
        } else if narrow {
            h - 31.
        } else {
            h - 37.
        };
        timeline(ui, at(r, padding, y - 14., tw, 28.), n, d, compact, pulse)
    }
}

fn meter(raw: f32) -> f32 {
    (1. + raw.clamp(0.00001, 1.).log10() / 2.7).max(0.)
}

/// The marked amount is the volume setting. The lighter fill follows live peaks.
pub fn fader(ui: &Ui, r: Rect, ac: Color32, key: &str, level: f32, peak: f32) -> Option<u64> {
    if r.width() < 4. || r.height() < 4. {
        return None;
    }
    // Keep meter history bound to the session, even when its tile moves.
    let id = ui.id().with(("channel-fader", key));
    let response = ui
        .interact(r.expand2(vec2(0., 2.)), id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::PointingHand);
    let mut pos = level.clamp(0., 1.);
    let mut edit = keyboard_range(&response, ui, pos, 0.01);
    if response.dragged() || response.is_pointer_button_down_on() || response.clicked() {
        if let Some(p) = response.interact_pointer_pos() {
            edit = Some(fraction(r, p))
        }
    }
    let now = ui.input(|i| i.time);
    if let Some(p) = edit {
        pos = (p * 100.).round() / 100.;
        ui.data_mut(|s| s.insert_temp(id, (now, pos)));
    } else if let Some((t, last)) = ui.data(|s| s.get_temp::<(f64, f32)>(id)) {
        if now - t < 0.24 {
            pos = last
        }
    }
    let painter = ui.painter();
    fill(ui, r, 8, shade(WHITE, 0.05));
    // Smooth only on already-scheduled frames, avoiding a continuous animation loop.
    let target = meter(peak);
    let scale = ui.data_mut(|s| {
        let previous = s.get_temp_mut_or_insert_with(id.with("meter"), || (now, target));
        let phase = ((now - previous.0) / 0.08).clamp(0., 1.) as f32;
        let next = previous.1 + (target - previous.1) * phase;
        *previous = (now, next);
        next
    });
    for f in [pos, scale] {
        if f <= 0. {
            continue;
        }
        let mut clip = r;
        clip.max.x = r.left() + f * r.width();
        painter
            .with_clip_rect(clip)
            .rect_filled(r, 8, shade(ac, 0.30));
    }
    let border = if response.hovered() || response.has_focus() {
        0.28
    } else {
        0.06
    };
    painter.rect_stroke(r, 8, (1., shade(WHITE, border)), StrokeKind::Inside);
    let thumb = pos2(r.left() + 1.5 + pos * (r.width() - 3.), r.center().y);
    fill(
        ui,
        Rect::from_center_size(thumb, vec2(3., r.height() - 6.)),
        2,
        ac,
    );
    if r.width() > 36. {
        let text_rect = r.shrink2(vec2(if r.width() < 75. { 5. } else { 7. }, 0.));
        let size = if r.height() <= 20. || r.width() < 90. {
            10.5
        } else {
            11.5
        };
        let pct = format!("{}%", (pos * 100.).round() as u64);
        let font = FontId::new(size, FontFamily::Name("boss".into()));
        let text = painter.layout_no_wrap(pct, font, WHITE);
        let offset = pos2(
            text_rect.right() - text.size().x,
            text_rect.center().y - text.size().y * 0.5,
        );
        for delta in [vec2(-1., 0.), vec2(1., 0.), vec2(0., 1.), vec2(0., -1.)] {
            painter.galley_with_override_text_color(
                offset + delta,
                text.clone(),
                shade(Color32::BLACK, 0.37),
            );
        }
        painter.galley(offset, text, WHITE);
    }
    if !response.dragged()
        && response.is_pointer_button_down_on()
        && !response.clicked()
        && ui.input(|i| !i.pointer.primary_pressed())
    {
        return None;
    }
    if response.dragged() && response.drag_delta() == Vec2::ZERO {
        return None;
    }
    edit.map(|n| (n * 100.).round() as u64)
}
fn quick_channels(apps: &[audio::Channel], pins: &[String], device: &str) -> Vec<usize> {
    let mut seq: Vec<usize> = (0..apps.len()).collect();
    seq.sort_by_key(|&i| {
        let a = &apps[i];
        let pinned = pins.iter().position(|k| k == &a.key);
        let same = a.key.split_once('|').is_some_and(|(dev, _)| dev == device);
        (
            pinned.unwrap_or(if a.app == "system" { 999 } else { 900 }),
            !same,
        )
    });
    let mut chosen: Vec<usize> = Vec::with_capacity(3);
    for i in seq {
        let a = &apps[i];
        if pins.contains(&a.key) || !chosen.iter().any(|&j| apps[j].app == a.app) {
            chosen.push(i)
        }
        if chosen.len() == 3 {
            break;
        }
    }
    chosen
}
fn short_label(channel: &audio::Channel) -> &str {
    match channel.app.as_str() {
        "яндекс музыка" | "yandex music" => "Музыка",
        "system" => "Система",
        "chrome" => "Chrome",
        "msedge" => "Edge",
        "valorant-win64-shipping" => "VALORANT",
        _ => &channel.name,
    }
}
fn volume_icon(muted: bool) -> &'static str {
    if muted { "\u{e74f}" } else { "\u{e995}" }
}
fn channel_icon(c: &audio::Channel) -> &'static str {
    if c.muted {
        return volume_icon(true);
    }
    let s = &c.app;
    if ["music", "музыка", "spotify", "nova"]
        .iter()
        .any(|q| s.contains(q))
    {
        "\u{e8d6}"
    } else if ["chrome", "msedge", "browser", "firefox"]
        .iter()
        .any(|q| s.contains(q))
    {
        "\u{e774}"
    } else if c.name == "Игра" || ["valorant", "cs2", "game"].iter().any(|q| s.contains(q)) {
        PAD
    } else {
        volume_icon(false)
    }
}
fn side_padding(w: f32, joined: bool) -> f32 {
    if w < 200. {
        11.
    } else if w <= 300. {
        12.
    } else if w <= 465. {
        15.
    } else if joined {
        24.
    } else {
        21.
    }
}
pub fn mixer(ui: &mut Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let (w, h) = (r.width(), r.height());
    let icon_only = w < 200.;
    let vertical = w <= 300.;
    let pad = side_padding(w, !d.separate("mix"));
    let header = if d.fold {
        h * 0.5
    } else if vertical {
        21.
    } else {
        30.
    };
    let label_size: f32 = if icon_only {
        12.
    } else if vertical {
        13.
    } else if w <= 390. {
        14.
    } else {
        16.
    };
    let master = if icon_only {
        49.
    } else {
        (0.5 * (w - 2. * pad)).min(230.)
    };
    let name_width = if vertical { 80. } else { 130. };
    let fold_r = at(
        r,
        pad - 4.,
        header - 14.,
        (w - 2. * pad - master + 4.).min(name_width),
        28.,
    );
    let fold_btn = hit(ui, fold_r, "mixer-toggle");
    let col = if fold_btn.hovered() { d.ac } else { TXT };
    let x = if vertical { pad } else { pad + 27. };
    if !vertical {
        eq_icon(ui, r.min + vec2(pad + 10., header), d.ac)
    }
    let text_width = (label_size * 4.35).min((w - x - pad - master - 7.).max(40.));
    badge(
        ui,
        at(r, x, header - 12., text_width, 24.),
        "Микшер",
        label_size,
        col,
        Align::Min,
    );
    let arrow_x = (x + text_width + if vertical { 6. } else { 12. }).min(w - pad - master - 2.);
    chevron(
        ui,
        r.min + vec2(arrow_x, header),
        if d.fold { Vec2::Y } else { -Vec2::Y },
        SUB,
    );
    if fold_btn
        .on_hover_text(if d.fold {
            "Развернуть микшер"
        } else {
            "Свернуть микшер"
        })
        .clicked()
    {
        d.fold = !d.fold
    }
    let bx = w - pad - master;
    let button = if w <= 345. { 23. } else { 29. };
    let gap = if w <= 345. { 3. } else { 4. };
    let headset = at(r, bx, header - 12., button, 24.);
    let mute = headset.translate(vec2(button + gap, 0.));
    if icon(ui, headset, "\u{e7f6}", "Микшер и устройства", d.ac) {
        d.open("audio");
    }
    if icon(
        ui,
        mute,
        volume_icon(n.s.muted),
        if n.s.muted {
            "Включить звук"
        } else {
            "Выключить весь звук"
        },
        TXT,
    ) {
        d.cmd(n, ui, "mute", json!({"key":"","on":!n.s.muted}));
    }
    if !icon_only {
        let x = bx + 2. * (button + gap);
        let master_rect = at(
            r,
            x,
            header - if w <= 345. { 9. } else { 10. },
            w - pad - x,
            if w <= 345. { 19. } else { 20. },
        );
        let (level, peak) = if n.s.muted {
            (0., 0.)
        } else {
            (n.s.master, n.s.peak)
        };
        if let Some(value) = fader(ui, master_rect, d.ac, "", level, peak) {
            d.cmd(n, ui, "volume", json!({"key":"","value":value}));
        }
    }
    if d.fold || h < 75. {
        return;
    }
    let indices = quick_channels(&n.s.apps, &n.p.mix_pins, &n.s.device_id);
    let count = indices.len() as f32;
    if count == 0. {
        let btn = at(r, pad, header + 18., w - 2. * pad, h - header - 28.);
        let label = if w < 220. {
            "Все каналы"
        } else {
            "Открыть микшер Windows"
        };
        badge(ui, btn, label, 13., d.ac, Align::Center);
        if tap(ui, btn, "Все каналы") {
            d.open("audio");
        }
        return;
    }
    let stride = (w - 2. * pad + 16.) / count;
    let y0 = if vertical {
        35.
    } else {
        header + 28. + (h - 132.).max(0.) * 0.5
    };
    let row_h = (h - y0 - 8.) / count;
    for (j, i) in indices.into_iter().enumerate() {
        let c = &n.s.apps[i];
        let focused = n.s.ducking && n.p.sound.target(&c.app);
        let level = if c.muted {
            0.
        } else if focused {
            c.volume * n.s.gain
        } else {
            c.volume
        };
        let peak = if c.muted || level <= 0. { 0. } else { c.peak };
        let (name_rect, slider) = if vertical {
            let width = if icon_only { 17. } else { 58. };
            let y = y0 + row_h * (j as f32 + 0.5);
            (
                at(r, pad, y - 12., width, 24.),
                at(
                    r,
                    pad + width + 5.,
                    y - 10.5,
                    w - pad * 2. - width - 5.,
                    21.,
                ),
            )
        } else {
            let x = pad + stride * j as f32;
            (
                at(r, x, y0, stride - 16., 29.),
                at(
                    r,
                    x,
                    y0 + 29.,
                    stride - 16.,
                    if w <= 345. { 21. } else { 23. },
                ),
            )
        };
        let name = hit(ui, name_rect, "channel-mute");
        let text_color = if c.muted {
            shade(SUB, 0.57)
        } else if focused || peak > 0.002 || name.hovered() {
            d.ac
        } else {
            TXT
        };
        let icon_width = if !vertical || icon_only { 19. } else { 0. };
        if icon_width > 0. {
            glyph(
                ui,
                at(name_rect, 0., 0., 16., name_rect.height()),
                channel_icon(c),
                13.,
                text_color,
            )
        }
        if !icon_only {
            let name_r = Rect::from_min_max(name_rect.min + vec2(icon_width, 0.), name_rect.max);
            badge(
                ui,
                name_r,
                short_label(c),
                if w <= 390. {
                    12.
                } else if w <= 465. {
                    13.
                } else {
                    14.
                },
                text_color,
                Align::Min,
            )
        }
        let toggle = name
            .on_hover_text(format!("{} · {}", c.name, c.device))
            .clicked();
        let change = fader(ui, slider, d.ac, &c.key, level, peak);
        if toggle {
            d.cmd(n, ui, "mute", json!({"key":c.key,"on":!c.muted}));
        } else if let Some(value) = change {
            d.cmd(n, ui, "volume", json!({"key":c.key,"value":value}));
        }
    }
}

fn app_group(n: &Nova, ids: &[String], fallback: &str) -> String {
    let Some(id) = ids.first() else {
        return fallback.to_owned();
    };
    let name =
        n.s.apps
            .iter()
            .find(|c| &c.app == id)
            .map(|c| c.name.as_str())
            .unwrap_or_else(|| match id.as_str() {
                "discord" => "Discord",
                "яндекс музыка" => "Яндекс Музыка",
                "teamspeak" => "TeamSpeak",
                "spotify" => "Spotify",
                "steam" => "Steam",
                _ => id.as_str(),
            });
    if ids.len() > 1 {
        format!("{name} +{}", ids.len() - 1)
    } else {
        name.to_string()
    }
}
pub fn duck(ui: &mut Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let (w, h) = (r.width(), r.height());
    let icon_only = w < 200.;
    let vertical = w <= 300.;
    let joined = !d.separate("auto");
    let pad = side_padding(w, joined);
    let mid = if vertical {
        21.
    } else if joined {
        30.
    } else {
        (h * 0.31).max(23.)
    };
    let label = if icon_only {
        "Тише"
    } else {
        "Автоприглушение"
    };
    let toggle_width = if vertical { 34. } else { 42. };
    let toggle_h = if vertical { 20. } else { 24. };
    let switch = at(
        r,
        w - pad - toggle_width,
        mid - toggle_h / 2.,
        toggle_width,
        toggle_h,
    );
    let action = at(r, pad - 4., mid - 14., w - pad * 2. - toggle_width, 28.);
    let enabled = n.p.sound.enabled;
    let active = n.s.ducking;
    let title = hit(ui, action, "duck-rule");
    let has_icon = icon_only || !vertical;
    let size: f32 = if vertical {
        13.
    } else if w <= 390. {
        14.
    } else {
        16.
    };
    let icon_width = if icon_only {
        19.
    } else if has_icon {
        27.
    } else {
        0.
    };
    if has_icon {
        wave_icon(
            ui,
            r.min + vec2(pad + if icon_only { 7. } else { 10. }, mid),
            if icon_only { 14. } else { 18. },
            d.ac,
        )
    }
    let start = pad + icon_width;
    let tw = (if icon_only { 36. } else { size * 8.98 })
        .min((w - pad - toggle_width - start - 18.).max(12.));
    let name_r = at(r, start, mid - 13., tw, 26.);
    badge(
        ui,
        name_r,
        label,
        size,
        if title.hovered() { d.ac } else { TXT },
        Align::Min,
    );
    chevron(ui, name_r.right_center() + vec2(8., 0.), Vec2::X, SUB);
    if title.on_hover_text("Настроить автоприглушение").clicked() {
        d.open("duck");
    }
    let amount = if n.p.motion {
        ui.ctx()
            .animate_bool_with_time(ui.id().with("duck-switch"), enabled, 0.12)
    } else if enabled {
        1.
    } else {
        0.
    };
    let toggle = hit(ui, switch.expand(3.), "duck-switch");
    fill(
        ui,
        switch,
        15,
        if enabled { d.ac } else { shade(WHITE, 0.26) },
    );
    let cy = switch.center().y;
    ui.painter().circle_filled(
        pos2(
            switch.left() + toggle_h / 2. + (toggle_width - toggle_h) * amount,
            cy,
        ),
        toggle_h / 2. - 3.,
        if enabled { d.ink } else { TXT },
    );
    if toggle
        .on_hover_text(if enabled {
            "Отключить автоприглушение"
        } else {
            "Включить автоприглушение"
        })
        .clicked()
    {
        d.cmd(n, ui, "duck", json!({"key":"enabled","on":!enabled}));
    }
    let from = app_group(n, &n.p.sound.sources(), "Источник");
    let to = app_group(n, &n.p.sound.targets(), "Цель");
    let percent = format!("до {}%", n.p.sound.percent);
    let ty = if vertical {
        h * 0.71
    } else if joined {
        h - 37.
    } else {
        h * 0.70
    };
    let test_w = if vertical {
        w - 2. * pad
    } else if w <= 390. {
        104.
    } else if w <= 465. {
        109.
    } else {
        115.
    };
    let test_h = if vertical { 28. } else { 35. };
    let test_r = at(r, w - pad - test_w, ty - test_h / 2., test_w, test_h);
    let suby = if vertical { h * 0.42 } else { ty };
    let width = if vertical {
        w - 2. * pad
    } else {
        w - 2. * pad - test_w - 8.
    };
    let summary = at(r, pad, suby - 14., width, 28.);
    let detail = hit(ui, summary, "duck-details");
    let fg = if !enabled {
        shade(SUB, 0.49)
    } else if detail.hovered() {
        TXT
    } else {
        SUB
    };
    let ac = if enabled { d.ac } else { shade(d.ac, 0.48) };
    let desc = if icon_only {
        from.clone()
    } else {
        format!("{from} → {to}")
    };
    let fs = if icon_only {
        11.
    } else if vertical {
        12.
    } else if w <= 465. {
        13.
    } else {
        14.
    };
    let pct_width = fs * if n.p.sound.percent == 100 { 4.45 } else { 3.85 };
    let label_width = (width - pct_width - 3.).max(18.);
    let natural = ui
        .painter()
        .layout_no_wrap(
            desc.clone(),
            FontId::new(fs, FontFamily::Name("boss".into())),
            fg,
        )
        .size()
        .x;
    let wrap = !vertical && h >= 145. && natural > label_width;
    let text_y = if wrap { suby - 11. } else { suby };
    let text_w = if wrap { width } else { label_width };
    badge(
        ui,
        at(r, pad, text_y - 11., text_w, 22.),
        &desc,
        fs,
        fg,
        Align::Min,
    );
    let pos = if wrap {
        vec2(pad, text_y + 11.)
    } else {
        vec2(pad + natural.min(text_w) + 4., text_y - 11.)
    };
    badge(
        ui,
        Rect::from_min_size(r.min + pos, vec2(pct_width, 22.)),
        &percent,
        fs,
        ac,
        Align::Min,
    );
    if detail
        .on_hover_text(format!("{from} → {to} {percent}"))
        .clicked()
    {
        d.open("duck");
    }
    let test = if enabled {
        hit(ui, test_r, "duck-test")
    } else {
        ui.interact(test_r, ui.id().with("disabled-test"), Sense::hover())
    };
    fill(
        ui,
        test_r,
        10,
        shade(
            d.ac,
            if test.hovered() && enabled {
                0.22
            } else {
                0.12
            },
        ),
    );
    let offset = if active { 23. } else { 38. };
    let p = test_r.center() - vec2(offset, 0.);
    if active {
        wave_icon(ui, p, 13., ac)
    } else {
        triangle(ui, p, 5., 1., ac)
    }
    badge(
        ui,
        test_r.translate(vec2(8., 0.)),
        if active {
            "Тише"
        } else {
            "Проверить"
        },
        if w <= 390. { 12. } else { 13. },
        ac,
        Align::Center,
    );
    if test.on_hover_text("Проверить на 2 секунды").clicked() && enabled {
        d.cmd(n, ui, "test", json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_decodes_a_local_envelope_without_starting_playback() {
        use std::{fs, io::Write};
        // One second of PCM test data. The first half is silence and
        // the second a constant signal. No sound device is opened.
        let file = std::env::temp_dir().join(format!("nova-wave-{}.wav", std::process::id()));
        let mut bytes = Vec::from(&b"RIFF"[..]);
        bytes.extend(16036_u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(8000_u32.to_le_bytes());
        bytes.extend(16000_u32.to_le_bytes());
        bytes.extend(2_u16.to_le_bytes());
        bytes.extend(16_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(16000_u32.to_le_bytes());
        bytes.resize(8044, 0);
        bytes.resize(16044, 40);
        fs::File::create_new(&file)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
        let result = local_wave::decode(&file, 1., || false);
        fs::remove_file(file).unwrap();
        let signal = result.expect("Windows should decode standard PCM");
        assert!(signal[12] < 0.2 && signal[93] > 0.8);
    }
    #[test]
    fn smallest_tiles_and_desktop_player_keep_actions_reachable() {
        // Preview commands post a notice and never change Windows audio.
        let c = Context::default();
        let mut n = Nova::new(&c, Prefs::default(), true, false, false);
        let mut d = Deck::default();
        let frame = |n: &mut Nova, d: &mut Deck, size: Vec2, events: Vec<Event>| {
            let _ = c.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 760.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        player(ui, Rect::from_min_size(Pos2::ZERO, size), n, d);
                        mixer(
                            ui,
                            Rect::from_min_size(pos2(550., 0.), Vec2::splat(128.)),
                            n,
                            d,
                        );
                        duck(
                            ui,
                            Rect::from_min_size(pos2(690., 0.), Vec2::splat(128.)),
                            n,
                            d,
                        );
                    });
                },
            );
        };
        let click = |n: &mut Nova, d: &mut Deck, size: Vec2, pos: Pos2| {
            frame(n, d, size, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    n,
                    d,
                    size,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        let square = Vec2::splat(128.);
        frame(&mut n, &mut d, square, vec![]);
        click(&mut n, &mut d, square, pos2(64., 102.));
        assert_eq!(d.page, "queue");
        d.close();
        click(&mut n, &mut d, square, pos2(632., 21.));
        assert_eq!(d.page, "audio");
        d.close();
        click(&mut n, &mut d, square, pos2(723., 21.));
        assert_eq!(d.page, "duck");
        d.close();
        n.m = media::Snapshot {
            title: "Track".into(),
            source: "Player".into(),
            can_toggle: true,
            can_seek: true,
            duration: 210.,
            ..Default::default()
        };
        for (size, point) in [
            (vec2(296., 296.), pos2(148., 271.)),
            (vec2(520., 355.), pos2(260., 318.)),
        ] {
            frame(&mut n, &mut d, size, vec![]);
            click(&mut n, &mut d, size, point);
            assert!(n.toast.take().is_some(), "Seek at {point:?} on {size:?}");
        }
    }

    #[test]
    fn waveform_tracks_the_media_session_and_absolute_playhead() {
        let ctx = Context::default();
        let mut bins = vec![];
        let channel = |app: &str, peak: f32| audio::Channel {
            app: app.into(),
            volume: 1.,
            peak,
            ..Default::default()
        };
        let apps = [channel("yandex_music.exe", 0.37), channel("discord", 1.)];
        let mut m = media::Snapshot {
            title: "One".into(),
            source: "Яндекс Музыка".into(),
            duration: 200.,
            position: 50.,
            playing: true,
            ..Default::default()
        };
        let mut frame = |m: &media::Snapshot| {
            let _ = ctx.run(RawInput::default(), |c| {
                CentralPanel::default().show(c, |ui| {
                    update_wave(ui, m, &apps, &mut bins);
                });
            });
            bins.clone()
        };
        assert_eq!(frame(&m)[BINS / 4], 0.37);
        m.position = 100.;
        m.playing = false;
        assert_eq!(frame(&m)[BINS / 2], 0.);
        m.playing = true;
        let previous = frame(&m);
        assert_eq!(previous[BINS / 4], 0.37);
        assert_eq!(previous[BINS / 2], 0.37);
        m.title = "Two".into();
        m.position = 200.;
        let next = frame(&m);
        assert_eq!(next[BINS / 4], 0.);
        assert_eq!(next[BINS - 1], 0.37);
    }

    #[test]
    fn quick_slider_accepts_click_and_drag_without_sending_meter_value() {
        let c = Context::default();
        setup(&c);
        let bar = Rect::from_min_size(pos2(40., 40.), vec2(200., 21.));
        let frame = |events: Vec<Event>| {
            let mut value = None;
            let _ = c.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        value = fader(ui, bar, BLUE, "channel", 0.25, 0.93);
                    });
                },
            );
            value
        };
        let press = |x, pressed| Event::PointerButton {
            pos: pos2(x, 50.),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(frame(vec![]), None);
        frame(vec![
            Event::PointerMoved(pos2(190., 50.)),
            press(190., true),
        ]);
        assert_eq!(frame(vec![press(190., false)]), Some(75));
        frame(vec![press(190., true)]);
        assert_eq!(frame(vec![Event::PointerMoved(pos2(52., 50.))]), Some(6));
        assert_eq!(frame(vec![Event::PointerMoved(pos2(280., 50.))]), Some(100));
    }
    #[test]
    fn channel_priority_preserves_pin_and_output() {
        let session = |key: &str, app: &str| audio::Channel {
            key: key.into(),
            app: app.into(),
            ..Default::default()
        };
        let apps = [
            session("a|sys", "system"),
            session("b|one", "music"),
            session("a|one", "music"),
            session("a|two", "chat"),
            session("b|three", "game"),
        ];
        assert_eq!(quick_channels(&apps, &["b|three".into()], "a"), [4, 2, 3]);
        assert_eq!(
            quick_channels(&apps, &["b|one".into(), "a|one".into()], "a"),
            [1, 2, 3]
        );
    }
    #[test]
    fn native_level_scale_and_source_names() {
        assert_eq!(meter(0.), 0.);
        assert_eq!(meter(1.), 1.);
        assert!((meter(0.25) - 0.777).abs() < 0.003);
        assert_eq!(app_name("Яндекс Музыка"), app_name("Yandex_Music.exe"));
    }
}
