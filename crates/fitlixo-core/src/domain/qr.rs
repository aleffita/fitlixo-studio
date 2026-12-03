use qrcodegen::{QrCode, QrCodeEcc};

use crate::domain::string_vault::{sid, sv};

pub fn livepix_url() -> &'static str {
    sv(sid::LIVEPIX_URL)
}

pub fn livepix_handle() -> &'static str {
    sv(sid::LIVEPIX_HANDLE)
}

/// Encodes the fixed LivePix community support URL into a boolean QR matrix
/// (`true` = dark module, `false` = light module).
pub fn encode_livepix_matrix() -> Vec<Vec<bool>> {
    let qr = QrCode::encode_text(livepix_url(), QrCodeEcc::Medium)
        .expect("LIVEPIX_URL is a valid QR payload");
    let size = qr.size();
    let mut rows = Vec::with_capacity(size as usize);
    for y in 0..size {
        let mut row = Vec::with_capacity(size as usize);
        for x in 0..size {
            row.push(qr.get_module(x, y));
        }
        rows.push(row);
    }
    rows
}

/// Generates a clean, scannable vector SVG of the LivePix QR code with a 4-module quiet zone.
pub fn livepix_qr_svg() -> String {
    let matrix = encode_livepix_matrix();
    let n = matrix.len();
    let border = 4usize;
    let total = n + border * 2;
    let mut paths = String::new();
    for (y, row) in matrix.iter().enumerate() {
        for (x, &dark) in row.iter().enumerate() {
            if dark {
                paths.push_str(&format!("M{},{}h1v1h-1z", x + border, y + border));
            }
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n\
         <path d=\"{paths}\" fill=\"#0a0714\"/>\n\
         </svg>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn livepix_qr_matrix_is_square_and_has_finder_corners() {
        let m = encode_livepix_matrix();
        let n = m.len();
        assert!(n >= 21);
        assert!(m.iter().all(|r| r.len() == n));
        // Top-left 7x7 finder pattern outer corners are dark
        assert!(m[0][0]);
        assert!(m[0][6]);
        assert!(m[6][0]);
        assert!(m[6][6]);
        // Center 3x3 of top-left finder is dark
        assert!(m[3][3]);
    }

    #[test]
    fn livepix_qr_svg_is_valid_svg() {
        let svg = livepix_qr_svg();
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("<svg "));
        assert!(svg.contains("viewBox=\"0 0 "));
        assert!(svg.contains("fill=\"#ffffff\""));
    }
}
