use std::{cell::RefCell, rc::Rc};

use super::*;

fn editor() -> (VectorcraftApp, Rc<RefCell<Vec<AccountIntent>>>) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let capture = events.clone();
    let mut app = VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services {
            account_dispatch: Some(Box::new(move |event| {
                capture.borrow_mut().push(event);
                Ok(())
            })),
            download: Some(Box::new(|_, _| panic!("hosted project saves must use Storage"))),
            ..Default::default()
        },
    );
    let state = app.start_account_document(None, None, json!({"width":120,"height":90}), false).unwrap();
    assert!(!state.dirty);
    (app, events)
}

fn rectangle(app: &mut VectorcraftApp, x: f64) -> NodeId {
    let value = app.run("shape.rectangle", json!({"x":x,"y":10,"width":12,"height":15})).unwrap();
    NodeId(value["id"].as_u64().unwrap())
}

fn begin_save(app: &mut VectorcraftApp, events: &RefCell<Vec<AccountIntent>>, path: &str) -> (AccountSaveKey, Vec<u8>) {
    let result = app.run("file.saveAs", json!({})).unwrap();
    assert_eq!(result["pending"], "account-save-destination");
    let Some(AccountIntent::ChooseSave { request_id, .. }) = events.borrow_mut().pop() else { panic!("Save As intent missing") };
    assert!(app.finish_account_dialog(request_id + 1, Ok(Some(path))).is_err());
    app.finish_account_dialog(request_id, Ok(Some(path))).unwrap();
    let Some(AccountIntent::Save(key, bytes)) = events.borrow_mut().pop() else { panic!("Storage write missing") };
    (key, bytes)
}

#[test]
fn closing_the_account_tab_requests_desktop_review_and_keeps_the_drawing() {
    let (mut app, events) = editor();
    let shape = rectangle(&mut app, 10.0);
    crate::doc_windows::close_window(&mut app, (0, 1)).unwrap();
    assert!(matches!(&events.borrow()[..], [AccountIntent::Close]));
    assert!(app.account_project_state().unwrap().dirty);
    assert!(app.session.active().unwrap().doc.node(shape).is_some());
}

#[test]
fn hosted_save_adopts_the_exact_receipt_and_leaves_later_edits_dirty() {
    let (mut app, events) = editor();
    let first = rectangle(&mut app, 10.0);
    let path = "Projects/A/Drawing.vectorcraft";
    let (key, bytes) = begin_save(&mut app, &events, path);
    assert!(app.account_project_state().unwrap().path.is_none());
    let second = rectangle(&mut app, 40.0);
    let saved = vectorcraft_format::load(&bytes).unwrap();
    assert!(saved.node(first).is_some() && saved.node(second).is_none());
    let other = AccountSaveKey { path: "Projects/B/Drawing.vectorcraft".into(), ..key.clone() };
    assert!(app.finish_account_save(&other, Ok(()), false).is_err());
    assert!(app.finish_account_save(&key, Ok(()), false).unwrap());
    assert!(app.finish_account_save(&key, Ok(()), false).is_err());
    let state = app.account_project_state().unwrap();
    assert_eq!(state.path.as_deref(), Some(path));
    assert!(state.dirty && state.revision > key.revision);
    assert!(app.session.active().unwrap().doc.node(second).is_some());
    app.run("edit.undo", json!({})).unwrap();
    assert!(!app.account_project_state().unwrap().dirty);
}

#[test]
fn hosted_destination_cancel_conflict_and_uncertainty_preserve_the_binding() {
    let (mut app, events) = editor();
    let own = "Projects/Original.vectorcraft";
    let (key, _) = begin_save(&mut app, &events, own);
    app.finish_account_save(&key, Ok(()), false).unwrap();
    rectangle(&mut app, 10.0);
    app.run("file.saveAs", json!({})).unwrap();
    let Some(AccountIntent::ChooseSave { request_id, .. }) = events.borrow_mut().pop() else { panic!("Save As intent missing") };
    app.finish_account_dialog(request_id, Ok(None)).unwrap();
    assert!(events.borrow().is_empty());
    let (other, _) = begin_save(&mut app, &events, "Projects/Other.vectorcraft");
    assert!(!app.finish_account_save(&other, Err("the destination changed"), false).unwrap());
    assert_eq!(app.account_project_state().unwrap().path.as_deref(), Some(own));
    app.run("file.save", json!({})).unwrap();
    let Some(AccountIntent::Save(key, _)) = events.borrow_mut().pop() else { panic!("ordinary Save intent missing") };
    assert_eq!(key.path, own);
    assert!(!app.finish_account_save(&key, Err("lost response"), true).unwrap());
    assert!(app.run("file.save", json!({})).is_err());
    let state = app.account_project_state().unwrap();
    assert!(state.dirty && state.operation_pending && state.capturable);
    assert!(app.capture_account_recovery(state.document_id, state.revision).is_ok());
    assert!(app.finish_account_save(&key, Err("retry"), false).is_err());
}

#[test]
fn hosted_native_recovery_and_scoped_layer_renaming_share_editor_commands() {
    let (mut app, _) = editor();
    let object = rectangle(&mut app, 10.0);
    let state = app.account_project_state().unwrap();
    let inspect = app.execute_account_operation(state.document_id, None, "document.inspect", json!({})).unwrap();
    let layer = inspect["layers"][0]["id"].as_str().unwrap();
    let args = json!({"layerId":layer,"name":"Ink"});
    assert!(app.execute_account_operation(state.document_id + 1, None, "layer.rename", args.clone()).is_err());
    assert!(app.execute_account_operation(state.document_id, Some("Wrong.vectorcraft"), "layer.rename", args.clone()).is_err());
    assert!(app.execute_account_operation(state.document_id, None, "file.save", json!({})).is_err());
    app.ime_marked = Some("preview".into());
    assert!(app.execute_account_operation(state.document_id, None, "layer.rename", args.clone()).is_err());
    assert!(app.capture_account_recovery(state.document_id, state.revision).is_err());
    app.ime_marked = None;
    app.execute_account_operation(state.document_id, None, "layer.rename", args).unwrap();
    let renamed = app.account_project_state().unwrap();
    assert!(app.capture_account_recovery(state.document_id, state.revision).is_err());
    let bytes = app.capture_account_recovery(renamed.document_id, renamed.revision).unwrap();
    let mut other = VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services { account_dispatch: Some(Box::new(|_| Ok(()))), ..Default::default() },
    );
    assert!(other.start_account_document(Some("Art.vectorcraft"), Some(b"bad bytes"), json!({}), false).is_err());
    assert!(other.session.documents().is_empty());
    let recovered = other.start_account_document(None, Some(&bytes), json!({}), true).unwrap();
    assert!(recovered.dirty && recovered.path.is_none());
    let document = &other.session.active().unwrap().doc;
    assert!(document.node(object).is_some());
    assert_eq!(document.layers[0].name.as_deref(), Some("Ink"));
    app.run("edit.undo", json!({})).unwrap();
    assert_ne!(app.session.active().unwrap().doc.layers[0].name.as_deref(), Some("Ink"));
}

#[test]
fn hosted_native_drawing_round_trips_and_svg_copy_preserves_binding() {
    let (mut app, events) = editor();
    let shape = rectangle(&mut app, 10.0);
    app.run("path.moveAnchor", json!({"id":shape.0,"anchor":0,"x":4,"y":5})).unwrap();
    app.run("paint.setFill", json!({"ids":[shape.0],"color":"#1428aa"})).unwrap();
    let text = app.run("text.create", json!({"x":20,"y":24,"text":"Native text","size":16})).unwrap();
    let text = NodeId(text["id"].as_u64().unwrap());
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 40, 170, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let data = vectorcraft_format::base64_encode(png.get_ref());
    let placed = app.run("file.place", json!({"name":"sample.png","dataBase64":data,"link":false,"at":[45,50]})).unwrap();
    let image = NodeId(placed["ids"][0].as_u64().unwrap());
    let path = "Projects/Native.vectorcraft";
    let (key, bytes) = begin_save(&mut app, &events, path);
    assert!(app.finish_account_save(&key, Ok(()), false).unwrap());

    let mut reopened = VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services { account_dispatch: Some(Box::new(|_| Ok(()))), ..Default::default() },
    );
    let state = reopened.start_account_document(Some(path), Some(&bytes), json!({}), false).unwrap();
    assert!(!state.dirty);
    let source = &app.session.active().unwrap().doc;
    let restored = &reopened.session.active().unwrap().doc;
    for id in [shape, text, image] {
        assert_eq!(serde_json::to_value(source.node(id).unwrap()).unwrap(), serde_json::to_value(restored.node(id).unwrap()).unwrap());
    }
    assert_eq!(source.images.keys().collect::<Vec<_>>(), restored.images.keys().collect::<Vec<_>>());
    assert_eq!(restored.images.len(), 1);

    let downloads = Rc::new(RefCell::new(Vec::new()));
    let capture = downloads.clone();
    app.services.download = Some(Box::new(move |name, bytes| {
        capture.borrow_mut().push((name.to_string(), bytes.to_vec()));
        Ok(())
    }));
    app.run("file.saveCopy", json!({"path":"Native.svg","format":"svg","options":{"precision":3}})).unwrap();
    let downloads = downloads.borrow();
    assert_eq!(downloads.len(), 1);
    assert_eq!(downloads[0].0, "Native.svg");
    assert!(std::str::from_utf8(&downloads[0].1).unwrap().contains("<svg"));
    assert_eq!(app.account_project_state().unwrap().path.as_deref(), Some(path));
    assert!(events.borrow().is_empty());
}

fn svg_editor() -> VectorcraftApp {
    VectorcraftApp::new(
        vectorcraft_engine::Session::new(),
        crate::Services {
            account_dispatch: Some(Box::new(|_| panic!("an SVG copy cannot adopt a native save binding"))),
            download: Some(Box::new(|_, _| panic!("the account host alone owns the output"))),
            ..Default::default()
        },
    )
}

// Synthetic flag and marker, made from plain editable rectangles for this test.
const FLAG: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="100" viewBox="0 0 160 100">"#,
    r##"<rect x="0" y="0" width="40" height="100" fill="#df273f"/>"##,
    r##"<rect x="40" y="0" width="120" height="32" fill="#2865da"/>"##,
    r##"<rect x="40" y="32" width="120" height="68" fill="#21c262"/>"##,
    r##"<rect x="12" y="12" width="12" height="12" fill="#ffe941"/></svg>"##
);

fn flag_pixels(doc: &vectorcraft_doc::Document) -> Vec<u8> {
    let img = vectorcraft_render::Renderer::new().render_region(doc, doc.artboards[0].rect, 1.0, false);
    assert_eq!((img.width, img.height), (160, 100));
    img.to_straight()
}

fn block_svg(app: &mut VectorcraftApp, id: u64, path: Option<&str>, args: Value) {
    let before = app.account_project_state();
    assert!(app.capture_account_svg(id, path, &args).is_err());
    assert!(app.execute_account_operation(id, path, "artwork.flip_horizontal", args).is_err());
    assert_eq!(app.account_project_state(), before);
}

#[test]
fn hosted_svg_whole_artwork_flip_exports_real_pixels_and_undo_restores_the_import() {
    let mut app = svg_editor();
    let opened = app.start_account_svg("Private name.svg", FLAG.as_bytes()).unwrap();
    assert!(opened.dirty && opened.path.is_none());
    let id = opened.document_id;
    let doc = &app.session.active().unwrap().doc;
    let original = flag_pixels(doc);
    assert_eq!(&original[0..4], &[223, 39, 63, 255]);
    assert_eq!(&original[(16 * 160 + 16) * 4..][..4], &[255, 233, 65, 255]);
    let one = doc.layers[0].children().unwrap()[0].id.0;
    app.run("select.set", json!({"ids":[one]})).unwrap();
    let start = app.account_project_state().unwrap();
    let args = json!({"revision":start.revision.to_string()});
    let flipped = app.execute_account_operation(id, None, "artwork.flip_horizontal", args.clone()).unwrap();
    let actual = app.account_project_state().unwrap();
    assert_ne!(actual.revision, start.revision);
    assert_eq!(flipped, json!({"revision":actual.revision.to_string(),"width":160,"height":100,"objects":4}));
    block_svg(&mut app, id, None, args);
    let (summary, bytes) = app.capture_account_svg(id, None, &json!({"revision":actual.revision.to_string()})).unwrap();
    assert_eq!(flipped, summary);
    assert_eq!(app.account_project_state().unwrap(), actual);
    assert!(actual.path.is_none() && actual.dirty);
    let svg = std::str::from_utf8(&bytes).unwrap();
    assert!(!svg.contains("Private name") && !svg.contains("<metadata") && !svg.contains("<image"));
    let reopened = vectorcraft_svg::import(svg).unwrap();
    assert_eq!(reopened.artboards.len(), 1);
    let rendered = flag_pixels(&reopened);
    assert_eq!(rendered, flag_pixels(&app.session.active().unwrap().doc));
    assert_ne!(rendered, original);
    for (row, source) in rendered.chunks_exact(160 * 4).zip(original.chunks_exact(160 * 4)) {
        assert!(row.chunks_exact(4).eq(source.chunks_exact(4).rev()));
    }
    let recovery = app.capture_account_recovery(id, actual.revision).unwrap();
    assert_eq!(flag_pixels(&vectorcraft_format::load(&recovery).unwrap()), rendered);
    app.run("edit.undo", json!({})).unwrap();
    assert_eq!(flag_pixels(&app.session.active().unwrap().doc), original);
}

#[test]
fn hosted_svg_reflects_about_the_artboard_including_empty_margins() {
    let mut app = svg_editor();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="100" viewBox="0 0 160 100"><rect x="1" y="2" width="8" height="5" fill="#ff0000"/></svg>"##;
    let state = app.start_account_svg("Edge.svg", svg.as_bytes()).unwrap();
    let args = json!({"revision":state.revision.to_string()});
    app.execute_account_operation(state.document_id, None, "artwork.flip_horizontal", args).unwrap();
    let pixels = flag_pixels(&app.session.active().unwrap().doc);
    assert_eq!(pixels[(3 * 160 + 2) * 4 + 3], 0);
    assert_eq!(pixels[(3 * 160 + 157) * 4 + 3], 255);
}

#[test]
fn hosted_svg_rejects_unapproved_document_input_and_changes() {
    let mut app = svg_editor();
    let state = app.start_account_svg("Flag.svg", FLAG.as_bytes()).unwrap();
    let id = state.document_id;
    let r = state.revision.to_string();
    let args = json!({"revision":r});
    assert!(app.start_account_svg("Again.svg", FLAG.as_bytes()).is_err());
    block_svg(&mut app, id + 1, None, args.clone());
    block_svg(&mut app, id, Some("Something.vectorcraft"), args.clone());
    for invalid in [
        json!(null),
        json!({}),
        json!({"revision":state.revision}),
        json!({"revision":format!("0{r}")}),
        json!({"revision":r,"path":"Elsewhere.svg"}),
    ] {
        block_svg(&mut app, id, None, invalid);
    }
    assert!(app.execute_account_operation(id, None, "object.transform", args.clone()).is_err());
    app.ime_marked = Some("draft".into());
    block_svg(&mut app, id, None, args.clone());
    assert_eq!(app.ime_marked.as_deref(), Some("draft"));
    app.ime_marked = None;
    app.account_input_pending(true);
    block_svg(&mut app, id, None, args.clone());
    app.account_input_pending(false);
    app.capture_account_svg(id, None, &args).unwrap();
    let manual = rectangle(&mut app, 68.);
    let changed = app.account_project_state().unwrap();
    block_svg(&mut app, id, None, json!({"revision":changed.revision.to_string()}));
    assert!(app.session.active().unwrap().doc.node(manual).is_some());
    let (mut native, _) = editor();
    let state = native.account_project_state().unwrap();
    block_svg(&mut native, state.document_id, None, json!({"revision":state.revision.to_string()}));
}

#[test]
fn hosted_svg_validates_the_complete_bounded_wire_before_import() {
    let mut app = svg_editor();
    for name in ["A.vectorcraft", "sub/A.svg", "Folder\\A.svg", "\n.svg"] {
        assert!(app.start_account_svg(name, FLAG.as_bytes()).is_err());
    }
    let drawings = |w: u32, h: u32, count: usize| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{}</svg>"#,
            r##"<rect x="0" y="0" width="1" height="1" fill="#FFaA22"/>"##.repeat(count)
        )
    };
    for svg in [
        drawings(160, 100, 0),
        drawings(160, 100, 129),
        drawings(4097, 1, 1),
        drawings(2049, 2048, 1),
        drawings(1, 0, 1),
        FLAG.replace("0 0 160 100", "0 0 80 50"),
        FLAG.replace("df273f", "abc"),
        FLAG.replace("df273f", "gggggg"),
        FLAG.replace("x=\"40\"", "x=\"41\""),
        FLAG.replace("x=\"40\"", "x=\"-1\""),
        FLAG.replace("x=\"40\"", "x=\"4.0\""),
        FLAG.replace("width=\"40\"", "width=\"0\""),
        FLAG.replace("</svg>", "<text>name</text></svg>"),
        FLAG.replace("</svg>", "<image/></svg>"),
        FLAG.replace("<rect ", "<rect opacity=\"0.2\" "),
        FLAG.repeat(2),
        " ".repeat(MAX_ACCOUNT_SVG_BYTES + 1),
    ] {
        assert!(app.start_account_svg("Rejected.svg", svg.as_bytes()).is_err());
        assert!(app.session.documents().is_empty());
    }
    assert!(app.start_account_svg("Limit.SVG", drawings(4096, 1024, 128).as_bytes()).unwrap().dirty);
}
