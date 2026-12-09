use crate::output_path;
use cp_core::{Cancel, Error, Progress, Result};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use std::collections::BTreeMap;
use std::path::Path;

fn e(err: lopdf::Error) -> Error {
    Error::Other(format!("PDF: {err}"))
}

/// Merge PDFs in the given order into `out`.
pub fn merge(inputs: &[String], out: &str, cancel: &Cancel) -> Result<()> {
    if inputs.len() < 2 {
        return Err(Error::Invalid("pick at least two PDFs to merge".into()));
    }
    let mut max_id = 1;
    let mut pages: Vec<(ObjectId, Object)> = vec![];
    let mut objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    for path in inputs {
        cancel.check()?;
        let mut doc = Document::load(path).map_err(e)?;
        if doc.is_encrypted() {
            return Err(Error::Invalid(format!("{path} is password-protected")));
        }
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        // Page order comes from the page tree, not object ids.
        for id in doc.get_pages().into_values() {
            pages.push((id, doc.get_object(id).map_err(e)?.clone()));
        }
        objects.extend(doc.objects);
    }

    let mut out_doc = Document::with_version("1.5");
    let mut catalog: Option<(ObjectId, Object)> = None;
    let mut pages_root: Option<(ObjectId, Object)> = None;
    for (id, obj) in &objects {
        match obj.type_name().unwrap_or(b"") {
            b"Catalog" => {
                catalog.get_or_insert((*id, obj.clone()));
            }
            b"Pages" => {
                if let Ok(d) = obj.as_dict() {
                    let mut d = d.clone();
                    if let Some((_, Object::Dictionary(old))) = &pages_root {
                        d.extend(old);
                    }
                    let keep = pages_root.as_ref().map_or(*id, |p| p.0);
                    pages_root = Some((keep, Object::Dictionary(d)));
                }
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                out_doc.objects.insert(*id, obj.clone());
            }
        }
    }
    let (pages_id, pages_obj) = pages_root.ok_or_else(|| Error::Other("PDF has no page tree".into()))?;
    let (catalog_id, catalog_obj) = catalog.ok_or_else(|| Error::Other("PDF has no catalog".into()))?;
    for (id, obj) in &pages {
        if let Ok(d) = obj.as_dict() {
            let mut d = d.clone();
            d.set("Parent", pages_id);
            out_doc.objects.insert(*id, Object::Dictionary(d));
        }
    }
    if let Ok(d) = pages_obj.as_dict() {
        let mut d = d.clone();
        d.set("Count", pages.len() as u32);
        d.set("Kids", pages.iter().map(|(id, _)| Object::Reference(*id)).collect::<Vec<_>>());
        out_doc.objects.insert(pages_id, Object::Dictionary(d));
    }
    if let Ok(d) = catalog_obj.as_dict() {
        let mut d = d.clone();
        d.set("Pages", pages_id);
        d.remove(b"Outlines");
        out_doc.objects.insert(catalog_id, Object::Dictionary(d));
    }
    out_doc.trailer.set("Root", catalog_id);
    out_doc.max_id = out_doc.objects.keys().map(|k| k.0).max().unwrap_or(1);
    out_doc.renumber_objects();
    out_doc.compress();
    out_doc.save(out).map_err(Error::from)?;
    Ok(())
}

/// One PDF per page: `name - p1.pdf`, `name - p2.pdf`... in `out_dir` (default: next to it).
pub fn split(input: &str, out_dir: Option<&str>, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<Vec<String>> {
    let doc = Document::load(input).map_err(e)?;
    let total: Vec<u32> = doc.get_pages().keys().copied().collect();
    let src = Path::new(input);
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut outs = vec![];
    for &n in &total {
        cancel.check()?;
        progress(Progress { done: outs.len() as u64, total: total.len() as u64, message: format!("page {n}") });
        let mut d = doc.clone();
        let others: Vec<u32> = total.iter().copied().filter(|&p| p != n).collect();
        d.delete_pages(&others);
        d.prune_objects();
        d.compress();
        let out = output_path(&src.with_file_name(format!("{stem} - p{n}.pdf")), out_dir, "pdf");
        d.save(&out).map_err(Error::from)?;
        outs.push(out.to_string_lossy().into_owned());
    }
    Ok(outs)
}

/// Each image becomes one page sized to the image (longest side = A4 height).
pub fn images_to_pdf(images: &[String], out: &str, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<()> {
    if images.is_empty() {
        return Err(Error::Invalid("no images".into()));
    }
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<Object> = vec![];
    for (i, p) in images.iter().enumerate() {
        cancel.check()?;
        progress(Progress { done: i as u64, total: images.len() as u64, message: p.clone() });
        let img = crate::image_conv::load(Path::new(p))?.to_rgb8();
        let (pw, ph) = (img.width() as f32, img.height() as f32);
        let mut jpeg = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90).encode_image(&img).map_err(Error::other)?;
        let scale = 842.0 / pw.max(ph);
        let (w, h) = (pw * scale, ph * scale);
        let mut stream = Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image",
                "Width" => img.width() as i64, "Height" => img.height() as i64,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode",
            },
            jpeg,
        );
        stream.allows_compression = false; // already JPEG
        let img_id = doc.add_object(stream);
        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new("cm", vec![w.into(), 0.into(), 0.into(), h.into(), 0.into(), 0.into()]),
                Operation::new("Do", vec!["Im0".into()]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().map_err(e)?));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Contents" => content_id,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => img_id } },
        });
        kids.push(page_id.into());
    }
    let count = kids.len() as i64;
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }));
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    doc.save(out).map_err(Error::from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_merge_split() {
        let d = std::env::temp_dir().join(format!("cpconv-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mk = |name: &str, color: u8| {
            let p = d.join(name);
            image::RgbImage::from_pixel(40, 20, image::Rgb([color, 0, 0])).save(&p).unwrap();
            p.to_string_lossy().into_owned()
        };
        let (a, b, c) = (mk("a.png", 10), mk("b.png", 90), mk("c.png", 200));
        let one = d.join("one.pdf").to_string_lossy().into_owned();
        let two = d.join("two.pdf").to_string_lossy().into_owned();
        images_to_pdf(&[a.clone(), b], &one, &Cancel::new(), &mut |_| {}).unwrap();
        images_to_pdf(&[c], &two, &Cancel::new(), &mut |_| {}).unwrap();
        assert_eq!(Document::load(&one).unwrap().get_pages().len(), 2);

        let merged = d.join("merged.pdf").to_string_lossy().into_owned();
        merge(&[one.clone(), two], &merged, &Cancel::new()).unwrap();
        assert_eq!(Document::load(&merged).unwrap().get_pages().len(), 3);

        let parts = split(&merged, None, &Cancel::new(), &mut |_| {}).unwrap();
        assert_eq!(parts.len(), 3);
        for p in &parts {
            assert_eq!(Document::load(p).unwrap().get_pages().len(), 1);
        }
        assert!(merge(&[one], &merged, &Cancel::new()).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
