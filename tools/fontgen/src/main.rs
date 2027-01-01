use std::fmt::Write as _;
use std::path::{Path, PathBuf};

struct Spec {
    name: &'static str,
    px: f32,
    first: u32,
    last: u32,
}

const SPECS: &[Spec] = &[
    Spec { name: "clock", px: 28.0, first: 32, last: 126 },
    Spec { name: "big", px: 96.0, first: 48, last: 58 },
    Spec { name: "ui", px: 20.0, first: 32, last: 255 },
];

const EURO_CODE: u32 = 0x80;

fn main() {
    let root = workspace_root();
    let ttf = std::fs::read(root.join("tools/fontgen/assets/SpaceGrotesk-Medium.ttf"))
        .expect("font asset missing");
    let font = fontdue::Font::from_bytes(ttf.as_slice(), fontdue::FontSettings::default())
        .expect("failed to parse font");

    std::fs::create_dir_all(root.join("kernel/assets")).unwrap();

    let mut out = String::from(
        "use super::text::{Font, GlyphMeta};\n",
    );
    for spec in SPECS {
        out.push_str(&generate(&font, spec, &root));
    }
    std::fs::write(root.join("kernel/src/gfx/font_data.rs"), out).unwrap();
    println!("wrote kernel/src/gfx/font_data.rs");
}

fn generate(font: &fontdue::Font, spec: &Spec, root: &Path) -> String {
    let px = spec.px;
    let name = spec.name;
    let lm = font.horizontal_line_metrics(px).expect("no horizontal metrics");
    let mut bitmap: Vec<u8> = Vec::new();
    let mut metas = String::new();
    let mut digit_advance: i16 = 0;

    for cp in spec.first..=spec.last {
        let c = if cp == EURO_CODE { '€' } else { char::from_u32(cp).unwrap() };
        if c.is_control() {
            writeln!(
                metas,
                "        GlyphMeta {{ xmin: 0, ymin: 0, w: 0, h: 0, advance: 0, offset: 0 }},"
            )
            .unwrap();
            continue;
        }
        let (m, bm) = font.rasterize(c, px);
        let offset = bitmap.len();
        bitmap.extend_from_slice(&bm);
        let advance = m.advance_width.round() as i16;
        if c.is_ascii_digit() {
            digit_advance = digit_advance.max(advance);
        }
        writeln!(
            metas,
            "        GlyphMeta {{ xmin: {}, ymin: {}, w: {}, h: {}, advance: {}, offset: {} }},",
            m.xmin, m.ymin, m.width, m.height, advance, offset
        )
        .unwrap();
    }

    let bin = format!("font_{name}.bin");
    std::fs::write(root.join("kernel/assets").join(&bin), &bitmap).unwrap();
    println!("wrote kernel/assets/{bin} ({} bytes, {} glyphs)", bitmap.len(), spec.last - spec.first + 1);

    format!(
        "\npub static FONT_{}: Font = Font {{\n    first_char: {},\n    glyphs: &[\n{}    ],\n    bitmap: include_bytes!(\"../../assets/{}\"),\n    ascent: {},\n    descent: {},\n    line_height: {},\n    digit_advance: {},\n}};\n",
        name.to_uppercase(),
        spec.first,
        metas,
        bin,
        lm.ascent.round() as i16,
        lm.descent.round() as i16,
        lm.new_line_size.round() as i16,
        digit_advance
    )
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}
