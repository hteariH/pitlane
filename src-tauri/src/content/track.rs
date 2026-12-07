use std::path::Path;

use super::*;

/// One record per layout. A track with `ui/ui_track.json` has the default layout `""`;
/// every `ui/<layout>/ui_track.json` adds a layout.
pub fn read_track(dir: &Path) -> Vec<TrackRecord> {
    let ui = dir.join("ui");
    let mut layouts: Vec<(String, std::path::PathBuf)> = Vec::new();
    if ui.join("ui_track.json").is_file() {
        layouts.push((String::new(), ui.clone()));
    }
    if let Ok(rd) = std::fs::read_dir(&ui) {
        let mut subs: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("ui_track.json").is_file())
            .collect();
        subs.sort();
        layouts.extend(subs.into_iter().map(|p| (folder_name(&p), p)));
    }
    let id = folder_name(dir);
    if layouts.is_empty() {
        return vec![track_record(dir, &id, String::new(), &ui, None)];
    }
    layouts
        .into_iter()
        .map(|(layout, ui_dir)| {
            let json = std::fs::read(ui_dir.join("ui_track.json"))
                .ok()
                .and_then(|b| lenient_json::parse(&b));
            track_record(dir, &id, layout, &ui_dir, json)
        })
        .collect()
}

fn track_record(
    dir: &Path,
    id: &str,
    layout: String,
    ui_dir: &Path,
    json: Option<Value>,
) -> TrackRecord {
    let has_problem = json.is_none();
    let v = json.unwrap_or(Value::Null);
    let author = str_field(&v, "author");
    let fallback = if layout.is_empty() {
        id.to_string()
    } else {
        format!("{id} ({layout})")
    };
    TrackRecord {
        id: id.to_string(),
        name: str_field(&v, "name").unwrap_or(fallback),
        country: str_field(&v, "country"),
        city: str_field(&v, "city"),
        length: str_field(&v, "length"),
        pitboxes: str_field(&v, "pitboxes"),
        tags: tags_field(&v),
        origin: origin_of(id, author.as_deref()),
        author,
        has_problem,
        dir: dir.to_path_buf(),
        preview: existing(ui_dir.join("preview.png")),
        outline: existing(ui_dir.join("outline.png")),
        layout,
    }
}

pub fn track_signature(dir: &Path) -> i64 {
    let ui = dir.join("ui");
    let mut sig = mtime_ms(&ui)
        .max(mtime_ms(&ui.join("ui_track.json")))
        .max(mtime_ms(&ui.join("preview.png")))
        .max(mtime_ms(&ui.join("outline.png")));
    if let Ok(rd) = std::fs::read_dir(&ui) {
        for sub in rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            sig = sig
                .max(mtime_ms(&sub))
                .max(mtime_ms(&sub.join("ui_track.json")))
                .max(mtime_ms(&sub.join("preview.png")))
                .max(mtime_ms(&sub.join("outline.png")));
        }
    }
    sig
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;

    #[test]
    fn single_layout_track() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        let tracks = read_track(&ac.root.join("content/tracks/spa"));
        assert_eq!(tracks.len(), 1);
        let spa = &tracks[0];
        assert_eq!((spa.id.as_str(), spa.layout.as_str()), ("spa", ""));
        assert_eq!(spa.name, "Spa-Francorchamps");
        assert_eq!(spa.country.as_deref(), Some("Belgium"));
        assert_eq!(spa.city.as_deref(), Some("Stavelot"));
        assert_eq!(spa.length.as_deref(), Some("7004m"));
        assert_eq!(spa.pitboxes.as_deref(), Some("40"));
        assert_eq!(spa.tags, vec!["circuit", "F1"]);
        assert_eq!(spa.origin, Origin::Kunos);
        assert!(spa.preview.as_ref().unwrap().ends_with("preview.png"));
        assert!(spa.outline.as_ref().unwrap().ends_with("outline.png"));
    }

    #[test]
    fn multi_layout_track_sorted_by_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        let tracks = read_track(&ac.root.join("content/tracks/ks_nordschleife"));
        let layouts: Vec<_> = tracks.iter().map(|t| t.layout.as_str()).collect();
        assert_eq!(layouts, vec!["endurance", "nordschleife"]);
        assert_eq!(tracks[0].name, "Nordschleife - Endurance");
        assert_eq!(tracks[0].pitboxes.as_deref(), Some("122"));
        assert!(tracks.iter().all(|t| t.origin == Origin::Kunos));
    }

    #[test]
    fn track_without_ui_is_listed_with_problem() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::create(tmp.path()).unwrap();
        let dir = ac.root.join("content/tracks/empty_mod");
        std::fs::create_dir_all(&dir).unwrap();
        let tracks = read_track(&dir);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "empty_mod");
        assert!(tracks[0].has_problem);
        assert!(track_signature(&dir) >= 0);
    }
}
