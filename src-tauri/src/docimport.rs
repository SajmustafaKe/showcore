//! Text-only slide import from `.pptx`, `.pdf` and `.txt` files.

use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 100 * 1024 * 1024;
/// Cap on a single decompressed slide part (zip-bomb guard).
const MAX_SLIDE_XML: u64 = 32 * 1024 * 1024;

/// One entry per slide/page, text only, lines joined with '\n', trimmed; slides with no text are
/// kept as empty strings.
pub fn import_slides(path: &Path) -> Result<Vec<String>, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read file: {e}"))?;
    if meta.len() > MAX_BYTES {
        return Err("file is larger than 100 MB".into());
    }
    match ext.as_str() {
        "pptx" => import_pptx(path),
        "pdf" => import_pdf(path),
        "txt" => {
            let text = std::fs::read_to_string(path)
                .map_err(|_| "not a readable UTF-8 text file".to_string())?;
            Ok(split_blocks(&text))
        }
        _ => Err("unsupported file type (use .pptx, .pdf or .txt)".into()),
    }
}

/// Blank-line-separated blocks, each trimmed.
fn split_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                out.push(cur.join("\n"));
                cur.clear();
            }
        } else {
            cur.push(line.trim());
        }
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

fn import_pptx(path: &Path) -> Result<Vec<String>, String> {
    const BAD: &str = "not a PowerPoint .pptx file";
    let file = std::fs::File::open(path).map_err(|e| format!("cannot open file: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| BAD.to_string())?;
    let mut slides: Vec<(u32, String)> = zip
        .file_names()
        .filter_map(|n| {
            let num = n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
            Some((num.parse().ok()?, n.to_string()))
        })
        .collect();
    if slides.is_empty() {
        return Err(BAD.into());
    }
    slides.sort_unstable_by_key(|(n, _)| *n);
    slides
        .into_iter()
        .map(|(_, name)| {
            let mut xml = String::new();
            zip.by_name(&name)
                .map_err(|_| BAD.to_string())?
                .take(MAX_SLIDE_XML)
                .read_to_string(&mut xml)
                .map_err(|_| BAD.to_string())?;
            Ok(slide_text(&xml))
        })
        .collect()
}

/// Paragraph text of one slide: `<a:t>` runs concatenated per `<a:p>`, `<a:br/>` as a newline.
fn slide_text(xml: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut para = String::new();
    let mut in_t = false;
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        if in_t {
            para.push_str(&unescape(&rest[..lt]));
        }
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[..gt];
        rest = &rest[gt + 1..];
        let name_end = tag
            .char_indices()
            .skip(1)
            .find(|&(_, c)| c.is_whitespace() || c == '/')
            .map_or(tag.len(), |(i, _)| i);
        let self_closing = tag.ends_with('/');
        match (&tag[..name_end], self_closing) {
            ("a:t", false) => in_t = true,
            ("/a:t", _) => in_t = false,
            ("a:br", _) => para.push('\n'),
            ("/a:p", _) => {
                let line = para.trim();
                if !line.is_empty() {
                    lines.push(line.to_string());
                }
                para.clear();
            }
            _ => {}
        }
    }
    lines.join("\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').and_then(|semi| {
            let ch = match &rest[1..semi] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                r => {
                    let n = r.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(h) => u32::from_str_radix(h, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((ch, semi))
        });
        match decoded {
            Some((ch, semi)) => {
                out.push(ch);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn import_pdf(path: &Path) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read file: {e}"))?;
    let doc =
        lopdf::Document::load_mem(&bytes).map_err(|_| "not a readable PDF file".to_string())?;
    if doc.is_encrypted() {
        return Err("PDF is password-protected".into());
    }
    Ok(doc
        .get_pages()
        .keys()
        // A page whose text cannot be decoded (e.g. image-only) stays an empty slide.
        .map(|&n| {
            let text = doc.extract_text(&[n]).unwrap_or_default();
            text.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("docimport-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn slide(paras: &str) -> String {
        format!(
            r#"<?xml version="1.0"?><p:sld xmlns:a="x" xmlns:p="y"><p:cSld><p:spTree><p:sp><p:txBody>{paras}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
        )
    }

    #[test]
    fn pptx_orders_numerically_and_extracts_text() {
        let path = tmp("t.pptx");
        let mut zw = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        let parts = [
            (
                "ppt/slides/slide10.xml",
                slide("<a:p><a:r><a:t>ten</a:t></a:r></a:p>"),
            ),
            (
                "ppt/slides/slide2.xml",
                slide(
                    "<a:p><a:r><a:rPr lang=\"en\"/><a:t>Faith &amp; </a:t></a:r><a:r><a:t>Hope &lt;3&#33;</a:t></a:r></a:p>\
                     <a:p><a:endParaRPr/></a:p><a:p><a:r><a:t>Line two</a:t></a:r></a:p>",
                ),
            ),
            (
                "ppt/slides/slide1.xml",
                slide("<a:p><a:endParaRPr lang=\"en\"/></a:p>"),
            ),
            ("ppt/slides/_rels/slide1.xml.rels", "<x/>".into()),
            (
                "ppt/slideLayouts/slideLayout1.xml",
                slide("<a:p><a:r><a:t>layout</a:t></a:r></a:p>"),
            ),
        ];
        for (name, body) in parts {
            zw.start_file(name, opts).unwrap();
            zw.write_all(body.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
        assert_eq!(
            import_slides(&path).unwrap(),
            vec!["", "Faith & Hope <3!\nLine two", "ten"]
        );
    }

    #[test]
    fn pptx_rejects_non_zip_and_wrong_zip() {
        let path = tmp("bad.pptx");
        std::fs::write(&path, b"garbage").unwrap();
        assert_eq!(
            import_slides(&path).unwrap_err(),
            "not a PowerPoint .pptx file"
        );
        let path = tmp("empty.pptx");
        let mut zw = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zw.start_file("a.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zw.finish().unwrap();
        assert_eq!(
            import_slides(&path).unwrap_err(),
            "not a PowerPoint .pptx file"
        );
    }

    #[test]
    fn txt_splits_on_blank_lines() {
        let path = tmp("t.txt");
        std::fs::write(&path, "\n one \r\n two\r\n\r\n\r\nthree\n").unwrap();
        assert_eq!(import_slides(&path).unwrap(), vec!["one\ntwo", "three"]);
    }

    #[test]
    fn unknown_extension_and_garbage_pdf() {
        let path = tmp("x.doc");
        std::fs::write(&path, b"x").unwrap();
        assert!(import_slides(&path).is_err());
        let path = tmp("bad.pdf");
        std::fs::write(&path, b"not a pdf").unwrap();
        assert_eq!(import_slides(&path).unwrap_err(), "not a readable PDF file");
    }

    #[test]
    fn pdf_one_string_per_page() {
        use lopdf::content::{Content, Operation};
        use lopdf::{Document, Object, Stream, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
        let mut kids = Vec::new();
        for text in ["Amazing Grace", "How Great"] {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![50.into(), 700.into()]),
                    Operation::new("Tj", vec![Object::string_literal(text)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let cid = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let pid = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => cid,
            });
            kids.push(pid.into());
        }
        doc.objects.insert(
            pages_id,
            dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => 2,
                "Resources" => resources, "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            }
            .into(),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        let path = tmp("t.pdf");
        doc.save(&path).unwrap();
        assert_eq!(
            import_slides(&path).unwrap(),
            vec!["Amazing Grace", "How Great"]
        );
    }
}
