use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct FakeAc {
    pub root: PathBuf,
}

pub struct FakeSkin<'a> {
    pub id: &'a str,
    pub ui_skin_json: Option<&'a str>,
    pub preview: bool,
}

fn color_for(id: &str) -> [u8; 3] {
    let h = id
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

fn write_image(path: &Path, id: &str) -> io::Result<()> {
    let [r, g, b] = color_for(id);
    let img = image::RgbImage::from_pixel(160, 90, image::Rgb([r, g, b]));
    img.save(path).map_err(io::Error::other)
}

/// RGBA like the real Kunos outlines: an opaque white frame on a transparent background.
fn write_outline(path: &Path) -> io::Result<()> {
    let img = image::RgbaImage::from_fn(160, 90, |x, y| {
        if !(10..150).contains(&x) || !(10..80).contains(&y) {
            image::Rgba([255, 255, 255, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    img.save(path).map_err(io::Error::other)
}

impl FakeAc {
    pub fn create(root: &Path) -> io::Result<FakeAc> {
        fs::create_dir_all(root.join("content/cars"))?;
        fs::create_dir_all(root.join("content/tracks"))?;
        fs::create_dir_all(root.join("content/weather"))?;
        fs::write(root.join("acs.exe"), b"")?;
        Ok(FakeAc {
            root: root.to_path_buf(),
        })
    }

    pub fn car(
        &self,
        id: &str,
        ui_car_json: Option<&[u8]>,
        skins: &[FakeSkin],
    ) -> io::Result<PathBuf> {
        let dir = self.root.join("content/cars").join(id);
        fs::create_dir_all(dir.join("ui"))?;
        if let Some(json) = ui_car_json {
            fs::write(dir.join("ui/ui_car.json"), json)?;
        }
        for skin in skins {
            let skin_dir = dir.join("skins").join(skin.id);
            fs::create_dir_all(&skin_dir)?;
            if let Some(json) = skin.ui_skin_json {
                fs::write(skin_dir.join("ui_skin.json"), json)?;
            }
            if skin.preview {
                write_image(&skin_dir.join("preview.jpg"), &format!("{id}/{}", skin.id))?;
            }
        }
        Ok(dir)
    }

    pub fn track(&self, id: &str, layouts: &[(&str, &str)]) -> io::Result<PathBuf> {
        let dir = self.root.join("content/tracks").join(id);
        for (layout, json) in layouts {
            let ui = if layout.is_empty() {
                dir.join("ui")
            } else {
                dir.join("ui").join(layout)
            };
            fs::create_dir_all(&ui)?;
            fs::write(ui.join("ui_track.json"), json)?;
            write_image(&ui.join("preview.png"), &format!("{id}/{layout}"))?;
            write_outline(&ui.join("outline.png"))?;
        }
        Ok(dir)
    }

    pub fn weather(&self, id: &str, name: &str, coeff: &str) -> io::Result<PathBuf> {
        let dir = self.root.join("content/weather").join(id);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("weather.ini"),
            format!(
                "[LAUNCHER]
NAME={name}
TEMPERATURE_COEFF={coeff}
"
            ),
        )?;
        Ok(dir)
    }

    /// Standard fixture: 5 cars (2 Kunos, 3 mods incl. broken data) and 2 tracks (one with 2 layouts).
    pub fn sample(root: &Path) -> io::Result<FakeAc> {
        let ac = FakeAc::create(root)?;
        ac.car(
            "ks_porsche_911_gt3_r",
            Some(br##"{"name":"Porsche 911 GT3 R 2016","brand":"Porsche","class":"race","tags":["#GT3","rwd","semislicks"],"specs":{"bhp":"500bhp","torque":"480Nm","weight":"1220kg","topspeed":"290km/h"},"year":2016,"author":"Kunos Simulazioni"}"##),
            &[
                FakeSkin { id: "07_yellow", ui_skin_json: Some(r#"{"skinname":"Yellow #7","drivername":"A. Driver","number":"7"}"#), preview: true },
                FakeSkin { id: "01_white", ui_skin_json: None, preview: true },
            ],
        )?;
        ac.car(
            "ks_mazda_mx5_cup",
            Some(br#"{"name":"Mazda MX-5 Cup","brand":"Mazda","class":"race","tags":["rwd","cup"],"specs":{"bhp":"160bhp","weight":"1050kg"},"year":2015}"#),
            &[FakeSkin { id: "00_red", ui_skin_json: None, preview: true }],
        )?;
        ac.car(
            "rss_formula_hybrid_2023",
            Some("{\n  // mod authors love comments\n  \"name\": \"Formula Hybrid 2023\",\n  \"brand\": \"RSS\",\n  \"class\": \"race\",\n  \"tags\": [\"open wheeler\", \"hybrid\",],\n  \"author\": \"Race Sim Studio\",\n}".as_bytes()),
            &[FakeSkin { id: "default", ui_skin_json: None, preview: true }],
        )?;
        // Windows-1252 encoded name ("Citroën") and a raw newline inside a string.
        let mut cp1252 = b"{\"name\":\"Citro".to_vec();
        cp1252.push(0xEB);
        cp1252.extend_from_slice(b"n DS3 R5\",\"brand\":\"Citro\xEBn\",\"class\":\"rally\",\"description\":\"line one\nline two\"}");
        ac.car(
            "wrc_citroen_ds3",
            Some(&cp1252),
            &[FakeSkin {
                id: "blue",
                ui_skin_json: None,
                preview: false,
            }],
        )?;
        ac.car(
            "broken_mod",
            Some(br#"{"name": "Broken "quoted" name", "brand": }"#),
            &[],
        )?;

        ac.track(
            "spa",
            &[("", r#"{"name":"Spa-Francorchamps","country":"Belgium","city":"Stavelot","length":"7004m","pitboxes":"40","tags":["circuit","F1"],"author":"Kunos Simulazioni"}"#)],
        )?;
        ac.track(
            "ks_nordschleife",
            &[
                ("nordschleife", r#"{"name":"Nordschleife","country":"Germany","length":"20832m","pitboxes":"60","tags":["circuit"]}"#),
                ("endurance", r#"{"name":"Nordschleife - Endurance","country":"Germany","length":"25378m","pitboxes":"122","tags":["circuit","endurance"]}"#),
            ],
        )?;
        ac.weather("3_clear", "Clear", "1.0")?;
        ac.weather("7_heavy_clouds", "Heavy Clouds", "0.6")?;
        Ok(ac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_has_expected_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let ac = FakeAc::sample(tmp.path()).unwrap();
        assert!(ac.root.join("acs.exe").is_file());
        let cars: Vec<_> = fs::read_dir(ac.root.join("content/cars"))
            .unwrap()
            .collect();
        assert_eq!(cars.len(), 5);
        assert!(
            ac.root
                .join("content/cars/ks_porsche_911_gt3_r/skins/07_yellow/preview.jpg")
                .is_file()
        );
        assert!(
            ac.root
                .join("content/tracks/ks_nordschleife/ui/endurance/ui_track.json")
                .is_file()
        );
        assert!(
            ac.root
                .join("content/tracks/spa/ui/ui_track.json")
                .is_file()
        );
        let img = image::open(ac.root.join("content/tracks/spa/ui/preview.png")).unwrap();
        assert_eq!((img.width(), img.height()), (160, 90));
    }
}

/// Builders for mod folders and archives (installer tests, `fake_mods` example).
pub mod mods {
    use std::fs;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    use zip::write::SimpleFileOptions;

    /// A car folder `parent/<id>` with ui_car.json, data.acd and one skin.
    pub fn car(parent: &Path, id: &str, name: &str, version: Option<&str>) -> io::Result<PathBuf> {
        let dir = parent.join(id);
        fs::create_dir_all(dir.join("ui"))?;
        let version = version
            .map(|v| format!(r#","version":"{v}""#))
            .unwrap_or_default();
        fs::write(
            dir.join("ui/ui_car.json"),
            format!(r#"{{"name":"{name}","brand":"Modder","author":"Mod Author"{version}}}"#),
        )?;
        fs::write(dir.join("data.acd"), b"acd")?;
        skin(&dir.join("skins"), "default")?;
        Ok(dir)
    }

    /// A track folder `parent/<id>` with one layout, models.ini and a .kn5.
    pub fn track(parent: &Path, id: &str, name: &str) -> io::Result<PathBuf> {
        let dir = parent.join(id);
        fs::create_dir_all(dir.join("ui"))?;
        fs::write(
            dir.join("ui/ui_track.json"),
            format!(
                r#"{{"name":"{name}","country":"Nowhere","author":"Track Author","version":"1.0"}}"#
            ),
        )?;
        fs::write(dir.join("models.ini"), b"[MODEL_0]\nFILE=track.kn5\n")?;
        fs::write(dir.join(format!("{id}.kn5")), b"kn5")?;
        Ok(dir)
    }

    /// A skin folder `parent/<id>` with ui_skin.json and preview.jpg.
    pub fn skin(parent: &Path, id: &str) -> io::Result<PathBuf> {
        let dir = parent.join(id);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("ui_skin.json"),
            format!(r#"{{"skinname":"Skin {id}"}}"#),
        )?;
        super::write_image(&dir.join("preview.jpg"), id)?;
        Ok(dir)
    }

    /// A weather folder `parent/<id>` with a `[LAUNCHER]` weather.ini.
    pub fn weather(parent: &Path, id: &str, name: &str) -> io::Result<PathBuf> {
        let dir = parent.join(id);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("weather.ini"),
            format!("[LAUNCHER]\nNAME={name}\n"),
        )?;
        Ok(dir)
    }

    fn zip_options() -> io::Result<SimpleFileOptions> {
        let time =
            zip::DateTime::from_date_and_time(2020, 1, 1, 0, 0, 0).map_err(io::Error::other)?;
        Ok(SimpleFileOptions::default().last_modified_time(time))
    }

    fn add_to_zip(
        zip: &mut zip::ZipWriter<fs::File>,
        dir: &Path,
        prefix: &str,
        options: SimpleFileOptions,
    ) -> io::Result<()> {
        let mut children: Vec<PathBuf> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
        children.sort();
        for path in children {
            let name = format!(
                "{prefix}{}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            if path.is_dir() {
                zip.add_directory(format!("{name}/"), options)
                    .map_err(io::Error::other)?;
                add_to_zip(zip, &path, &format!("{name}/"), options)?;
            } else {
                zip.start_file(name, options).map_err(io::Error::other)?;
                zip.write_all(&fs::read(&path)?)?;
            }
        }
        Ok(())
    }

    /// Zips the contents of `src` (not `src` itself); every entry is dated 2020-01-01 00:00.
    pub fn zip_dir(src: &Path, zip_path: &Path) -> io::Result<()> {
        let mut zip = zip::ZipWriter::new(fs::File::create(zip_path)?);
        add_to_zip(&mut zip, src, "", zip_options()?)?;
        zip.finish().map_err(io::Error::other)?;
        Ok(())
    }

    /// A zip with exactly these entry names (used for unsafe-path tests).
    pub fn zip_entries(zip_path: &Path, entries: &[(&str, &[u8])]) -> io::Result<()> {
        let mut zip = zip::ZipWriter::new(fs::File::create(zip_path)?);
        for (name, data) in entries {
            zip.start_file(*name, zip_options()?)
                .map_err(io::Error::other)?;
            zip.write_all(data)?;
        }
        zip.finish().map_err(io::Error::other)?;
        Ok(())
    }

    /// 7z of the contents of `src`.
    pub fn sevenz_dir(src: &Path, archive: &Path) -> io::Result<()> {
        sevenz_rust2::compress_to_path(src, archive).map_err(io::Error::other)
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn vint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let byte = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }

    /// RAR5 header block: CRC32 of (size + body), size, body.
    fn rar_block(body: &[u8], out: &mut Vec<u8>) {
        let mut sized = Vec::new();
        vint(body.len() as u64, &mut sized);
        sized.extend_from_slice(body);
        out.extend_from_slice(&crc32(&sized).to_le_bytes());
        out.extend_from_slice(&sized);
    }

    /// One entry of [`rar5_custom`]: name, data, DOS attributes, optional redirection
    /// (RAR5 redirection type: 1 unix symlink, 2 windows symlink, 3 junction, 4 hard link,
    /// 5 file copy; and its target).
    pub type RarEntry<'a> = (&'a str, &'a [u8], u64, Option<(u64, &'a str)>);

    /// Minimal RAR5 archive with stored (uncompressed) files; names use `/`.
    /// Pitlane cannot create RAR files otherwise, so tests build them byte by byte.
    pub fn rar5_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
        let entries: Vec<RarEntry> = files.iter().map(|(n, d)| (*n, *d, 0x20, None)).collect();
        rar5_custom(&entries)
    }

    /// Like [`rar5_stored`], with explicit attributes and optional redirection records.
    pub fn rar5_custom(files: &[RarEntry]) -> Vec<u8> {
        let raw: Vec<RawRarEntry> = files
            .iter()
            .map(|(n, d, a, r)| (n.as_bytes(), *d, *a, *r))
            .collect();
        rar5_raw(&raw)
    }

    /// One entry of [`rar5_raw`]: like [`RarEntry`], with the name as raw bytes.
    pub type RawRarEntry<'a> = (&'a [u8], &'a [u8], u64, Option<(u64, &'a str)>);

    /// Like [`rar5_custom`], with names as raw bytes (for names that are not UTF-8).
    pub fn rar5_raw(files: &[RawRarEntry]) -> Vec<u8> {
        let mut out = b"Rar!\x1a\x07\x01\x00".to_vec();
        rar_block(&[1, 0, 0], &mut out); // main archive header
        for (name, data, attrs, redirect) in files {
            let mut extra = Vec::new();
            if let Some((kind, target)) = redirect {
                let mut record = Vec::new();
                vint(5, &mut record); // record type: file system redirection
                vint(*kind, &mut record);
                vint(0, &mut record); // redirection flags
                vint(target.len() as u64, &mut record);
                record.extend_from_slice(target.as_bytes());
                vint(record.len() as u64, &mut extra);
                extra.extend_from_slice(&record);
            }
            let mut body = Vec::new();
            vint(2, &mut body); // file header
            vint(if extra.is_empty() { 0x02 } else { 0x03 }, &mut body); // flags: extra, data
            if !extra.is_empty() {
                vint(extra.len() as u64, &mut body); // extra area size
            }
            vint(data.len() as u64, &mut body); // data size
            vint(0x04, &mut body); // file flags: CRC32 present
            vint(data.len() as u64, &mut body); // unpacked size
            vint(*attrs, &mut body); // attributes
            body.extend_from_slice(&crc32(data).to_le_bytes());
            vint(0, &mut body); // compression: store
            vint(0, &mut body); // host OS: Windows
            vint(name.len() as u64, &mut body);
            body.extend_from_slice(name);
            body.extend_from_slice(&extra);
            rar_block(&body, &mut out);
            out.extend_from_slice(data);
        }
        rar_block(&[5, 0, 0], &mut out); // end of archive
        out
    }

    /// A downloads folder for manual tests against `FakeAc::sample`: a zip with a new car,
    /// an older copy of the installed mod car `rss_formula_hybrid_2023` (default: Keep),
    /// a readme and a program file; a 7z track; a rar of skins for
    /// an installed car; a zip with a skin whose car is unknown; a weather folder; and a zip
    /// with an unsafe path. Returns the created files and folders, sorted.
    pub fn sample_downloads(dir: &Path) -> io::Result<Vec<PathBuf>> {
        let work = dir.join(".work");
        let pack = work.join("pack");
        car(&pack, "gt_pack_car", "GT Pack Car", Some("1.0"))?;
        car(
            &pack,
            "rss_formula_hybrid_2023",
            "Formula Hybrid 2023",
            Some("2.0"),
        )?;
        fs::write(pack.join("readme.txt"), b"Thanks for downloading!")?;
        fs::create_dir_all(pack.join("tools"))?;
        fs::write(pack.join("tools/setup.exe"), b"MZ")?;
        zip_dir(&pack, &dir.join("GT Pack.zip"))?;

        let hill = work.join("hill");
        track(&hill, "hill_climb", "Hill Climb")?;
        sevenz_dir(&hill, &dir.join("Hill Climb.7z"))?;

        let skin_json = br#"{"skinname":"Pitlane Blue"}"#;
        fs::write(
            dir.join("Mazda Liveries.rar"),
            rar5_stored(&[
                (
                    "ks_mazda_mx5_cup/skins/pitlane_blue/ui_skin.json",
                    skin_json,
                ),
                ("ks_mazda_mx5_cup/skins/pitlane_blue/preview.jpg", b"jpg"),
                ("ks_mazda_mx5_cup/skins/pitlane_blue/livery.png", b"png"),
            ]),
        )?;

        let lonely = work.join("lonely");
        skin(&lonely, "lonely_livery")?;
        zip_dir(&lonely, &dir.join("Lonely Skin.zip"))?;

        weather(&dir.join("Night Weather"), "night_fog", "Night Fog")?;
        zip_entries(&dir.join("Evil.zip"), &[("../escape.txt", b"x")])?;

        fs::remove_dir_all(&work)?;
        let mut created: Vec<PathBuf> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
        created.sort();
        Ok(created)
    }
}
