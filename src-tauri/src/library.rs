use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::content::{CarSpecs, Origin};
use crate::error::AppError;
use crate::favourites::ContentKind;

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryQuery {
    pub search: String,
    pub brand: Option<String>,
    pub class: Option<String>,
    pub country: Option<String>,
    pub tag: Option<String>,
    pub origin: Option<Origin>,
    pub favourites_only: bool,
    /// One of the user's own tags (user.db); applied by the command via [`retain_keys`].
    pub user_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CarSummary {
    pub id: String,
    pub name: String,
    pub brand: Option<String>,
    pub class: Option<String>,
    pub origin: Origin,
    pub thumb: Option<String>,
    pub favourite: bool,
    pub has_problem: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SkinSummary {
    pub id: String,
    pub name: String,
    pub number: Option<String>,
    pub driver: Option<String>,
    pub thumb: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CarDetails {
    pub summary: CarSummary,
    pub tags: Vec<String>,
    pub specs: CarSpecs,
    pub year: Option<i32>,
    pub author: Option<String>,
    pub dir: String,
    pub skins: Vec<SkinSummary>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackSummary {
    pub id: String,
    pub layout: String,
    pub name: String,
    pub country: Option<String>,
    pub origin: Origin,
    pub thumb: Option<String>,
    pub outline: Option<String>,
    pub favourite: bool,
    pub has_problem: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetails {
    pub summary: TrackSummary,
    pub city: Option<String>,
    pub length: Option<String>,
    pub pitboxes: Option<String>,
    pub tags: Vec<String>,
    pub author: Option<String>,
    pub dir: String,
}

#[derive(Debug, Clone, Default, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Facets {
    pub brands: Vec<String>,
    pub classes: Vec<String>,
    pub countries: Vec<String>,
    pub tags: Vec<String>,
    /// The user's own tags for this kind (filled by the command from user.db).
    pub user_tags: Vec<String>,
}

/// Keeps the items whose key is in `keys`; all items when `keys` is None (no user-tag filter).
pub fn retain_keys<T>(
    items: &mut Vec<T>,
    keys: Option<&HashSet<String>>,
    key: impl Fn(&T) -> String,
) {
    if let Some(keys) = keys {
        items.retain(|item| keys.contains(&key(item)));
    }
}

pub fn track_key(id: &str, layout: &str) -> String {
    if layout.is_empty() {
        id.to_string()
    } else {
        format!("{id}/{layout}")
    }
}

fn like_pattern(search: &str) -> String {
    let escaped = search
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

fn tags_from_json(s: String) -> Vec<String> {
    serde_json::from_str(&s).unwrap_or_default()
}

/// WHERE clauses shared by cars and tracks. `search_cols` are the columns searched.
fn filters(
    q: &LibraryQuery,
    table: &str,
    search_cols: &[&str],
    sql: &mut String,
    args: &mut Vec<String>,
) {
    if !q.search.trim().is_empty() {
        let pattern = like_pattern(&q.search);
        let parts: Vec<String> = search_cols
            .iter()
            .map(|c| format!("IFNULL({c}, '') LIKE ? ESCAPE '\\'"))
            .collect();
        sql.push_str(&format!(" AND ({})", parts.join(" OR ")));
        args.extend(std::iter::repeat_n(pattern, search_cols.len()));
    }
    for (col, value) in [
        ("brand", &q.brand),
        ("class", &q.class),
        ("country", &q.country),
    ] {
        if let Some(v) = value {
            if table == "cars" && col == "country" || table == "tracks" && col != "country" {
                continue;
            }
            sql.push_str(&format!(" AND {col} = ?"));
            args.push(v.clone());
        }
    }
    if let Some(tag) = &q.tag {
        sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM json_each({table}.tags) WHERE json_each.value = ?)"
        ));
        args.push(tag.clone());
    }
    if let Some(origin) = q.origin {
        sql.push_str(" AND origin = ?");
        args.push(origin.as_str().to_string());
    }
}

fn car_summary(r: &Row, favs: &HashSet<String>) -> rusqlite::Result<CarSummary> {
    let id: String = r.get("id")?;
    Ok(CarSummary {
        favourite: favs.contains(&id),
        name: r.get("name")?,
        brand: r.get("brand")?,
        class: r.get("class")?,
        origin: Origin::parse(&r.get::<_, String>("origin")?),
        thumb: r.get("thumb")?,
        has_problem: r.get("has_problem")?,
        id,
    })
}

fn track_summary(r: &Row, favs: &HashSet<String>) -> rusqlite::Result<TrackSummary> {
    let id: String = r.get("id")?;
    let layout: String = r.get("layout")?;
    Ok(TrackSummary {
        favourite: favs.contains(&track_key(&id, &layout)),
        name: r.get("name")?,
        country: r.get("country")?,
        origin: Origin::parse(&r.get::<_, String>("origin")?),
        thumb: r.get("thumb")?,
        outline: r.get("outline")?,
        has_problem: r.get("has_problem")?,
        id,
        layout,
    })
}

pub fn list_cars(
    idx: &Connection,
    favs: &HashSet<String>,
    q: &LibraryQuery,
) -> Result<Vec<CarSummary>, AppError> {
    let mut sql = String::from("SELECT * FROM cars WHERE 1 = 1");
    let mut args = Vec::new();
    filters(q, "cars", &["name", "brand", "id"], &mut sql, &mut args);
    sql.push_str(" ORDER BY name COLLATE NOCASE, id");
    let mut st = idx.prepare(&sql)?;
    let rows = st.query_map(params_from_iter(args.iter()), |r| car_summary(r, favs))?;
    let cars: Vec<CarSummary> = rows.collect::<Result<_, _>>()?;
    Ok(cars
        .into_iter()
        .filter(|c| !q.favourites_only || c.favourite)
        .collect())
}

pub fn car_details(
    idx: &Connection,
    favs: &HashSet<String>,
    id: &str,
) -> Result<Option<CarDetails>, AppError> {
    let Some(mut details) = idx
        .query_row("SELECT * FROM cars WHERE id = ?1", [id], |r| {
            Ok(CarDetails {
                summary: car_summary(r, favs)?,
                tags: tags_from_json(r.get("tags")?),
                specs: CarSpecs {
                    bhp: r.get("bhp")?,
                    torque: r.get("torque")?,
                    weight: r.get("weight")?,
                    topspeed: r.get("topspeed")?,
                },
                year: r.get("year")?,
                author: r.get("author")?,
                dir: r.get("dir")?,
                skins: Vec::new(),
            })
        })
        .optional()?
    else {
        return Ok(None);
    };
    let mut st = idx.prepare(
        "SELECT id, name, number, driver, thumb FROM skins WHERE car_id = ?1 ORDER BY position",
    )?;
    let skins = st.query_map([id], |r| {
        Ok(SkinSummary {
            id: r.get(0)?,
            name: r.get(1)?,
            number: r.get(2)?,
            driver: r.get(3)?,
            thumb: r.get(4)?,
        })
    })?;
    details.skins = skins.collect::<Result<_, _>>()?;
    Ok(Some(details))
}

pub fn list_tracks(
    idx: &Connection,
    favs: &HashSet<String>,
    q: &LibraryQuery,
) -> Result<Vec<TrackSummary>, AppError> {
    let mut sql = String::from("SELECT * FROM tracks WHERE 1 = 1");
    let mut args = Vec::new();
    filters(q, "tracks", &["name", "city", "id"], &mut sql, &mut args);
    sql.push_str(" ORDER BY name COLLATE NOCASE, id, layout");
    let mut st = idx.prepare(&sql)?;
    let rows = st.query_map(params_from_iter(args.iter()), |r| track_summary(r, favs))?;
    let tracks: Vec<TrackSummary> = rows.collect::<Result<_, _>>()?;
    Ok(tracks
        .into_iter()
        .filter(|t| !q.favourites_only || t.favourite)
        .collect())
}

pub fn track_details(
    idx: &Connection,
    favs: &HashSet<String>,
    id: &str,
    layout: &str,
) -> Result<Option<TrackDetails>, AppError> {
    Ok(idx
        .query_row(
            "SELECT * FROM tracks WHERE id = ?1 AND layout = ?2",
            [id, layout],
            |r| {
                Ok(TrackDetails {
                    summary: track_summary(r, favs)?,
                    city: r.get("city")?,
                    length: r.get("length")?,
                    pitboxes: r.get("pitboxes")?,
                    tags: tags_from_json(r.get("tags")?),
                    author: r.get("author")?,
                    dir: r.get("dir")?,
                })
            },
        )
        .optional()?)
}

fn distinct(idx: &Connection, sql: &str) -> Result<Vec<String>, AppError> {
    let mut st = idx.prepare(sql)?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn facets(idx: &Connection, kind: ContentKind) -> Result<Facets, AppError> {
    Ok(match kind {
        ContentKind::Car => Facets {
            brands: distinct(
                idx,
                "SELECT DISTINCT brand FROM cars WHERE brand IS NOT NULL ORDER BY brand COLLATE NOCASE",
            )?,
            classes: distinct(
                idx,
                "SELECT DISTINCT class FROM cars WHERE class IS NOT NULL ORDER BY class COLLATE NOCASE",
            )?,
            tags: distinct(
                idx,
                "SELECT DISTINCT j.value FROM cars, json_each(cars.tags) j ORDER BY j.value COLLATE NOCASE",
            )?,
            ..Facets::default()
        },
        ContentKind::Track => Facets {
            countries: distinct(
                idx,
                "SELECT DISTINCT country FROM tracks WHERE country IS NOT NULL ORDER BY country COLLATE NOCASE",
            )?,
            tags: distinct(
                idx,
                "SELECT DISTINCT j.value FROM tracks, json_each(tracks.tags) j ORDER BY j.value COLLATE NOCASE",
            )?,
            ..Facets::default()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_ac::FakeAc;
    use crate::{indexdb, scanner};

    fn indexed() -> (tempfile::TempDir, Connection) {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(&tmp.path().join("ac")).unwrap();
        let thumbs = tmp.path().join("thumbs");
        std::fs::create_dir_all(&thumbs).unwrap();
        let mut conn = indexdb::open(&tmp.path().join("index.db")).unwrap();
        scanner::scan(&ac.root, &mut conn, &thumbs, &|_, _| {}).unwrap();
        (tmp, conn)
    }

    fn q() -> LibraryQuery {
        LibraryQuery {
            search: String::new(),
            brand: None,
            class: None,
            country: None,
            tag: None,
            origin: None,
            favourites_only: false,
            user_tag: None,
        }
    }

    #[test]
    fn retain_keys_filters_only_with_keys() {
        let mut items = vec!["a", "b", "c"];
        retain_keys(&mut items, None, |s| s.to_string());
        assert_eq!(items, vec!["a", "b", "c"]);
        let keys = HashSet::from(["c".to_string(), "a".to_string()]);
        retain_keys(&mut items, Some(&keys), |s| s.to_string());
        assert_eq!(items, vec!["a", "c"]);
    }

    fn ids(cars: &[CarSummary]) -> Vec<&str> {
        cars.iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn lists_cars_sorted_by_name() {
        let (_t, idx) = indexed();
        let cars = list_cars(&idx, &HashSet::new(), &q()).unwrap();
        assert_eq!(
            ids(&cars),
            vec![
                "broken_mod",
                "wrc_citroen_ds3",
                "rss_formula_hybrid_2023",
                "ks_mazda_mx5_cup",
                "ks_porsche_911_gt3_r"
            ]
        );
        let porsche = cars.last().unwrap();
        assert_eq!(porsche.origin, Origin::Kunos);
        assert!(porsche.thumb.is_some());
        assert!(cars[0].has_problem);
    }

    #[test]
    fn filters_cars() {
        let (_t, idx) = indexed();
        let favs = HashSet::from(["ks_mazda_mx5_cup".to_string()]);
        let run = |query: LibraryQuery| {
            ids(&list_cars(&idx, &favs, &query).unwrap())
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            run(LibraryQuery {
                search: "porsche".into(),
                ..q()
            }),
            vec!["ks_porsche_911_gt3_r"]
        );
        assert_eq!(
            run(LibraryQuery {
                search: "RSS".into(),
                ..q()
            }),
            vec!["rss_formula_hybrid_2023"]
        );
        assert_eq!(
            run(LibraryQuery {
                search: "100%".into(),
                ..q()
            }),
            Vec::<String>::new()
        );
        assert_eq!(
            run(LibraryQuery {
                brand: Some("Mazda".into()),
                ..q()
            }),
            vec!["ks_mazda_mx5_cup"]
        );
        assert_eq!(
            run(LibraryQuery {
                class: Some("rally".into()),
                ..q()
            }),
            vec!["wrc_citroen_ds3"]
        );
        assert_eq!(
            run(LibraryQuery {
                tag: Some("GT3".into()),
                ..q()
            }),
            vec!["ks_porsche_911_gt3_r"]
        );
        assert_eq!(
            run(LibraryQuery {
                origin: Some(Origin::Kunos),
                ..q()
            })
            .len(),
            2
        );
        assert_eq!(
            run(LibraryQuery {
                favourites_only: true,
                ..q()
            }),
            vec!["ks_mazda_mx5_cup"]
        );
        let cars = list_cars(&idx, &favs, &q()).unwrap();
        assert!(
            cars.iter()
                .find(|c| c.id == "ks_mazda_mx5_cup")
                .unwrap()
                .favourite
        );
    }

    #[test]
    fn car_details_with_ordered_skins() {
        let (_t, idx) = indexed();
        let d = car_details(&idx, &HashSet::new(), "ks_porsche_911_gt3_r")
            .unwrap()
            .unwrap();
        assert_eq!(d.summary.name, "Porsche 911 GT3 R 2016");
        assert_eq!(d.tags, vec!["GT3", "rwd", "semislicks"]);
        assert_eq!(d.specs.weight.as_deref(), Some("1220kg"));
        assert_eq!(d.year, Some(2016));
        assert!(d.dir.ends_with("ks_porsche_911_gt3_r"));
        let skins: Vec<_> = d.skins.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(skins, vec!["01_white", "Yellow #7"]);
        assert!(
            car_details(&idx, &HashSet::new(), "nope")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn tracks_list_details_and_favourite_keys() {
        let (_t, idx) = indexed();
        let favs = HashSet::from([track_key("ks_nordschleife", "endurance")]);
        let tracks = list_tracks(&idx, &favs, &q()).unwrap();
        let names: Vec<_> = tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Nordschleife",
                "Nordschleife - Endurance",
                "Spa-Francorchamps"
            ]
        );
        assert!(tracks[1].favourite && !tracks[0].favourite);
        assert!(tracks.iter().all(|t| t.outline.is_some()));
        let germany = list_tracks(
            &idx,
            &favs,
            &LibraryQuery {
                country: Some("Germany".into()),
                ..q()
            },
        )
        .unwrap();
        assert_eq!(germany.len(), 2);
        let by_city = list_tracks(
            &idx,
            &favs,
            &LibraryQuery {
                search: "stavelot".into(),
                ..q()
            },
        )
        .unwrap();
        assert_eq!(by_city.len(), 1);
        let d = track_details(&idx, &favs, "ks_nordschleife", "endurance")
            .unwrap()
            .unwrap();
        assert_eq!(d.pitboxes.as_deref(), Some("122"));
        assert!(d.summary.favourite);
        assert_eq!(track_key("spa", ""), "spa");
    }

    #[test]
    fn facets_per_kind() {
        let (_t, idx) = indexed();
        let cars = facets(&idx, ContentKind::Car).unwrap();
        assert_eq!(cars.brands, vec!["Citro\u{eb}n", "Mazda", "Porsche", "RSS"]);
        assert_eq!(cars.classes, vec!["race", "rally"]);
        assert!(cars.tags.contains(&"GT3".to_string()));
        assert!(cars.countries.is_empty());
        let tracks = facets(&idx, ContentKind::Track).unwrap();
        assert_eq!(tracks.countries, vec!["Belgium", "Germany"]);
        assert!(tracks.brands.is_empty());
    }
}
