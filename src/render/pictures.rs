//! A PNG of a picture. From our Tequila (render/pictures.rs, GPL-3.0-or-later).
use zlib_rs::crc32::crc32;

pub(crate) fn png([width, height]: [u32; 2], texels: &[u8]) -> Vec<u8> {
    let mut rows = Vec::with_capacity(texels.len() + height as usize);
    for row in texels.chunks_exact(3 * width.max(1) as usize) {
        // (No row is told by the one above it.)
        rows.push(0);
        rows.extend_from_slice(row);
    }
    let mut packed = vec![0; zlib_rs::compress_bound(rows.len())];
    let (packed, _) = zlib_rs::compress_slice(&mut packed, &rows, zlib_rs::DeflateConfig::new(3));
    let head = [&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in [(b"IHDR", &head[..]), (b"IDAT", packed), (b"IEND", &[])] {
        file.extend((data.len() as u32).to_be_bytes());
        let from = file.len();
        file.extend(name);
        file.extend(data);
        let sum = crc32(0, &file[from..]);
        file.extend(sum.to_be_bytes());
    }
    file
}
