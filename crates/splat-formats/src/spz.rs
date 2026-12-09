//! Niantic SPZ, versions 2 and 3 (gzip) plus version 4 (zstd).
//!
//! Layout v2/v3 (little endian): 16 byte header (magic 0x5053474e, version,
//! count, sh degree, fractional bits, flags, reserved), then struct-of-arrays
//! blocks: positions (3 x 24-bit fixed point), alphas, colours, scales,
//! rotations (v3: 4 byte smallest-three, v2: 3 byte xyz), spherical harmonics.
//!
//! Layout v4: 32 byte header (magic, version 4, numPoints u32, shDegree u8,
//! fractionalBits u8, flags u8, numStreams u8, tocByteOffset u32, 12 reserved
//! bytes), optional ILV extension records in [32, tocByteOffset), a TOC of
//! numStreams x (compressedSize u64, uncompressedSize u64), then numStreams
//! independent zstd frames in order positions, alphas, colours, scales,
//! rotations, SH (SH omitted when shDegree is 0, so 5 streams).
//!
//! SPZ stores RUB coordinates; this module sets `Coords::Rub` on read and
//! converts to RUB on write. A coordinate-system extension (0xADBE0003) naming
//! RDF is honored on read by reporting `Coords::Rdf`; other named systems
//! return `Unsupported` rather than silently misreading. SH degree 4 is
//! rejected with a clear `Unsupported` error: the in-memory model caps at 3.

use std::f32::consts::FRAC_1_SQRT_2;
use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use ruzstd::encoding::{compress_to_vec, CompressionLevel};

use crate::error::{FormatError, Result};
use crate::model::{rest_coeffs, Coords, Splats, MAX_SPLATS};

const MAGIC: u32 = 0x5053_474e;
const HEADER_V23: usize = 16;
const HEADER_V4: usize = 32;
const COLOR_SCALE: f32 = 0.15;
const FRACTIONAL_BITS: u8 = 12;
/// Cap on decompressed size (guards against gzip/zstd bombs).
const MAX_DECOMPRESSED: u64 = 8 * 1024 * 1024 * 1024;
/// Coordinate-system extension type (ADBE vendor, id 3).
const EXT_COORD_SYS: u32 = 0xADBE_0003;

/// Which SPZ container version to write. Reading accepts v2, v3 and v4.
/// Writing defaults to v3 (most widely readable); pass `SpzVersion::V4`
/// for the zstd container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpzVersion {
    #[default]
    V3,
    V4,
}

impl SpzVersion {
    pub fn number(self) -> u32 {
        match self {
            SpzVersion::V3 => 3,
            SpzVersion::V4 => 4,
        }
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

fn inv_sigmoid(p: f32) -> f32 {
    let p = p.clamp(1e-6, 1.0 - 1e-6);
    (p / (1.0 - p)).ln()
}

fn to_u8(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

fn le_u32(b: &[u8], at: usize) -> u32 {
    let g = |i: usize| b.get(at + i).copied().unwrap_or(0);
    u32::from_le_bytes([g(0), g(1), g(2), g(3)])
}

fn le_u64(b: &[u8], at: usize) -> u64 {
    let g = |i: usize| b.get(at + i).copied().unwrap_or(0);
    u64::from_le_bytes([g(0), g(1), g(2), g(3), g(4), g(5), g(6), g(7)])
}

/// One raw (uncompressed) attribute stream per SPZ core attribute.
struct PackedAttrs {
    positions: Vec<u8>,
    alphas: Vec<u8>,
    colors: Vec<u8>,
    scales: Vec<u8>,
    rotations: Vec<u8>,
    sh: Vec<u8>,
}

fn pack_attributes(splats: &Splats) -> Result<PackedAttrs> {
    splats.validate()?;
    let s = splats.to_coords(Coords::Rub);
    let n = s.len();
    let nc = rest_coeffs(s.sh_degree);
    let mut positions = Vec::with_capacity(n * 9);
    let mut alphas = Vec::with_capacity(n);
    let mut colors = Vec::with_capacity(n * 3);
    let mut scales = Vec::with_capacity(n * 3);
    let mut rotations = Vec::with_capacity(n * 4);
    let mut sh = Vec::with_capacity(n * 3 * nc);

    let scale = (1u32 << FRACTIONAL_BITS) as f32;
    for p in &s.positions {
        for v in p {
            let fixed = (v * scale).round().clamp(-8_388_608.0, 8_388_607.0) as i32;
            let b = fixed.to_le_bytes();
            positions.extend_from_slice(&b[..3]);
        }
    }
    for o in &s.opacities {
        alphas.push(to_u8(sigmoid(*o) * 255.0));
    }
    for c in &s.sh_dc {
        for v in c {
            colors.push(to_u8(v * (COLOR_SCALE * 255.0) + 127.5));
        }
    }
    for sc in &s.scales {
        for v in sc {
            scales.push(to_u8((v + 10.0) * 16.0));
        }
    }
    for r in &s.rotations {
        rotations.extend_from_slice(&pack_rotation(*r).to_le_bytes());
    }
    for i in 0..n {
        for j in 0..nc {
            for c in 0..3 {
                let v = s.sh_rest[i * 3 * nc + c * nc + j];
                let bucket = if j < 3 { 8.0 } else { 16.0 };
                let q = (v * 128.0 + 128.0).round();
                let q = ((q + bucket / 2.0) / bucket).floor() * bucket;
                sh.push(q.clamp(0.0, 255.0) as u8);
            }
        }
    }
    Ok(PackedAttrs {
        positions,
        alphas,
        colors,
        scales,
        rotations,
        sh,
    })
}

/// Default writer: SPZ v3 (gzip). Kept for back-compat; use
/// `write_version` or `write_v4` for an explicit version.
pub fn write(splats: &Splats) -> Result<Vec<u8>> {
    write_version(splats, SpzVersion::V3)
}

/// Write an SPZ v4 (zstd) file.
pub fn write_v4(splats: &Splats) -> Result<Vec<u8>> {
    write_version(splats, SpzVersion::V4)
}

pub fn write_version(splats: &Splats, version: SpzVersion) -> Result<Vec<u8>> {
    match version {
        SpzVersion::V3 => write_v3(splats),
        SpzVersion::V4 => write_v4_inner(splats),
    }
}

fn write_v3(splats: &Splats) -> Result<Vec<u8>> {
    let attrs = pack_attributes(splats)?;
    let s = splats.to_coords(Coords::Rub);
    let n_i32 = i32::try_from(s.len()).map_err(|_| FormatError::Limit("too many splats".into()))?;
    let nc = rest_coeffs(s.sh_degree);
    let mut raw = Vec::with_capacity(HEADER_V23 + s.len() * (9 + 1 + 3 + 3 + 4 + 3 * nc));
    raw.extend_from_slice(&MAGIC.to_le_bytes());
    raw.extend_from_slice(&3i32.to_le_bytes());
    raw.extend_from_slice(&n_i32.to_le_bytes());
    raw.push(s.sh_degree);
    raw.push(FRACTIONAL_BITS);
    raw.push(u8::from(s.antialiased));
    raw.push(0);
    raw.extend_from_slice(&attrs.positions);
    raw.extend_from_slice(&attrs.alphas);
    raw.extend_from_slice(&attrs.colors);
    raw.extend_from_slice(&attrs.scales);
    raw.extend_from_slice(&attrs.rotations);
    raw.extend_from_slice(&attrs.sh);
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw)?;
    Ok(enc.finish()?)
}

fn write_v4_inner(splats: &Splats) -> Result<Vec<u8>> {
    splats.validate()?;
    let n = splats.len();
    let n_u32 = u32::try_from(n).map_err(|_| FormatError::Limit("too many splats".into()))?;
    let nc = rest_coeffs(splats.sh_degree);
    let attrs = pack_attributes(splats)?;
    let streams: Vec<&[u8]> = if nc == 0 {
        vec![
            &attrs.positions,
            &attrs.alphas,
            &attrs.colors,
            &attrs.scales,
            &attrs.rotations,
        ]
    } else {
        vec![
            &attrs.positions,
            &attrs.alphas,
            &attrs.colors,
            &attrs.scales,
            &attrs.rotations,
            &attrs.sh,
        ]
    };
    let num_streams = streams.len();
    if num_streams != 5 && num_streams != 6 {
        return Err(FormatError::Invalid("internal stream count".into()));
    }
    let mut compressed: Vec<Vec<u8>> = Vec::with_capacity(num_streams);
    for raw in &streams {
        compressed.push(compress_to_vec(&raw[..], CompressionLevel::Fastest));
    }
    let toc_offset: u32 = HEADER_V4 as u32;
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&n_u32.to_le_bytes());
    out.push(splats.sh_degree);
    out.push(FRACTIONAL_BITS);
    out.push(u8::from(splats.antialiased));
    #[allow(clippy::cast_possible_truncation)]
    let ns = num_streams as u8;
    out.push(ns);
    out.extend_from_slice(&toc_offset.to_le_bytes());
    out.extend_from_slice(&[0u8; 12]);
    for (raw, comp) in streams.iter().zip(compressed.iter()) {
        let cs = comp.len() as u64;
        #[allow(clippy::cast_possible_truncation)]
        let us = raw.len() as u64;
        out.extend_from_slice(&cs.to_le_bytes());
        out.extend_from_slice(&us.to_le_bytes());
    }
    for comp in &compressed {
        out.extend_from_slice(comp);
    }
    Ok(out)
}

/// `r` is (w, x, y, z); packed as smallest-three of (x, y, z, w).
fn pack_rotation(r: [f32; 4]) -> u32 {
    let mut q = [r[1], r[2], r[3], r[0]];
    let norm = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 && norm.is_finite() {
        for v in &mut q {
            *v /= norm;
        }
    } else {
        q = [0.0, 0.0, 0.0, 1.0];
    }
    let mut largest = 0usize;
    for i in 1..4 {
        if q[i].abs() > q[largest].abs() {
            largest = i;
        }
    }
    if q[largest] < 0.0 {
        for v in &mut q {
            *v = -*v;
        }
    }
    let mut comp = largest as u32;
    for (i, v) in q.iter().enumerate() {
        if i == largest {
            continue;
        }
        let neg = u32::from(*v < 0.0);
        let mag = ((511.0 * (v.abs() / FRAC_1_SQRT_2)).round() as u32).min(511);
        comp = (comp << 10) | (neg << 9) | mag;
    }
    comp
}

/// Returns (w, x, y, z).
fn unpack_rotation(comp: u32) -> [f32; 4] {
    let largest = (comp >> 30) as usize;
    let mut rest = comp;
    let mut q = [0.0f32; 4];
    let mut sum_sq = 0.0f32;
    for i in (0..4).rev() {
        if i == largest {
            continue;
        }
        let mag = (rest & 511) as f32;
        let neg = (rest >> 9) & 1 == 1;
        rest >>= 10;
        let mut v = FRAC_1_SQRT_2 * mag / 511.0;
        if neg {
            v = -v;
        }
        q[i] = v;
        sum_sq += v * v;
    }
    q[largest] = (1.0 - sum_sq).max(0.0).sqrt();
    [q[3], q[0], q[1], q[2]]
}

fn zstd_decompress(compressed: &[u8], expected: usize, is_last: bool) -> Result<Vec<u8>> {
    if expected as u64 > MAX_DECOMPRESSED {
        return Err(FormatError::Limit("zstd stream over the size cap".into()));
    }
    let mut decoder = FrameDecoder::new();
    let mut src: &[u8] = compressed;
    decoder
        .reset(&mut src)
        .map_err(|e| FormatError::Invalid(format!("bad zstd stream header: {e:?}")))?;
    decoder
        .decode_blocks(&mut src, BlockDecodingStrategy::All)
        .map_err(|e| FormatError::Invalid(format!("bad zstd stream data: {e:?}")))?;
    let out = decoder
        .collect()
        .ok_or_else(|| FormatError::Invalid("zstd decode produced no output".into()))?;
    if out.len() != expected {
        return Err(FormatError::Invalid(format!(
            "zstd stream size mismatch: got {}, want {expected}",
            out.len()
        )));
    }
    let read = decoder.bytes_read_from_source() as usize;
    if read > compressed.len() {
        return Err(FormatError::Invalid("zstd read past stream end".into()));
    }
    if !is_last && read != compressed.len() {
        return Err(FormatError::Invalid(
            "zstd stream has trailing bytes".into(),
        ));
    }
    Ok(out)
}

pub fn read(bytes: &[u8]) -> Result<Splats> {
    if bytes.len() >= 4 && le_u32(bytes, 0) == MAGIC {
        return read_v4(bytes);
    }
    read_gzip(bytes)
}

fn read_gzip(bytes: &[u8]) -> Result<Splats> {
    let mut raw = Vec::new();
    GzDecoder::new(bytes)
        .take(MAX_DECOMPRESSED)
        .read_to_end(&mut raw)
        .map_err(|e| FormatError::Invalid(format!("not a gzip SPZ file: {e}")))?;
    if raw.len() < HEADER_V23 {
        return Err(FormatError::Invalid("SPZ shorter than header".into()));
    }
    if le_u32(&raw, 0) != MAGIC {
        return Err(FormatError::Invalid("bad SPZ magic".into()));
    }
    let version = le_u32(&raw, 4);
    if version != 2 && version != 3 {
        return Err(FormatError::Unsupported(format!(
            "SPZ version {version} (only 2 and 3 in gzip container)"
        )));
    }
    let count = le_u32(&raw, 8) as usize;
    let degree = raw.get(12).copied().unwrap_or(0);
    let frac_bits = raw.get(13).copied().unwrap_or(0);
    let flags = raw.get(14).copied().unwrap_or(0);
    if count > MAX_SPLATS {
        return Err(FormatError::Limit(format!(
            "{count} splats exceeds the {MAX_SPLATS} cap"
        )));
    }
    if degree > 3 || frac_bits > 24 {
        return Err(FormatError::Invalid(
            "SPZ header fields out of range".into(),
        ));
    }
    let nc = rest_coeffs(degree);
    let rot_bytes = if version == 3 { 4 } else { 3 };
    let per = 9 + 1 + 3 + 3 + rot_bytes + 3 * nc;
    let expected = count
        .checked_mul(per)
        .and_then(|v| v.checked_add(HEADER_V23))
        .ok_or_else(|| FormatError::Limit("size overflow".into()))?;
    if raw.len() < expected {
        return Err(FormatError::Invalid(
            "SPZ data shorter than the header claims".into(),
        ));
    }
    parse_packed(
        &raw[HEADER_V23..expected],
        count,
        degree,
        frac_bits,
        flags,
        version,
        Coords::Rub,
    )
}

/// Parse one legacy concatenated payload (v2/v3) into splats.
fn parse_packed(
    body: &[u8],
    count: usize,
    degree: u8,
    frac_bits: u8,
    flags: u8,
    version: u32,
    coords: Coords,
) -> Result<Splats> {
    let nc = rest_coeffs(degree);
    let mut at = 0usize;
    let mut s = Splats::empty(degree);
    s.coords = coords;
    s.antialiased = flags & 1 == 1;
    let inv = 1.0 / (1u32 << frac_bits) as f32;
    for _ in 0..count {
        let mut p = [0.0f32; 3];
        for slot in p.iter_mut() {
            let o = at;
            if body.len() < o + 3 {
                return Err(FormatError::Invalid("SPZ positions truncated".into()));
            }
            let mut v =
                i32::from(body[o]) | (i32::from(body[o + 1]) << 8) | (i32::from(body[o + 2]) << 16);
            if v & 0x80_0000 != 0 {
                v |= -0x100_0000;
            }
            *slot = v as f32 * inv;
            at += 3;
        }
        s.positions.push(p);
    }
    for _ in 0..count {
        if at >= body.len() {
            return Err(FormatError::Invalid("SPZ alphas truncated".into()));
        }
        s.opacities.push(inv_sigmoid(f32::from(body[at]) / 255.0));
        at += 1;
    }
    for _ in 0..count {
        if body.len() < at + 3 {
            return Err(FormatError::Invalid("SPZ colours truncated".into()));
        }
        let mut c = [0.0f32; 3];
        for (k, slot) in c.iter_mut().enumerate() {
            *slot = (f32::from(body[at + k]) / 255.0 - 0.5) / COLOR_SCALE;
        }
        s.sh_dc.push(c);
        at += 3;
    }
    for _ in 0..count {
        if body.len() < at + 3 {
            return Err(FormatError::Invalid("SPZ scales truncated".into()));
        }
        let mut c = [0.0f32; 3];
        for (k, slot) in c.iter_mut().enumerate() {
            *slot = f32::from(body[at + k]) / 16.0 - 10.0;
        }
        s.scales.push(c);
        at += 3;
    }
    for _ in 0..count {
        if version == 3 {
            if body.len() < at + 4 {
                return Err(FormatError::Invalid("SPZ rotations truncated".into()));
            }
            s.rotations.push(unpack_rotation(le_u32(body, at)));
            at += 4;
        } else {
            if body.len() < at + 3 {
                return Err(FormatError::Invalid("SPZ rotations truncated".into()));
            }
            let x = f32::from(body[at]) / 127.5 - 1.0;
            let y = f32::from(body[at + 1]) / 127.5 - 1.0;
            let z = f32::from(body[at + 2]) / 127.5 - 1.0;
            let w = (1.0 - (x * x + y * y + z * z)).max(0.0).sqrt();
            s.rotations.push([w, x, y, z]);
            at += 3;
        }
    }
    let sh_len = count
        .checked_mul(3 * nc)
        .ok_or_else(|| FormatError::Limit("SH size overflow".into()))?;
    if body.len() < at + sh_len {
        return Err(FormatError::Invalid("SPZ SH truncated".into()));
    }
    s.sh_rest = vec![0.0; sh_len];
    let mut k = 0usize;
    for i in 0..count {
        for j in 0..nc {
            for c in 0..3 {
                let b = body[at + k];
                k += 1;
                s.sh_rest[i * 3 * nc + c * nc + j] = (f32::from(b) - 128.0) / 128.0;
            }
        }
    }
    s.validate()?;
    Ok(s)
}

fn read_v4(bytes: &[u8]) -> Result<Splats> {
    if bytes.len() < HEADER_V4 {
        return Err(FormatError::Invalid("SPZ v4 shorter than header".into()));
    }
    if le_u32(bytes, 0) != MAGIC {
        return Err(FormatError::Invalid("bad SPZ magic".into()));
    }
    let version = le_u32(bytes, 4);
    if version != 4 {
        return Err(FormatError::Unsupported(format!(
            "SPZ version {version} (only 2, 3 and 4)"
        )));
    }
    let num_points = le_u32(bytes, 8);
    let degree = bytes.get(12).copied().unwrap_or(0);
    let frac_bits = bytes.get(13).copied().unwrap_or(0);
    let flags = bytes.get(14).copied().unwrap_or(0);
    let num_streams = bytes.get(15).copied().unwrap_or(0);
    let toc_offset = le_u32(bytes, 16) as usize;
    if num_points == 0 {
        return Err(FormatError::Invalid("SPZ v4 has no splats".into()));
    }
    let count = num_points as usize;
    if count > MAX_SPLATS {
        return Err(FormatError::Limit(format!(
            "{count} splats exceeds the {MAX_SPLATS} cap"
        )));
    }
    // Hostile-size guard: a tiny file claiming millions of points is rejected
    // before any allocation. Positions alone need 9 bytes per point.
    if (num_points as u64) > (bytes.len() as u64) * 1024 / 9 {
        return Err(FormatError::Limit(format!(
            "{count} splats does not fit in {} bytes",
            bytes.len()
        )));
    }
    if degree == 4 {
        return Err(FormatError::Unsupported(
            "SPZ SH degree 4 needs the reference converter; re-export at degree 3 or lower".into(),
        ));
    }
    if degree > 4 || frac_bits > 24 {
        return Err(FormatError::Invalid(
            "SPZ v4 header fields out of range".into(),
        ));
    }
    let want_streams = if degree == 0 { 5 } else { 6 };
    if num_streams != want_streams {
        return Err(FormatError::Invalid(format!(
            "SPZ v4 stream count {} does not match SH degree {degree}",
            num_streams
        )));
    }
    if toc_offset < HEADER_V4 || toc_offset > bytes.len() {
        return Err(FormatError::Invalid(
            "SPZ v4 TOC offset out of range".into(),
        ));
    }
    let toc_end = toc_offset
        .checked_add(usize::from(num_streams) * 16)
        .ok_or_else(|| FormatError::Limit("TOC size overflow".into()))?;
    if toc_end > bytes.len() {
        return Err(FormatError::Invalid(
            "SPZ v4 TOC runs past end of file".into(),
        ));
    }
    let has_ext = flags & 2 != 0;
    if !has_ext && toc_offset != HEADER_V4 {
        return Err(FormatError::Invalid(
            "SPZ v4 extension bytes without the extension flag".into(),
        ));
    }
    let mut storage = Coords::Rub;
    if has_ext && toc_offset > HEADER_V4 {
        storage = parse_coord_extension(&bytes[HEADER_V4..toc_offset])?;
    }
    let nc = rest_coeffs(degree);
    let mut expected: Vec<usize> = vec![
        count
            .checked_mul(9)
            .ok_or_else(|| FormatError::Limit("size overflow".into()))?,
        count,
        count
            .checked_mul(3)
            .ok_or_else(|| FormatError::Limit("size overflow".into()))?,
        count
            .checked_mul(3)
            .ok_or_else(|| FormatError::Limit("size overflow".into()))?,
        count
            .checked_mul(4)
            .ok_or_else(|| FormatError::Limit("size overflow".into()))?,
    ];
    if degree > 0 {
        expected.push(
            count
                .checked_mul(3 * nc)
                .ok_or_else(|| FormatError::Limit("size overflow".into()))?,
        );
    }
    let total: usize = expected
        .iter()
        .try_fold(0usize, |a, v| a.checked_add(*v))
        .ok_or_else(|| FormatError::Limit("size overflow".into()))?;
    if total as u64 > MAX_DECOMPRESSED {
        return Err(FormatError::Limit(
            "SPZ v4 content over the size cap".into(),
        ));
    }
    let mut at = toc_end;
    let mut streams: Vec<Vec<u8>> = Vec::with_capacity(usize::from(num_streams));
    for (i, want) in expected.iter().enumerate() {
        let e = toc_offset + i * 16;
        let comp_size = le_u64(bytes, e) as usize;
        let uncomp_size = le_u64(bytes, e + 8) as usize;
        if uncomp_size != *want {
            return Err(FormatError::Invalid(format!(
                "SPZ v4 stream {i} size mismatch: got {uncomp_size}, want {want}"
            )));
        }
        if comp_size == 0 || comp_size > bytes.len().saturating_sub(at) {
            return Err(FormatError::Invalid(format!(
                "SPZ v4 stream {i} runs past end of file"
            )));
        }
        let comp = &bytes[at..at + comp_size];
        at += comp_size;
        let last = i + 1 == usize::from(num_streams);
        streams.push(zstd_decompress(comp, *want, last)?);
    }
    if at != bytes.len() {
        return Err(FormatError::Invalid(
            "SPZ v4 streams do not fill the file".into(),
        ));
    }
    v4_to_splats(&streams, count, degree, frac_bits, flags, storage)
}

/// Parse the v4 extension zone, honoring a coordinate-system record.
/// Unknown record types are skipped by length.
fn parse_coord_extension(zone: &[u8]) -> Result<Coords> {
    let mut storage = Coords::Rub;
    let mut seen_coord = false;
    let mut at = 0usize;
    while at < zone.len() {
        if zone.len() - at < 8 {
            return Err(FormatError::Invalid("SPZ v4 extension truncated".into()));
        }
        let rtype = le_u32(zone, at);
        let rlen = le_u32(zone, at + 4) as usize;
        at += 8;
        if rlen > zone.len().saturating_sub(at) {
            return Err(FormatError::Invalid(
                "SPZ v4 extension overruns its zone".into(),
            ));
        }
        if rtype == EXT_COORD_SYS && !seen_coord {
            seen_coord = true;
            if rlen != 4 {
                return Err(FormatError::Invalid(
                    "SPZ coordinate-system extension has the wrong size".into(),
                ));
            }
            let v = le_u32(zone, at);
            match v {
                0 => {}
                4 => storage = Coords::Rub,
                6 => storage = Coords::Rdf,
                1..=16 => {
                    return Err(FormatError::Unsupported(format!(
                        "SPZ coordinate system {v} needs the reference converter; only RUB (4) and RDF (6) are native"
                    )));
                }
                _ => {
                    return Err(FormatError::Invalid(format!(
                        "SPZ coordinate system {v} out of range"
                    )));
                }
            }
        }
        at += rlen;
    }
    Ok(storage)
}

fn v4_to_splats(
    streams: &[Vec<u8>],
    count: usize,
    degree: u8,
    frac_bits: u8,
    flags: u8,
    storage: Coords,
) -> Result<Splats> {
    if streams.len() != 5 && streams.len() != 6 {
        return Err(FormatError::Invalid("SPZ v4 stream count".into()));
    }
    let nc = rest_coeffs(degree);
    let (pos_b, alpha_b, color_b, scale_b, rot_b, sh_b) = (
        &streams[0],
        &streams[1],
        &streams[2],
        &streams[3],
        &streams[4],
        streams.get(5),
    );
    let mut s = Splats::empty(degree);
    s.coords = storage;
    s.antialiased = flags & 1 == 1;
    let inv = 1.0 / (1u32 << frac_bits) as f32;
    for i in 0..count {
        let o = i * 9;
        let mut p = [0.0f32; 3];
        for k in 0..3 {
            let mut v = i32::from(pos_b[o + k * 3])
                | (i32::from(pos_b[o + k * 3 + 1]) << 8)
                | (i32::from(pos_b[o + k * 3 + 2]) << 16);
            if v & 0x80_0000 != 0 {
                v |= -0x100_0000;
            }
            p[k] = v as f32 * inv;
        }
        s.positions.push(p);
    }
    for b in alpha_b.iter().take(count) {
        s.opacities.push(inv_sigmoid(f32::from(*b) / 255.0));
    }
    for i in 0..count {
        let mut c = [0.0f32; 3];
        for k in 0..3 {
            c[k] = (f32::from(color_b[i * 3 + k]) / 255.0 - 0.5) / COLOR_SCALE;
        }
        s.sh_dc.push(c);
    }
    for i in 0..count {
        let mut c = [0.0f32; 3];
        for k in 0..3 {
            c[k] = f32::from(scale_b[i * 3 + k]) / 16.0 - 10.0;
        }
        s.scales.push(c);
    }
    for i in 0..count {
        s.rotations.push(unpack_rotation(le_u32(rot_b, i * 4)));
    }
    if degree > 0 {
        let sh_raw = sh_b.ok_or_else(|| FormatError::Invalid("SPZ v4 SH stream missing".into()))?;
        s.sh_rest = vec![0.0; count * 3 * nc];
        let mut k = 0usize;
        for i in 0..count {
            for j in 0..nc {
                for c in 0..3 {
                    let b = *sh_raw
                        .get(k)
                        .ok_or_else(|| FormatError::Invalid("SPZ v4 SH truncated".into()))?;
                    k += 1;
                    s.sh_rest[i * 3 * nc + c * nc + j] = (f32::from(b) - 128.0) / 128.0;
                }
            }
        }
    }
    s.validate()?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::synth::synthetic;

    fn sig(x: f32) -> f32 {
        sigmoid(x)
    }

    fn assert_close(a: &Splats, b: &Splats, degree: u8) {
        assert_eq!(a.len(), b.len());
        for i in 0..a.len() {
            for k in 0..3 {
                assert!((a.positions[i][k] - b.positions[i][k]).abs() < 2.5e-4);
                assert!((a.scales[i][k] - b.scales[i][k]).abs() < 0.04);
                assert!((a.sh_dc[i][k] - b.sh_dc[i][k]).abs() < 0.02);
            }
            assert!((sig(a.opacities[i]) - sig(b.opacities[i])).abs() < 0.004);
            let dot: f32 = (0..4).map(|k| a.rotations[i][k] * b.rotations[i][k]).sum();
            assert!(dot.abs() > 0.999, "rotation dot {dot}");
        }
        if degree > 0 {
            for (x, y) in a.sh_rest.iter().zip(&b.sh_rest) {
                assert!((x - y).abs() < 0.07, "sh {x} vs {y}");
            }
        }
    }

    #[test]
    fn roundtrip_all_degrees() {
        for d in 0..=3u8 {
            let s = synthetic(300, d, 21 + u64::from(d));
            let bytes = write(&s).unwrap();
            let back = read(&bytes).unwrap();
            assert_eq!(back.coords, Coords::Rub);
            assert_eq!(back.sh_degree, d);
            assert_close(&s.to_coords(Coords::Rub), &back, d);
        }
    }

    #[test]
    fn header_is_correct() {
        let s = synthetic(5, 1, 3);
        let bytes = write(&s).unwrap();
        let mut raw = Vec::new();
        GzDecoder::new(&bytes[..]).read_to_end(&mut raw).unwrap();
        assert_eq!(&raw[..4], b"NGSP");
        assert_eq!(le_u32(&raw, 4), 3);
        assert_eq!(le_u32(&raw, 8), 5);
        assert_eq!(raw[12], 1);
        assert_eq!(raw[13], FRACTIONAL_BITS);
        assert_eq!(raw.len(), HEADER_V23 + 5 * (9 + 1 + 3 + 3 + 4 + 9));
    }

    #[test]
    fn rotation_pack_roundtrip() {
        let s = synthetic(1000, 0, 77);
        for r in &s.rotations {
            let back = unpack_rotation(pack_rotation(*r));
            let dot: f32 = (0..4).map(|k| r[k] * back[k]).sum();
            assert!(dot.abs() > 0.9995);
        }
    }

    #[test]
    fn negative_positions_survive() {
        let mut s = synthetic(1, 0, 5);
        s.positions[0] = [-3.25, 0.0, 100.5];
        let back = read(&write(&s).unwrap()).unwrap().to_coords(Coords::Rdf);
        assert!((back.positions[0][0] + 3.25).abs() < 3e-4);
        assert!((back.positions[0][2] - 100.5).abs() < 3e-4);
    }

    #[test]
    fn garbage_and_truncation_rejected() {
        assert!(read(b"hello world").is_err());
        assert!(read(&[]).is_err());
        let bytes = write(&synthetic(10, 0, 1)).unwrap();
        assert!(read(&bytes[..bytes.len() / 2]).is_err());
    }

    #[test]
    fn lying_count_rejected() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&MAGIC.to_le_bytes());
        raw.extend_from_slice(&3i32.to_le_bytes());
        raw.extend_from_slice(&100_000_000i32.to_le_bytes());
        raw.extend_from_slice(&[0, 12, 0, 0]);
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&raw).unwrap();
        assert!(read(&enc.finish().unwrap()).is_err());
    }

    #[test]
    fn v4_roundtrip_all_degrees() {
        for d in 0..=3u8 {
            let s = synthetic(300, d, 100 + u64::from(d));
            let bytes = write_v4(&s).unwrap();
            assert_eq!(&bytes[..4], b"NGSP");
            assert_eq!(le_u32(&bytes, 4), 4);
            let back = read(&bytes).unwrap();
            assert_eq!(back.coords, Coords::Rub);
            assert_eq!(back.sh_degree, d);
            assert_eq!(back.antialiased, s.antialiased);
            assert_close(&s.to_coords(Coords::Rub), &back, d);
        }
    }

    #[test]
    fn v4_header_is_correct() {
        let s = synthetic(5, 1, 3);
        let bytes = write_v4(&s).unwrap();
        assert_eq!(&bytes[..4], b"NGSP");
        assert_eq!(le_u32(&bytes, 4), 4);
        assert_eq!(le_u32(&bytes, 8), 5);
        assert_eq!(bytes[12], 1);
        assert_eq!(bytes[13], FRACTIONAL_BITS);
        assert_eq!(bytes[14] & 1, u8::from(s.antialiased));
        assert_eq!(bytes[15], 6);
        assert_eq!(le_u32(&bytes, 16), 32);
        assert!(bytes[20..32].iter().all(|v| *v == 0));
    }

    #[test]
    fn v4_degree_zero_has_five_streams() {
        let bytes = write_v4(&synthetic(8, 0, 9)).unwrap();
        assert_eq!(bytes[15], 5);
        let back = read(&bytes).unwrap();
        assert_eq!(back.sh_degree, 0);
        assert_eq!(back.len(), 8);
    }

    #[test]
    fn v4_antialiased_survives() {
        let mut s = synthetic(16, 2, 11);
        s.antialiased = true;
        let back = read(&write_v4(&s).unwrap()).unwrap();
        assert!(back.antialiased);
        let plain = synthetic(16, 2, 11);
        let back_plain = read(&write_v4(&plain).unwrap()).unwrap();
        assert!(!back_plain.antialiased);
    }

    #[test]
    fn v4_rdf_extension_is_honored() {
        let s = synthetic(24, 1, 31);
        let bytes = write_v4(&s).unwrap();
        // Patch in one ILV record: type 0xADBE0003, len 4, value 6 (RDF).
        // Grow the file by 12 bytes and move the TOC offset to 44.
        let toc_old = le_u32(&bytes, 16) as usize;
        let mut patched = Vec::with_capacity(bytes.len() + 12);
        patched.extend_from_slice(&bytes[..32]);
        patched.extend_from_slice(&EXT_COORD_SYS.to_le_bytes());
        patched.extend_from_slice(&4u32.to_le_bytes());
        patched.extend_from_slice(&6u32.to_le_bytes());
        patched.extend_from_slice(&bytes[toc_old..]);
        patched[14] |= 2;
        let toc_new = (toc_old + 12) as u32;
        patched[16..20].copy_from_slice(&toc_new.to_le_bytes());
        let back = read(&patched).unwrap();
        assert_eq!(back.coords, Coords::Rdf);
    }

    #[test]
    fn v4_unknown_extension_is_skipped() {
        let s = synthetic(12, 0, 41);
        let bytes = write_v4(&s).unwrap();
        let toc_old = le_u32(&bytes, 16) as usize;
        let mut patched = Vec::with_capacity(bytes.len() + 12);
        patched.extend_from_slice(&bytes[..32]);
        patched.extend_from_slice(&0x1234_5678u32.to_le_bytes());
        patched.extend_from_slice(&4u32.to_le_bytes());
        patched.extend_from_slice(&[9u8, 9, 9, 9]);
        patched.extend_from_slice(&bytes[toc_old..]);
        patched[14] |= 2;
        let toc_new = (toc_old + 12) as u32;
        patched[16..20].copy_from_slice(&toc_new.to_le_bytes());
        let back = read(&patched).unwrap();
        assert_eq!(back.coords, Coords::Rub);
        assert_eq!(back.len(), 12);
    }

    #[test]
    fn v4_exotic_coord_system_is_unsupported() {
        let s = synthetic(8, 0, 43);
        let bytes = write_v4(&s).unwrap();
        let toc_old = le_u32(&bytes, 16) as usize;
        let mut patched = Vec::with_capacity(bytes.len() + 12);
        patched.extend_from_slice(&bytes[..32]);
        patched.extend_from_slice(&EXT_COORD_SYS.to_le_bytes());
        patched.extend_from_slice(&4u32.to_le_bytes());
        patched.extend_from_slice(&7u32.to_le_bytes());
        patched.extend_from_slice(&bytes[toc_old..]);
        patched[14] |= 2;
        let toc_new = (toc_old + 12) as u32;
        patched[16..20].copy_from_slice(&toc_new.to_le_bytes());
        let e = read(&patched).unwrap_err();
        assert!(matches!(e, FormatError::Unsupported(_)));
    }

    #[test]
    fn v4_degree_four_is_honest() {
        // Hand-built v4 header claiming SH degree 4.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&MAGIC.to_le_bytes());
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.push(4);
        bytes.push(FRACTIONAL_BITS);
        bytes.push(0);
        bytes.push(6);
        bytes.extend_from_slice(&32u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        let e = read(&bytes).unwrap_err();
        assert!(matches!(e, FormatError::Unsupported(_)));
    }

    #[test]
    fn v4_truncated_corrupt_and_bad_toc_rejected() {
        let good = write_v4(&synthetic(32, 1, 51)).unwrap();
        assert!(read(&good[..good.len() / 2]).is_err());
        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert!(read(&bad_magic).is_err());
        // Corrupt the first byte of the first stream (zstd frame magic).
        let mut corrupt = good.clone();
        let toc = le_u32(&good, 16) as usize;
        let streams = usize::from(good[15]);
        let first = toc + streams * 16;
        corrupt[first] ^= 0xFF;
        assert!(read(&corrupt).is_err());
        // Wrong uncompressed size in TOC entry 0.
        let mut bad_toc = good.clone();
        let us = le_u64(&bad_toc, 40) + 1;
        bad_toc[40..48].copy_from_slice(&us.to_le_bytes());
        assert!(read(&bad_toc).is_err());
        // TOC offset past end of file.
        let mut bad_off = good.clone();
        let off = le_u32(&bad_off, 16) + 100_000;
        bad_off[16..20].copy_from_slice(&off.to_le_bytes());
        assert!(read(&bad_off).is_err());
        // Stream count mismatch for degree 1 (says 5, needs 6).
        let mut bad_ns = good.clone();
        bad_ns[15] = 5;
        assert!(read(&bad_ns).is_err());
    }

    #[test]
    fn v4_lying_count_rejected() {
        let mut bytes = write_v4(&synthetic(4, 0, 61)).unwrap();
        bytes[8..12].copy_from_slice(&100_000_000u32.to_le_bytes());
        assert!(read(&bytes).is_err());
    }

    fn to_external(s: &Splats) -> splats::SplatCloud {
        let rdf = s.to_coords(Coords::Rdf);
        let nc = rest_coeffs(rdf.sh_degree);
        let n = rdf.len();
        let mut rest = vec![0.0f32; n * nc * 3];
        for i in 0..n {
            for j in 0..nc {
                for c in 0..3 {
                    rest[i * nc * 3 + j * 3 + c] = rdf.sh_rest[i * 3 * nc + c * nc + j];
                }
            }
        }
        splats::SplatCloud {
            positions: rdf.positions.clone(),
            log_scales: rdf.scales.clone(),
            rotations: rdf.rotations.clone(),
            opacity_logits: rdf.opacities.clone(),
            sh_dc: rdf.sh_dc.clone(),
            sh_rest: rest,
            sh_degree: rdf.sh_degree,
            antialiased: rdf.antialiased,
        }
    }

    fn from_external(c: &splats::SplatCloud) -> Splats {
        let nc = rest_coeffs(c.sh_degree);
        let n = c.positions.len();
        let mut rest = vec![0.0f32; n * nc * 3];
        for i in 0..n {
            for j in 0..nc {
                for ch in 0..3 {
                    rest[i * 3 * nc + ch * nc + j] = c.sh_rest[i * nc * 3 + j * 3 + ch];
                }
            }
        }
        Splats {
            positions: c.positions.clone(),
            scales: c.log_scales.clone(),
            rotations: c.rotations.clone(),
            opacities: c.opacity_logits.clone(),
            sh_dc: c.sh_dc.clone(),
            sh_rest: rest,
            sh_degree: c.sh_degree,
            antialiased: c.antialiased,
            coords: Coords::Rdf,
        }
    }

    #[test]
    fn v4_splats_crate_reads_our_files() {
        for d in 0..=3u8 {
            let s = synthetic(64, d, 200 + u64::from(d));
            let bytes = write_v4(&s).unwrap();
            let ext = splats::formats::spz::read_spz(&bytes[..]).unwrap();
            let back = from_external(&ext);
            assert_eq!(back.sh_degree, d);
            assert_eq!(back.len(), 64);
            assert_close(&s, &back, d);
        }
    }

    #[test]
    fn v4_we_read_splats_crate_files() {
        use splats::formats::spz::SpzWriteOptions;
        for d in 0..=3u8 {
            let s = synthetic(64, d, 300 + u64::from(d));
            let ext = to_external(&s);
            let mut bytes = Vec::new();
            let opts = SpzWriteOptions {
                version: 4,
                convert_coordinates: true,
                antialiased: s.antialiased,
                ..Default::default()
            };
            splats::formats::spz::write_spz_with(&ext, &mut bytes, opts).unwrap();
            assert_eq!(&bytes[..4], b"NGSP");
            let back = read(&bytes).unwrap().to_coords(Coords::Rdf);
            assert_eq!(back.sh_degree, d);
            assert_close(&s, &back, d);
        }
    }
}
