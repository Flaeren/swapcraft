//! Joining PDFs with bookmarks and cutting a page box, in-process with `lopdf`, for the sheets the CAD
//! engine writes (one small PDF per layout).

use std::collections::BTreeMap;
use std::path::Path;

use lopdf::{Bookmark, Dictionary, Document, Object, ObjectId};

/// Page attributes a page may inherit from its `Pages` ancestors. The merged file has one flat `Pages`
/// node, so they are copied onto each page first.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

pub(crate) fn flatten_inherited(doc: &mut Document) {
    let ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for id in ids {
        let mut found: Vec<(Vec<u8>, Object)> = Vec::new();
        for key in INHERITED {
            let mut cur = id;
            // a page tree is shallow; the bound only protects against a malformed loop
            for _ in 0..32 {
                let Ok(dict) = doc.get_dictionary(cur) else { break };
                if let Ok(v) = dict.get(key) {
                    if cur != id {
                        found.push((key.to_vec(), v.clone()));
                    }
                    break;
                }
                match dict.get(b"Parent").and_then(Object::as_reference) {
                    Ok(parent) => cur = parent,
                    Err(_) => break,
                }
            }
        }
        if let Ok(Object::Dictionary(page)) = doc.get_object_mut(id) {
            for (k, v) in found {
                page.set(k, v);
            }
        }
    }
}

/// Joins the PDFs in `parts` (bookmark title, file), in order, into `out`. Each bookmark points at the
/// first page of its part.
pub fn merge_with_bookmarks(parts: &[(String, &Path)], out: &Path) -> Result<(), String> {
    let mut max_id = 1;
    let mut pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged = Document::with_version("1.5");
    // (title, number of pages) per part: the bookmarks are added once the objects have their final numbers
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for (title, path) in parts {
        let mut doc = Document::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        flatten_inherited(&mut doc);
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;
        let mut n = 0;
        for id in doc.get_pages().into_values() {
            let page = doc.get_object(id).map_err(|e| e.to_string())?.to_owned();
            pages.insert(id, page);
            n += 1;
        }
        counts.push((title.as_str(), n));
        objects.extend(doc.objects);
    }

    let mut catalog: Option<(ObjectId, Object)> = None;
    let mut pages_node: Option<(ObjectId, Object)> = None;
    for (id, object) in objects {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" => {
                catalog = Some((catalog.as_ref().map(|(i, _)| *i).unwrap_or(id), object));
            }
            b"Pages" => {
                if let Ok(dict) = object.as_dict() {
                    let mut dict = dict.clone();
                    if let Some((_, old)) = &pages_node
                        && let Ok(old) = old.as_dict()
                    {
                        dict.extend(old);
                    }
                    pages_node = Some((pages_node.as_ref().map(|(i, _)| *i).unwrap_or(id), Object::Dictionary(dict)));
                }
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                merged.objects.insert(id, object);
            }
        }
    }
    let (pages_id, pages_obj) = pages_node.ok_or("no page tree in the sheets")?;
    let (catalog_id, catalog_obj) = catalog.ok_or("no catalog in the sheets")?;

    for (id, object) in &pages {
        if let Ok(dict) = object.as_dict() {
            let mut dict = dict.clone();
            dict.set("Parent", pages_id);
            merged.objects.insert(*id, Object::Dictionary(dict));
        }
    }
    let mut node: Dictionary = pages_obj.as_dict().map_err(|e| e.to_string())?.clone();
    node.set("Count", pages.len() as u32);
    node.set("Kids", pages.keys().map(|k| Object::Reference(*k)).collect::<Vec<_>>());
    merged.objects.insert(pages_id, Object::Dictionary(node));

    let mut cat: Dictionary = catalog_obj.as_dict().map_err(|e| e.to_string())?.clone();
    cat.set("Pages", pages_id);
    cat.set("PageMode", "UseOutlines");
    cat.remove(b"Outlines");
    merged.objects.insert(catalog_id, Object::Dictionary(cat));
    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged.objects.len() as u32;
    merged.renumber_objects();
    merged.adjust_zero_pages();
    // After renumbering, every id taken before is stale: the catalog is found again through the trailer and each
    // bookmark points at the first page of its part, counted in the final page order. (Before 0.7 the outline was
    // hung on whatever object had the catalog's old number and pointed at old page numbers: no reader showed it.)
    let root = merged.trailer.get(b"Root").and_then(Object::as_reference).map_err(|e| e.to_string())?;
    let page_ids: Vec<ObjectId> = merged.get_pages().into_values().collect();
    let mut at = 0;
    for (title, n) in counts {
        if let Some(&page) = page_ids.get(at) {
            merged.add_bookmark(Bookmark::new(title.to_owned(), [0.0, 0.0, 0.0], 0, page), None);
        }
        at += n;
    }
    if let Some(outline) = merged.build_outline()
        && let Ok(Object::Dictionary(cat)) = merged.get_object_mut(root)
    {
        cat.set("Outlines", Object::Reference(outline));
    }
    merged.save(out).map_err(|e| e.to_string())?;
    Ok(())
}

/// The `https` address of a link on this page, if it has one.
fn linked_address(doc: &Document, page: ObjectId) -> Option<String> {
    let deref = |o: &Object| match o {
        Object::Reference(id) => doc.get_object(*id).ok().cloned(),
        other => Some(other.clone()),
    };
    let annots = deref(doc.get_dictionary(page).ok()?.get(b"Annots").ok()?)?;
    annots.as_array().ok()?.iter().find_map(|a| {
        let annot = deref(a)?;
        let action = deref(annot.as_dict().ok()?.get(b"A").ok()?)?;
        let uri = action.as_dict().ok()?.get(b"URI").ok()?.as_str().ok()?;
        Some(String::from_utf8_lossy(uri).into_owned())
    })
}

/// In the PDF `src`, the page carrying a link to `marks[n]` gets the look of the first page of `drawings[n]`. The page
/// itself stays the same object, so links and bookmarks that lead to it still do. Every mark must be found.
pub fn put_drawings(src: &Path, marks: &[String], drawings: &[std::path::PathBuf], out: &Path) -> Result<(), String> {
    let mut doc = Document::load(src).map_err(|e| format!("{}: {e}", src.display()))?;
    flatten_inherited(&mut doc);
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    for (mark, path) in marks.iter().zip(drawings) {
        let page = *pages.iter().find(|p| linked_address(&doc, **p).as_ref() == Some(mark)).ok_or("the page of a drawing was not found")?;
        let mut drawing = Document::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        flatten_inherited(&mut drawing);
        drawing.renumber_objects_with(doc.max_id + 1);
        doc.max_id = drawing.max_id;
        let first = *drawing.get_pages().values().next().ok_or("a drawing has no page")?;
        let look = drawing.get_dictionary(first).map_err(|e| e.to_string())?.clone();
        for (id, object) in drawing.objects {
            if !matches!(object.type_name().unwrap_or(b""), b"Catalog" | b"Pages" | b"Page" | b"Outlines" | b"Outline") {
                doc.objects.insert(id, object);
            }
        }
        // the link that marked the page goes from the file too: the document's structure (WordCraft 0.21) still names it
        let notes: Vec<ObjectId> = match doc.get_dictionary(page).ok().and_then(|d| d.get(b"Annots").ok()).and_then(|a| doc.dereference(a).ok()) {
            Some((_, Object::Array(list))) => list.iter().filter_map(|o| o.as_reference().ok()).collect(),
            _ => Vec::new(),
        };
        for id in notes {
            doc.objects.insert(id, Object::Null);
        }
        let Ok(Object::Dictionary(target)) = doc.get_object_mut(page) else { return Err("a page cannot be changed".to_owned()) };
        for key in [b"Annots".as_slice(), b"CropBox", b"Rotate", b"Group"] {
            target.remove(key);
        }
        for key in [b"Contents".as_slice(), b"Resources", b"MediaBox", b"CropBox", b"Group"] {
            if let Ok(value) = look.get(key) {
                target.set(key, value.clone());
            }
        }
    }
    doc.prune_objects();
    doc.save(out).map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes `src` to `out` with page 1's MediaBox and CropBox set to `rect` (`[x0, y0, x1, y1]`, points,
/// origin at the bottom left) and every other page dropped. The content is not touched, so the page
/// keeps its vector data and its size on disk.
pub fn crop_first_page(src: &Path, out: &Path, rect: [f64; 4]) -> Result<(), String> {
    let mut doc = Document::load(src).map_err(|e| format!("{}: {e}", src.display()))?;
    flatten_inherited(&mut doc);
    let pages = doc.get_pages();
    let first = *pages.values().next().ok_or("the export has no page")?;
    for (n, _) in pages.iter().skip(1) {
        doc.delete_pages(&[*n]);
    }
    let arr = |r: [f64; 4]| Object::Array(r.iter().map(|v| Object::Real(*v as f32)).collect());
    if let Ok(Object::Dictionary(page)) = doc.get_object_mut(first) {
        page.set("MediaBox", arr(rect));
        page.set("CropBox", arr(rect));
    }
    doc.save(out).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    /// A PDF of `n` empty pages, each with a lot of filler objects so the numbers move when merged.
    fn pdf_with_pages(path: &Path, n: usize, filler: usize) {
        let mut doc = Document::with_version("1.5");
        for i in 0..filler {
            doc.add_object(Object::Integer(i as i64));
        }
        let pages_id = doc.new_object_id();
        let kids: Vec<Object> = (0..n)
            .map(|_| doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()] }).into())
            .collect();
        doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => n as i64 }));
        // an outline of its own, numbered before the catalog, as WordCraft writes: the merge drops it, so every
        // number after it moves when the merged file is renumbered (the case that hid the bookmarks before 0.7)
        let own_outline = doc.add_object(dictionary! { "Type" => "Outlines", "Count" => 0 });
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id, "Outlines" => own_outline });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    /// The catalog itself carries the outline, and bookmark k opens the first page of part k.
    #[test]
    fn bookmarks_hang_on_the_catalog_and_open_the_right_pages() {
        let dir = std::env::temp_dir().join(format!("vf_pdfmerge_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("a.pdf"), dir.join("b.pdf"), dir.join("c.pdf"));
        pdf_with_pages(&a, 2, 40);
        pdf_with_pages(&b, 3, 5);
        pdf_with_pages(&c, 1, 70);
        let out = dir.join("out.pdf");
        merge_with_bookmarks(&[("Uno".into(), &a), ("Due \u{e8}".into(), &b), ("Tre".into(), &c)], &out).unwrap();
        let doc = Document::load(&out).unwrap();
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        assert_eq!(pages.len(), 6);
        let outline = doc.catalog().unwrap().get(b"Outlines").and_then(Object::as_reference).expect("the catalog has the outline");
        let mut item = doc.get_dictionary(outline).unwrap().get(b"First").and_then(Object::as_reference).unwrap();
        let mut opened = Vec::new();
        loop {
            let dict = doc.get_dictionary(item).unwrap();
            let action = doc.get_dictionary(dict.get(b"A").and_then(Object::as_reference).unwrap()).unwrap();
            let target = action.get(b"D").and_then(Object::as_array).unwrap()[0].as_reference().unwrap();
            opened.push(pages.iter().position(|p| *p == target).expect("a bookmark points at a page of the file"));
            match dict.get(b"Next").and_then(Object::as_reference) {
                Ok(next) => item = next,
                Err(_) => break,
            }
        }
        assert_eq!(opened, [0, 2, 5]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
