//! RouteCraft 試作版（検証用）。
//!
//! 確かめること：
//! - 部材の作成と文書内データの更新が、1回の実行（1回のUndo）にまとまるか
//! - 断面切替（簡略⇄実断面）が、留め切りの形と部材名を保ったまま行えるか
//! - 1つでも失敗したら、その実行の変更がすべて取り消されるか
//! - 保存して開き直した後も、文書内データとフィーチャーの対応が保たれるか
//!
//! - STLから断面スケッチを作れるか（利用者が選んだフォルダを、その回だけ読む）
//!
//! 部材表、トリムの付け替えは試作の対象外。

wit_bindgen::generate!({ path: "wit", world: "routecraft" });

mod stl;

use craft::plugin::{commands, files, folders};
use craft::plugin::types::{CommandFailure, Datum, FieldFailure, PluginError, Value as Cell};
use craft::plugin::ui::{
    self, ButtonSpec, Column, Declarations, DockZone, Field, FieldKind, FormSpec, Layout, Node, PanelSpec, SelectionMode, TableSpec, UiEvent, Widget,
};
use serde_json::{json, Map, Value};

const PANEL: &str = "routecraft";
const SCHEMA: u64 = 1;

struct Plugin;

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let params: Value = serde_json::from_str(&params).map_err(|e| invalid("params", e))?;
        let reply = match entry.as_str() {
            "refresh" => refresh()?,
            "register-section" => register_section(&params)?,
            "import-section" => import_section(&params)?,
            "import-mesh" => import_mesh(&params)?,
            "create-member" => create_member(&params)?,
            "to-simplified" => switch(&params, "simplified")?,
            "to-detailed" => switch(&params, "detailed")?,
            _ => return Err(invalid("entry", format!("no entry `{entry}`"))),
        };
        Ok(reply.to_string())
    }
}

// ---------------------------------------------------------------- 文書内データ

/// 文書内データを読む。新しい版のRouteCraftが書いたデータは読むだけにする。
fn load() -> Result<(Value, bool), PluginError> {
    let reply = run("storage.get", json!({}))?;
    let read_only = reply["read_only"].as_bool().unwrap_or(false);
    let mut doc = reply["document"].clone();
    if !doc.is_object() {
        doc = json!({
            "schema": SCHEMA,
            "sections": {},
            "groups": {},
            "next_ids": {"section": 1, "group": 1}
        });
    }
    Ok((doc, read_only))
}

fn save(doc: &Value, read_only: bool) -> Result<(), PluginError> {
    if read_only {
        return Err(PluginError::Unsupported(
            "この文書のRouteCraftデータは新しい版で保存されています。この版では読むだけです".into(),
        ));
    }
    run("storage.set", json!({ "document": doc }))?;
    Ok(())
}

fn next_id(doc: &mut Value, kind: &str, prefix: &str) -> String {
    let n = doc["next_ids"][kind].as_u64().unwrap_or(1);
    doc["next_ids"][kind] = json!(n + 1);
    format!("{prefix}{n}")
}

// ---------------------------------------------------------------- 照合

/// 部材グループの状態。`ok` 以外は断面切替の対象にできない。
fn reconcile(doc: &Value) -> Result<Map<String, Value>, PluginError> {
    let design = run("document.inspect", json!({"timeline": "summary", "bodies": false, "measure": false}))?;
    let features: Vec<Value> = design["timeline"].as_array().cloned().unwrap_or_default();
    let mut out = Map::new();
    let groups = doc["groups"].as_object().cloned().unwrap_or_default();
    for (gid, g) in groups {
        let fid = g["feature"].as_u64().unwrap_or(u64::MAX);
        let found = features.iter().find(|f| f["id"].as_u64() == Some(fid));
        let status = match found {
            None => "参照切れ".to_string(),
            Some(f) if !matches!(f["type"].as_str(), Some("FrameMemberFeature" | "frame_member")) => "参照切れ".to_string(),
            Some(f) if f["error"].as_str().map_or(false, |e| !e.is_empty()) || f["error"].is_object() => {
                "形状エラー".to_string()
            }
            Some(_) => {
                let info = run("timeline.inspect", json!({ "feature": fid }))?;
                let def = &info["definition"];
                let expected = section_sketch(doc, &g)?;
                if def["profile"]["sketch"].as_u64() != Some(expected) {
                    "状態不一致".to_string()
                } else if def["lines"] != g["lines"] {
                    "経路変更".to_string()
                } else {
                    "正常".to_string()
                }
            }
        };
        out.insert(gid, json!(status));
    }
    Ok(out)
}

/// グループの今の表現（簡略・実断面）で使う断面スケッチのフィーチャー番号。
fn section_sketch(doc: &Value, g: &Value) -> Result<u64, PluginError> {
    let sid = g["section"].as_str().unwrap_or_default();
    let rep = g["representation"].as_str().unwrap_or("simplified");
    doc["sections"][sid][rep]["sketch"]
        .as_u64()
        .ok_or_else(|| invalid("section", format!("断面 `{sid}` に {rep} のスケッチがありません")))
}

// ---------------------------------------------------------------- 操作

fn refresh() -> Result<Value, PluginError> {
    let (doc, read_only) = load()?;
    let states = reconcile(&doc)?;
    show(&doc, &states, if read_only { "読むだけ（新しい版のデータ）" } else { "照合しました" })?;
    Ok(json!({ "groups": states }))
}

fn register_section(p: &Value) -> Result<Value, PluginError> {
    let name = text(p, "name")?;
    let simple = sketch_id(&text(p, "simplified_sketch")?)?;
    let detail = sketch_id(&text(p, "detailed_sketch")?)?;
    let (mut doc, ro) = load()?;
    if doc["sections"].as_object().map_or(false, |s| s.values().any(|v| v["name"] == json!(name))) {
        return Err(invalid("name", format!("断面 `{name}` は登録済みです")));
    }
    let id = next_id(&mut doc, "section", "s");
    doc["sections"][&id] = json!({
        "name": name,
        "simplified": {"sketch": simple},
        "detailed": {"sketch": detail}
    });
    save(&doc, ro)?;
    let states = reconcile(&doc)?;
    show(&doc, &states, &format!("断面 {name} を登録しました"))?;
    Ok(json!({ "section": id }))
}

/// STLを読み、実断面スケッチと簡略断面（外形の四角形）スケッチを作って断面として登録する。
/// `folder` を選んだときはそのフォルダを、空のときはインストール時に承認した断面ライブラリを読む。
fn import_section(p: &Value) -> Result<Value, PluginError> {
    let name = text(p, "name")?;
    let file = text(p, "file")?;
    if file.contains("..") || file.starts_with('/') || file.starts_with('\\') || file.contains(':') {
        return Err(invalid("file", "フォルダからの相対パスで指定してください"));
    }
    let from_folder = p["folder"].as_str().map_or(false, |f| !f.trim().is_empty());
    let bytes = if from_folder { read_folder("folder", &file)? } else { files::read_file("section-library", &file)? };
    let sec = stl::parse(&bytes).map_err(|e| PluginError::Unsupported(format!("{file}: {e}")))?;
    let source = json!({
        "file": file.rsplit(['/', '\\']).next().unwrap_or(&file),
        "fnv64": stl::fnv64(&bytes),
        "format": sec.format
    });
    register_imported(&name, &sec, source, None)
}

/// 標準の「メッシュの挿入」で文書に入れたSTL（メッシュボディ）から断面を取り込む。
/// 既定では、取り込みと同じ実行の中でそのメッシュのフィーチャーを削除する（Undo 1回で全部戻る）。
fn import_mesh(p: &Value) -> Result<Value, PluginError> {
    let name = text(p, "name")?;
    let picks = p["mesh"].as_array().cloned().unwrap_or_default();
    let body = match picks.as_slice() {
        [one] if one["type"] == json!("body") => one["name"].as_str().unwrap_or_default().to_string(),
        _ => return Err(invalid("mesh", "取り込むメッシュ（ボディ）を1つ選んでください")),
    };
    if body.is_empty() {
        return Err(invalid("mesh", "ボディの名前がありません"));
    }
    let mesh = run("model.mesh", json!({ "body": body }))?;
    let pos: Vec<[f64; 3]> = mesh["positions"]
        .as_array()
        .map(|a| a.iter().map(|v| [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0), v[2].as_f64().unwrap_or(0.0)]).collect())
        .unwrap_or_default();
    let mut tris = Vec::new();
    for t in mesh["triangles"].as_array().cloned().unwrap_or_default() {
        let idx: Vec<usize> = t.as_array().map(|i| i.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default();
        if idx.len() != 3 || idx.iter().any(|&i| i >= pos.len()) {
            return Err(failed("model.mesh", "三角形の番号が頂点の範囲を超えています"));
        }
        tris.push([pos[idx[0]], pos[idx[1]], pos[idx[2]]]);
    }
    let sec = stl::analyze(tris, "mesh").map_err(|e| PluginError::Unsupported(format!("{body}: {e}")))?;
    let source = json!({
        "mesh": body,
        "fnv64": stl::fnv64(mesh["positions"].to_string().as_bytes()),
        "format": "mesh"
    });
    // 削除するのは、このボディを作ったフィーチャーがメッシュの挿入（MeshFeature）のときだけ。
    let mut remove = None;
    if !p["keep_mesh"].as_bool().unwrap_or(false) {
        let made = run("model.body_features", json!({ "body": body }))?;
        if let Some(fid) = made["bodies"][0]["features"][0]["id"].as_u64() {
            let design = run("document.inspect", json!({"timeline": "summary", "bodies": false, "measure": false}))?;
            let is_mesh = design["timeline"]
                .as_array()
                .map_or(false, |t| t.iter().any(|f| f["id"].as_u64() == Some(fid) && f["type"] == json!("MeshFeature")));
            if is_mesh {
                remove = Some(fid);
            }
        }
    }
    register_imported(&name, &sec, source, remove)
}

/// 取り出した断面から、実断面スケッチと簡略断面スケッチを作って断面として登録する。
fn register_imported(name: &str, sec: &stl::Section, source: Value, remove_feature: Option<u64>) -> Result<Value, PluginError> {
    let (mut doc, ro) = load()?;
    if doc["sections"].as_object().map_or(false, |s| s.values().any(|v| v["name"] == json!(name))) {
        return Err(invalid("name", format!("断面 `{name}` は登録済みです")));
    }
    let detailed_name = format!("RC-{name}-D");
    let simplified_name = format!("RC-{name}-S");
    let design = run("document.inspect", json!({"timeline": "summary", "bodies": false, "measure": false}))?;
    let taken = |n: &str| design["timeline"].as_array().map_or(false, |t| t.iter().any(|f| f["name"] == json!(n)));
    if taken(&detailed_name) || taken(&simplified_name) {
        return Err(invalid("name", format!("スケッチ `{detailed_name}` か `{simplified_name}` が既にあります")));
    }

    let detailed = run("sketch.create", json!({"plane": "XY", "name": detailed_name}))?["sketch"]
        .as_u64()
        .ok_or_else(|| failed("sketch.create", "スケッチ番号が返りませんでした"))?;
    for lp in &sec.loops {
        run("sketch.line", json!({"points": lp, "closed": true, "connect": false}))?;
    }
    run("sketch.finish", json!({}))?;
    let (hw, hh) = (sec.width / 2.0, sec.height / 2.0);
    let simplified = run("sketch.create", json!({"plane": "XY", "name": simplified_name}))?["sketch"]
        .as_u64()
        .ok_or_else(|| failed("sketch.create", "スケッチ番号が返りませんでした"))?;
    run("sketch.rectangle.two_point", json!({"p0": [-hw, -hh], "p1": [hw, hh]}))?;
    run("sketch.finish", json!({}))?;

    let id = next_id(&mut doc, "section", "s");
    doc["sections"][&id] = json!({
        "name": name,
        "simplified": {"sketch": simplified},
        "detailed": {"sketch": detailed},
        "source": source,
        "size": [r2(sec.width), r2(sec.height)],
        "offset": sec.offset,
        "axis": sec.axis,
        "area": {"loops": r4(sec.area_loops), "volume_over_length": r4(sec.area_volume), "note": "近似形状（折れ線）の値"},
        "loops": sec.loops
    });
    if let Some(fid) = remove_feature {
        run("timeline.delete", json!({ "feature": fid }))?;
    }
    save(&doc, ro)?;
    let states = reconcile(&doc)?;
    let moved = if sec.offset == [0.0, 0.0] { String::new() } else { format!("、原点へ {:+.2}, {:+.2} mm 移動", sec.offset[0], sec.offset[1]) };
    show(&doc, &states, &format!("断面 {name} を取り込みました（輪郭{}本、{:.2} mm²{moved}）", sec.loops.len(), sec.area_loops))?;
    Ok(json!({
        "section": id,
        "loops": sec.loops.len(),
        "vertices": [sec.vertices_before, sec.vertices_after],
        "triangles": sec.triangles,
        "format": sec.format,
        "axis": sec.axis,
        "length": r4(sec.length),
        "size": [r2(sec.width), r2(sec.height)],
        "offset": sec.offset,
        "area": r4(sec.area_loops),
        "area_volume": r4(sec.area_volume),
        "sketches": {"detailed": detailed, "simplified": simplified},
        "removed_mesh": remove_feature.is_some()
    }))
}

/// 利用者がその回だけ許可したフォルダから、ファイルを1 MiBずつ読む。
fn read_folder(grant: &str, path: &str) -> Result<Vec<u8>, PluginError> {
    let resolved = folders::resolve(grant, path)?.ok_or_else(|| invalid("file", format!("`{path}` が見つかりません")))?;
    let size = folders::size(grant, &resolved)?.ok_or_else(|| invalid("file", format!("`{path}` はファイルではありません")))?;
    if size > 64 * 1024 * 1024 {
        return Err(invalid("file", "64 MiBを超えるSTLは取り込めません"));
    }
    let mut out = Vec::with_capacity(size as usize);
    while (out.len() as u64) < size {
        let chunk = folders::read(grant, &resolved, out.len() as u64, 1 << 20)?;
        if chunk.is_empty() {
            break;
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
fn r4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn create_member(p: &Value) -> Result<Value, PluginError> {
    let (mut doc, ro) = load()?;
    let section = find_section(&doc, &text(p, "section")?)?;
    let path = text(p, "path_sketch")?;
    let lines: Vec<String> =
        text(p, "lines")?.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if lines.is_empty() {
        return Err(invalid("lines", "経路の線を1本以上指定してください（例: w1,w2）"));
    }
    let corner = p["corner"].as_str().unwrap_or("none");
    if !matches!(corner, "none" | "mitre") {
        return Err(invalid("corner", "none か mitre を指定してください"));
    }
    let rep = p["representation"].as_str().unwrap_or("simplified");
    if !matches!(rep, "simplified" | "detailed") {
        return Err(invalid("representation", "simplified か detailed を指定してください"));
    }
    let profile = doc["sections"][&section][rep]["sketch"].as_u64().ok_or_else(|| invalid("section", "断面スケッチが未登録です"))?;
    let gid = next_id(&mut doc, "group", "g");
    let body_name = doc["sections"][&section]["name"].as_str().unwrap_or("RouteCraft").to_string();
    let feature_name = format!("RC-{gid}");
    let made = run(
        "frame.member",
        json!({
            "sketch": path,
            "lines": lines,
            "profile_sketch": profile,
            "corner": corner,
            "name": feature_name,
            "body_name": body_name
        }),
    )?;
    let fid = made["feature"].as_u64().ok_or_else(|| failed("frame.member", "フィーチャー番号が返りませんでした"))?;
    if let Some(e) = made["error"].as_str() {
        return Err(failed("frame.member", e));
    }
    doc["groups"][&gid] = json!({
        "feature": fid,
        "feature_name": feature_name,
        "path_sketch": path,
        "lines": lines,
        "corner": corner,
        "section": section,
        "representation": rep,
        "bodies": made["created_bodies"].clone()
    });
    save(&doc, ro)?;
    let states = reconcile(&doc)?;
    show(&doc, &states, &format!("{feature_name} を作成しました"))?;
    Ok(json!({ "group": gid, "feature": fid, "bodies": made["created_bodies"].clone() }))
}

/// 断面切替。`row` に選択したグループ（カンマ区切り）、なければ文書全体。
/// 1つでも切り替えられないグループがあれば、何も変えずに中止する。
fn switch(p: &Value, target: &str) -> Result<Value, PluginError> {
    let (mut doc, ro) = load()?;
    let states = reconcile(&doc)?;
    let all: Vec<String> = doc["groups"].as_object().map(|g| g.keys().cloned().collect()).unwrap_or_default();
    let chosen: Vec<String> = match p["row"].as_str().filter(|r| !r.is_empty()) {
        Some(rows) => rows.split(',').map(|s| s.trim().to_string()).collect(),
        None => all.clone(),
    };
    if chosen.is_empty() {
        return Err(invalid("row", "切り替える部材がありません"));
    }
    for gid in &chosen {
        match states.get(gid).and_then(Value::as_str) {
            None => return Err(invalid("row", format!("部材グループ `{gid}` はありません"))),
            Some("正常") => {}
            Some(s) => return Err(PluginError::Unsupported(format!("{gid} が「{s}」のため断面切替を中止しました。何も変更していません"))),
        }
    }
    let mut changed = Vec::new();
    for gid in &chosen {
        let g = doc["groups"][gid].clone();
        if g["representation"].as_str() == Some(target) {
            continue;
        }
        let sid = g["section"].as_str().unwrap_or_default().to_string();
        let sketch = doc["sections"][&sid][target]["sketch"]
            .as_u64()
            .ok_or_else(|| PluginError::Unsupported(format!("断面 `{sid}` の{target}スケッチが未登録のため中止しました")))?;
        let fid = g["feature"].as_u64().unwrap_or_default();
        let r = run("timeline.edit", json!({"feature": fid, "set": {"profile.sketch": sketch}}))?;
        if r["failing"].as_array().map_or(false, |f| !f.is_empty()) {
            return Err(failed("timeline.edit", format!("{gid} の切替で他のフィーチャーが失敗しました: {}", r["failing"])));
        }
        doc["groups"][gid]["representation"] = json!(target);
        changed.push(gid.clone());
    }
    if !changed.is_empty() {
        save(&doc, ro)?;
    }
    let states = reconcile(&doc)?;
    let label = if target == "detailed" { "実断面" } else { "簡略" };
    show(&doc, &states, &format!("{} 件を{label}に切り替えました", changed.len()))?;
    Ok(json!({ "changed": changed, "target": target }))
}

// ---------------------------------------------------------------- パネル

fn show(doc: &Value, states: &Map<String, Value>, message: &str) -> Result<(), PluginError> {
    let mut cells = vec![Datum { path: "/info/status".into(), value: Cell::Text(message.into()) }];
    if let Some(groups) = doc["groups"].as_object() {
        for (row, (gid, g)) in groups.iter().enumerate() {
            let sid = g["section"].as_str().unwrap_or_default();
            let cell = |key: &str, v: String| Datum { path: format!("/groups/{row}/{key}"), value: Cell::Text(v) };
            let rep = if g["representation"] == json!("detailed") { "実断面" } else { "簡略" };
            let corner = if g["corner"] == json!("mitre") { "留め切り" } else { "突き当て" };
            let lines: Vec<&str> = g["lines"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            cells.push(cell("id", gid.clone()));
            cells.push(cell("feature", g["feature_name"].as_str().unwrap_or_default().into()));
            cells.push(cell("section", doc["sections"][sid]["name"].as_str().unwrap_or(sid).into()));
            cells.push(cell("representation", rep.into()));
            cells.push(cell("joint", corner.into()));
            cells.push(cell("lines", lines.join(",")));
            cells.push(cell("status", states.get(gid).and_then(Value::as_str).unwrap_or("").into()));
        }
    }
    if let Some(sections) = doc["sections"].as_object() {
        for (row, (sid, sec)) in sections.iter().enumerate() {
            let cell = |key: &str, v: String| Datum { path: format!("/sections/{row}/{key}"), value: Cell::Text(v) };
            cells.push(cell("id", sid.clone()));
            cells.push(cell("name", sec["name"].as_str().unwrap_or_default().into()));
            cells.push(cell(
                "size",
                match (sec["size"][0].as_f64(), sec["size"][1].as_f64()) {
                    (Some(w), Some(h)) => format!("{w:.1}×{h:.1}"),
                    _ => "—".into(),
                },
            ));
            cells.push(cell("area", sec["area"]["loops"].as_f64().map_or("—".into(), |a| format!("{a:.2}"))));
            cells.push(cell(
                "offset",
                match (sec["offset"][0].as_f64(), sec["offset"][1].as_f64()) {
                    (Some(x), Some(y)) => format!("{x:+.2}, {y:+.2}"),
                    _ => "—".into(),
                },
            ));
            cells.push(cell("source", sec["source"]["file"].as_str().or(sec["source"]["mesh"].as_str()).unwrap_or("手描き").into()));
        }
    }
    ui::clear_data(PANEL)?;
    ui::set_data(PANEL, &cells)?;
    ui::show_panel(PANEL, true)
}

impl exports::craft::plugin::ui_provider::Guest for Plugin {
    /// plugin.json の runtime.ui と同じ内容を返す。
    fn describe() -> Declarations {
        let button = |label: &str, entry: &str| ButtonSpec { label: label.into(), icon: None, entry: entry.into() };
        let column = |key: &str, label: &str| Column { key: key.into(), label: label.into(), unit: None };
        let table = TableSpec {
            bind: "/groups".into(),
            row_id: "id".into(),
            columns: vec![
                column("feature", "部材"),
                column("section", "断面"),
                column("representation", "表現"),
                column("joint", "接合"),
                column("lines", "経路の線"),
                column("status", "状態"),
            ],
            select: SelectionMode::Multi,
            on_select: None,
            on_edit: None,
        };
        let nodes = vec![
            Node { widget: Widget::Group(vec![1, 2, 3, 4]) },
            Node {
                widget: Widget::Toolbar(vec![
                    button("照合", "refresh"),
                    button("簡略へ", "to-simplified"),
                    button("実断面へ", "to-detailed"),
                ]),
            },
            Node {
                widget: Widget::Form(FormSpec {
                    bind: "/info".into(),
                    fields: vec![Field { key: "status".into(), label: "結果".into(), kind: FieldKind::Text, choices: vec![], on_change: None }],
                }),
            },
            Node { widget: Widget::Table(table) },
            Node {
                widget: Widget::Table(TableSpec {
                    bind: "/sections".into(),
                    row_id: "id".into(),
                    columns: vec![
                        column("name", "断面"),
                        column("size", "外形"),
                        column("area", "断面積(mm²)"),
                        column("offset", "原点への移動"),
                        column("source", "取込元"),
                    ],
                    select: SelectionMode::None,
                    on_select: None,
                    on_edit: None,
                }),
            },
        ];
        let panel = PanelSpec {
            id: PANEL.into(),
            title: "RouteCraft".into(),
            zones: vec![DockZone::Right, DockZone::Bottom],
            layout: Layout { root: 0, nodes },
        };
        Declarations { ui_version: 1, panels: vec![panel], workspaces: vec![] }
    }

    fn on_event(_event: UiEvent) -> Result<(), PluginError> {
        Ok(())
    }
    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

// ---------------------------------------------------------------- 補助

fn run(command: &str, args: Value) -> Result<Value, PluginError> {
    let reply = commands::run(command, &args.to_string())?;
    serde_json::from_str(&reply).map_err(|e| failed(command, e))
}

/// スケッチ名（または番号）からフィーチャー番号を求める。
fn sketch_id(name: &str) -> Result<u64, PluginError> {
    let key = name.parse::<u64>().map(Value::from).unwrap_or_else(|_| json!(name));
    let info = run("timeline.inspect", json!({ "feature": key }))?;
    info["id"].as_u64().ok_or_else(|| invalid("sketch", format!("スケッチ `{name}` が見つかりません")))
}

fn find_section(doc: &Value, key: &str) -> Result<String, PluginError> {
    let sections = doc["sections"].as_object().cloned().unwrap_or_default();
    if sections.contains_key(key) {
        return Ok(key.to_string());
    }
    sections
        .iter()
        .find(|(_, s)| s["name"] == json!(key))
        .map(|(id, _)| id.clone())
        .ok_or_else(|| invalid("section", format!("断面 `{key}` は登録されていません")))
}

fn text(p: &Value, key: &str) -> Result<String, PluginError> {
    p[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| invalid(key, "入力してください"))
}

fn invalid(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
}

fn failed(command: &str, reason: impl ToString) -> PluginError {
    PluginError::CommandFailed(CommandFailure { command: command.into(), reason: reason.to_string() })
}

export!(Plugin);
