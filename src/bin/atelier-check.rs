//! Offline production-workshop diagnostic. Accepts marked synthetic profiles only.
//! Usage: atelier-check <fixture-directory> <report.json>
#![allow(dead_code)]

#[path = "../addon.rs"]
mod addon;
#[path = "../atelier_style.rs"]
mod atelier_style;
#[path = "../market.rs"]
mod market;
#[path = "../model.rs"]
mod model;
#[path = "../protocol.rs"]
mod protocol;
#[path = "../ui_theme.rs"]
mod ui_theme;
#[path = "../workshop.rs"]
mod workshop;

use eframe::egui::{self, Color32};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const GOLD: Color32 = Color32::from_rgb(237, 189, 119);
const MUTED: Color32 = Color32::from_rgb(155, 178, 174);

#[derive(Deserialize)]
struct Source {
    snapshot: addon::Snapshot,
}
#[derive(Deserialize)]
struct Sources {
    sources: Vec<Source>,
}

fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.metadata().map_err(|e| e.to_string())?.len() > max {
        return Err("Fixture too large".into());
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("Fixture grew beyond its limit".into());
    }
    Ok(bytes)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn frame(
    ctx: &egui::Context,
    work: &mut workshop::Workshop,
    data: &mut model::AppData,
    snapshots: &[addon::Snapshot],
    frame_index: usize,
) -> Value {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1366., 620.),
        )),
        time: Some(frame_index as f64 / 60.),
        ..Default::default()
    };
    let started = Instant::now();
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let size = ui.available_size();
            let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let left = egui::Rect::from_min_size(area.min, egui::vec2(180., size.y));
            let right =
                egui::Rect::from_min_max(egui::pos2(left.right() + 16., area.top()), area.max);
            atelier_style::workspace(ui, area, left);
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(left)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(left.intersect(ui.clip_rect()));
                    work.navigation(ui);
                },
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(right)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(right.intersect(ui.clip_rect()));
                    atelier_style::apply_spacing(ui);
                    let _ = work.ui(ui, data, snapshots);
                },
            );
        });
    });
    let layout_ms = started.elapsed().as_secs_f64() * 1000.;
    let shapes = output.shapes.len();
    let tessellated = ctx.tessellate(output.shapes, output.pixels_per_point);
    let vertices: usize = tessellated
        .iter()
        .map(|primitive| match &primitive.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
            egui::epaint::Primitive::Callback(_) => 0,
        })
        .sum();
    json!({"layout_ms":layout_ms, "shapes":shapes, "vertices":vertices,
           "layout_and_tessellation_ms":started.elapsed().as_secs_f64()*1000.})
}

fn check(results: &mut Vec<Value>, name: &str, pass: bool, details: Value) {
    results.push(json!({"name":name,"pass":pass,"details":details}));
}

fn run(fixture: &Path, report_path: &Path) -> Result<bool, String> {
    let fixture = fixture.canonicalize().map_err(|e| e.to_string())?;
    let marker: Value = serde_json::from_slice(&read_bounded(
        &fixture.join("synthetic-profile.json"),
        4096,
    )?)
    .map_err(|e| e.to_string())?;
    if marker["synthetic_only"] != true || marker["fixture_schema"] != 1 {
        return Err(
            "Refusing an unmarked or unsupported profile; generate QA fixtures first".into(),
        );
    }
    let expected: Value =
        serde_json::from_slice(&read_bounded(&fixture.join("expected.json"), 65536)?)
            .map_err(|e| e.to_string())?;
    let addon_bytes = read_bounded(&fixture.join("addon-local.json"), 40_000_000)?;
    let sources: Sources = serde_json::from_slice(&addon_bytes).map_err(|e| e.to_string())?;
    if sources.sources.len() > 60 {
        return Err("Too many synthetic sources".into());
    }
    for source in &sources.sources {
        let s = &source.snapshot;
        if !s.guid.starts_with("Player-QA-") || !s.realm.starts_with("Royaume QA ") {
            return Err("Refusing a source without synthetic QA identity".into());
        }
        s.validate()?;
    }
    let snapshots: Arc<[addon::Snapshot]> = sources
        .sources
        .into_iter()
        .map(|s| s.snapshot)
        .collect::<Vec<_>>()
        .into();
    let before = read_bounded(&fixture.join("atelier.json"), 2_000_001)?;
    let client_bytes = read_bounded(&fixture.join("client.json"), 6_000_000)?;
    let client: Value = serde_json::from_slice(&client_bytes).map_err(|e| e.to_string())?;
    if client["settings"]["auto_connect"] != false {
        return Err("Fixture auto_connect must be false".into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let isolated = fixture
        .parent()
        .and_then(Path::parent)
        .ok_or("Fixture path has no QA parent")?
        .join("runs")
        .join(format!(
            "{}-{stamp}-{}",
            fixture.file_name().unwrap().to_string_lossy(),
            std::process::id()
        ));
    fs::create_dir_all(&isolated).map_err(|e| e.to_string())?;
    for (name, bytes) in [
        ("atelier.json", &before),
        ("client.json", &client_bytes),
        ("addon-local.json", &addon_bytes),
    ] {
        fs::write(isolated.join(name), bytes).map_err(|e| e.to_string())?;
    }
    // Established before any module is constructed. No audio modules or network requests run here.
    std::env::set_var("TAVERNE_NATIVE_DATA", &isolated);
    std::env::set_var("TAVERNE_NATIVE_RENDER_CHECK", "1");
    let mut data = model::AppData::load(&isolated.join("client.json"))?;
    let mut work = workshop::Workshop::default();
    work.set_snapshots_revision(1);
    work.observe_sources(&snapshots, 1);
    let ctx = egui::Context::default();
    ui_theme::apply(&ctx);
    work.tab = 0;
    let first_frame = frame(&ctx, &mut work, &mut data, &snapshots, 0);
    let initial = work.qa_state();
    let mut frames = Vec::new();
    for index in 1..=100 {
        frames.push(frame(&ctx, &mut work, &mut data, &snapshots, index));
    }
    let after_frames = work.qa_state();
    let mut checks = Vec::new();
    check(
        &mut checks,
        "catalogue_generation_stable_100_frames",
        initial["catalogue_generation"] == after_frames["catalogue_generation"],
        json!({"before":initial["catalogue_generation"],"after":after_frames["catalogue_generation"]}),
    );
    work.set_snapshots_revision(2);
    frame(&ctx, &mut work, &mut data, &snapshots, 101);
    let changed_source = work.qa_state();
    check(
        &mut checks,
        "source_revision_invalidates_catalogue",
        changed_source["catalogue_generation"].as_u64()
            > after_frames["catalogue_generation"].as_u64(),
        json!({"before":after_frames["catalogue_generation"],"after":changed_source["catalogue_generation"]}),
    );
    data.extras
        .put("qa:revision-check".into(), json!({"synthetic":1}))?;
    frame(&ctx, &mut work, &mut data, &snapshots, 102);
    let changed_extra = work.qa_state();
    check(
        &mut checks,
        "extras_revision_invalidates_catalogue",
        changed_extra["catalogue_generation"].as_u64()
            > changed_source["catalogue_generation"].as_u64(),
        json!({"before":changed_source["catalogue_generation"],"after":changed_extra["catalogue_generation"]}),
    );
    data.extras
        .put("qa:revision-check".into(), json!({"synthetic":1}))?;
    frame(&ctx, &mut work, &mut data, &snapshots, 103);
    let identical_extra = work.qa_state();
    check(
        &mut checks,
        "identical_extras_does_not_rebuild_catalogue",
        identical_extra["catalogue_generation"] == changed_extra["catalogue_generation"],
        json!({"before":changed_extra["catalogue_generation"],"after":identical_extra["catalogue_generation"]}),
    );
    if let Some(count) = expected["recipes"].as_u64() {
        check(
            &mut checks,
            "complete_catalogue",
            initial["catalogue_len"] == count,
            json!({"expected":count,"actual":initial["catalogue_len"]}),
        );
    }
    let mut search = Vec::new();
    if expected["normalized_search_elixir_matches"].is_number() {
        for (query, count) in [
            ("elixir", 10_000_u64),
            ("10000", 1_u64),
            ("introuvableqa", 0_u64),
        ] {
            work.qa_search(query);
            frame(&ctx, &mut work, &mut data, &snapshots, 104 + search.len());
            let state = work.qa_state();
            check(
                &mut checks,
                &format!("search_{query}"),
                state["filtered_len"] == count,
                json!({"expected":count,"actual":state["filtered_len"]}),
            );
            search.push(json!({"query":query,"state":state}));
        }
        work.qa_search("");
    }
    for (expected_key, actual_key) in [
        ("plans", "plans_len"),
        ("favorites", "favorites_len"),
        ("stock_known", "stock_known"),
        ("economic_cost_copper", "material_value_known"),
        ("cash_missing_copper", "purchase_value_known"),
    ] {
        if !expected[expected_key].is_null() {
            check(
                &mut checks,
                expected_key,
                expected[expected_key] == initial[actual_key],
                json!({"expected":expected[expected_key],"actual":initial[actual_key]}),
            );
        }
    }
    if expected["must_show_load_error"] == true || expected["must_not_estimate_as_free"] == true {
        check(
            &mut checks,
            "invalid_document_read_only",
            initial["writable"] == false,
            initial.clone(),
        );
    }
    if let Some(required) = expected["required_item_456"].as_u64() {
        let need = initial["needs"]
            .as_array()
            .and_then(|v| v.iter().find(|v| v["id"] == 456))
            .cloned()
            .unwrap_or(Value::Null);
        for (name, actual, wanted) in [
            ("required", need["required"].clone(), json!(required)),
            (
                "separate_market_stock",
                need["stock"].clone(),
                expected["selected_market_stock"].clone(),
            ),
            (
                "missing",
                need["missing"].clone(),
                expected["missing_item_456"].clone(),
            ),
        ] {
            check(
                &mut checks,
                name,
                actual == wanted,
                json!({"expected":wanted,"actual":actual}),
            );
        }
    }
    let mut tab_reports = Vec::new();
    // Artisans (tab 3) belongs to CraftPanel and is tested by the parent integration.
    for tab in [0, 1, 2, 4, 5] {
        work.tab = tab;
        let timing = frame(
            &ctx,
            &mut work,
            &mut data,
            &snapshots,
            110 + usize::from(tab),
        );
        tab_reports.push(json!({"tab":tab,"frame":timing,"state":work.qa_state()}));
    }
    let after = read_bounded(&isolated.join("atelier.json"), 2_000_001)?;
    check(
        &mut checks,
        "legacy_file_unchanged_during_read_only_render",
        before == after,
        json!({"before_sha256":digest(&before),"after_sha256":digest(&after)}),
    );
    check(
        &mut checks,
        "source_fixture_unchanged",
        read_bounded(&fixture.join("atelier.json"), 2_000_001)? == before,
        Value::Null,
    );
    check(
        &mut checks,
        "no_market_persistence",
        !isolated.join("market-observations-v1.json").exists(),
        Value::Null,
    );
    let mut layout: Vec<_> = frames
        .iter()
        .filter_map(|f| f["layout_ms"].as_f64())
        .collect();
    layout.sort_by(f64::total_cmp);
    let max_shapes = frames
        .iter()
        .filter_map(|f| f["shapes"].as_u64())
        .max()
        .unwrap_or(0);
    if expected["recipes"] == 10_000 {
        check(
            &mut checks,
            "virtualized_shape_budget",
            max_shapes < 2500,
            json!({"maximum_shapes":max_shapes,"limit":2500}),
        );
    }
    let pass = checks.iter().all(|v| v["pass"] == true);
    let report = json!({"schema":1,"pass":pass,"fixture":fixture,"isolated_profile":isolated,
        "synthetic_only":true,"network":false,"audio":false,"viewport_points":[1366,620],
        "first_frame":first_frame,"repeated_frames":100,"layout_ms":{"median":layout[50],"p95":layout[94],"max":layout[99]},
        "maximum_shapes":max_shapes,"initial":initial,"after_repeated_frames":after_frames,
        "searches":search,"tabs":tab_reports,"checks":checks,
        "limits":"Headless egui layout/tessellation only; not GPU, real HTTP, audio, or OS interaction."});
    if let Some(parent) = report_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        report_path,
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "{}",
        json!({"pass":pass,"report":report_path,"checks":checks.len(),"layout_p95_ms":layout[94],"maximum_shapes":max_shapes})
    );
    Ok(pass)
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() != 2 {
        eprintln!("Usage: atelier-check <synthetic-fixture-directory> <report.json>");
        std::process::exit(2);
    }
    match run(&args[0], &args[1]) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(error) => {
            eprintln!("{}", json!({"pass":false,"error":error}));
            std::process::exit(2);
        }
    }
}
