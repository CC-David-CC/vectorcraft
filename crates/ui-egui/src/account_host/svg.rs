//! A bounded, unbound import of the desktop's canonical rectangle SVG.
//! Only that drawing and its own confirmed flips can use this export route.

use super::{AccountProjectState, VectorcraftApp};
use serde_json::{Value, json};
use std::sync::Arc;
use vectorcraft_doc::{Document, NodeKind};

pub const MAX_ACCOUNT_SVG_BYTES: usize = 256 * 1024;
const MAX_SHAPES: usize = 128;
const INVALID: &str = "Choose an SVG with 1–128 plain filled rectangles on one artboard.";
const CHANGED: &str = "The imported VectorCraft drawing changed. Check it before continuing.";

// Check the narrow wire format before giving bytes to the SVG reader. This is
// deliberately not general XML: there is no second syntax for links or markup.
fn dimensions(source: &str) -> Option<(u32, u32, usize)> {
    fn number(input: &mut &str, key: &str) -> Option<u32> {
        let (digits, rest) = input.strip_prefix(key)?.split_once('"')?;
        if digits.len() > 4 || (digits.len() > 1 && digits.starts_with('0')) || !digits.bytes().all(|n| n.is_ascii_digit()) {
            return None;
        }
        *input = rest;
        digits.parse().ok()
    }
    let mut s = source.strip_prefix("<svg xmlns=\"http://www.w3.org/2000/svg\"")?;
    let w = number(&mut s, " width=\"")?;
    let h = number(&mut s, " height=\"")?;
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) || w * h > 4 * 1024 * 1024 {
        return None;
    }
    s = s.strip_prefix(&format!(" viewBox=\"0 0 {w} {h}\">"))?;
    let mut count = 0;
    while s.starts_with("<rect ") && count < MAX_SHAPES {
        let x = number(&mut s, "<rect x=\"")?;
        let y = number(&mut s, " y=\"")?;
        let width = number(&mut s, " width=\"")?;
        let height = number(&mut s, " height=\"")?;
        let (fill, rest) = s.strip_prefix(" fill=\"#")?.split_once("\"/>")?;
        if width == 0 || height == 0 || x + width > w || y + height > h || fill.len() != 6 || !fill.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        s = rest;
        count += 1;
    }
    (count > 0 && s == "</svg>").then_some((w, h, count))
}

fn summary(doc: &Document, revision: u64) -> Value {
    let board = doc.artboards[0].rect;
    json!({"revision":revision.to_string(),"width":board.width() as u32,"height":board.height() as u32,"objects":doc.layers[0].children().map_or(0, Vec::len)})
}

impl VectorcraftApp {
    /// Import once into a fresh editor. Never treat a label as a file path.
    pub fn start_account_svg(&mut self, name: &str, bytes: &[u8]) -> Result<AccountProjectState, String> {
        if self.services.account_dispatch.is_none() || self.account_host.document.is_some() || !self.session.documents().is_empty() {
            return Err("Import this SVG in an empty account window.".into());
        }
        if bytes.len() > MAX_ACCOUNT_SVG_BYTES
            || !(5..=255).contains(&name.len())
            || name.contains(['/', '\\'])
            || name.chars().any(char::is_control)
            || !name.to_ascii_lowercase().ends_with(".svg")
        {
            return Err(INVALID.into());
        }
        let svg = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
        let (width, height, count) = dimensions(svg).ok_or(INVALID)?;
        let (doc, warnings) = vectorcraft_svg::import_within(svg, &Default::default(), 2 * MAX_SHAPES).map_err(|_| INVALID)?;
        let [board] = doc.artboards.as_slice() else { return Err(INVALID.into()) };
        let [layer] = doc.layers.as_slice() else { return Err(INVALID.into()) };
        let objects = layer.children().ok_or(INVALID)?;
        if !warnings.is_empty()
            || board.rect.x0 != 0.0
            || board.rect.y0 != 0.0
            || board.rect.width() != f64::from(width)
            || board.rect.height() != f64::from(height)
            || objects.len() != count
            || layer.locked
            || !layer.visible
            || objects.iter().any(|n| n.locked || !n.visible || !matches!(n.kind, NodeKind::Path { guide: false, clipping: false, .. }))
        {
            return Err(INVALID.into());
        }
        self.session.add_document(doc, None);
        let document = self.session.active_mut().ok_or(INVALID)?;
        document.mark_unsaved();
        self.account_host.document = Some(document.uid);
        self.account_host.imported_svg = Some(Arc::clone(&document.doc));
        self.sync_views();
        self.account_project_state().ok_or_else(|| INVALID.into())
    }

    fn account_svg(&self, document_id: u64, path: Option<&str>, args: &Value) -> Result<(&Document, u64), String> {
        let state = self.account_project_state().ok_or(CHANGED)?;
        let active = self.session.active().ok_or(CHANGED)?;
        let imported = self.account_host.imported_svg.as_ref().ok_or(CHANGED)?;
        if path.is_some()
            || state.path.is_some()
            || active.uid != document_id
            || state.document_id != document_id
            || !Arc::ptr_eq(imported, &active.doc)
            || !args.as_object().is_some_and(|fields| fields.len() == 1)
            || args.get("revision").and_then(Value::as_str) != Some(state.revision.to_string().as_str())
        {
            return Err(CHANGED.into());
        }
        if state.unfinished_edit || state.operation_pending || !state.capturable {
            return Err("Finish the active VectorCraft edit or operation first.".into());
        }
        Ok((imported, state.revision))
    }

    pub(super) fn flip_account_artwork(&mut self, document_id: u64, path: Option<&str>, args: &Value) -> Result<Value, String> {
        let (doc, revision) = self.account_svg(document_id, path, args)?;
        let board = doc.artboards[0].rect;
        let ids = doc.layers[0].children().ok_or(CHANGED)?.iter().map(|n| n.id.0).collect::<Vec<_>>();
        // Explicit targets ignore the current selection. Reflect about the artboard,
        // including any blank margins, in a single native undo step.
        let result = self
            .run("object.transform", json!({"ids":ids,"matrix":[-1,0,0,1,board.x0 + board.x1,0]}))
            .map_err(|_| "VectorCraft could not flip this artwork.")?;
        let active = self.session.active().ok_or(CHANGED)?;
        let done = result["ids"].as_array().ok_or(CHANGED)?;
        if active.uid != document_id
            || active.revision == revision
            || done.len() != ids.len()
            || ids.iter().any(|id| !done.iter().any(|item| item.as_u64() == Some(*id)))
        {
            return Err(CHANGED.into());
        }
        self.account_host.imported_svg = Some(Arc::clone(&active.doc));
        Ok(summary(&active.doc, active.revision))
    }

    /// Full artboard, in memory only. No source title, editing payload or external assets.
    pub fn capture_account_svg(&self, document_id: u64, path: Option<&str>, args: &Value) -> Result<(Value, Vec<u8>), String> {
        let (doc, revision) = self.account_svg(document_id, path, args)?;
        let mut copy = doc.clone();
        copy.title.clear();
        let options = vectorcraft_svg::ExportOptions {
            artboard: Some(0),
            object_ids: vectorcraft_svg::ObjectIds::Minimal,
            units: Some(vectorcraft_svg::SizeUnit::Px),
            minify: true,
            ..Default::default()
        };
        let (svg, warnings) = vectorcraft_svg::export_with_report(&copy, &options);
        if !warnings.is_empty() || svg.is_empty() || svg.len() > 1024 * 1024 {
            return Err("VectorCraft could not export the entire SVG.".into());
        }
        Ok((summary(doc, revision), svg.into_bytes()))
    }
}
