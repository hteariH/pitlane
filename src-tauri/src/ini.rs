use std::fmt::Display;

/// An INI file as Assetto Corsa writes it: ordered sections, ordered `KEY=VALUE` lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IniDoc {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl IniDoc {
    pub fn new() -> Self {
        Self::default()
    }

    fn section_index(&mut self, section: &str) -> usize {
        match self
            .sections
            .iter()
            .position(|(s, _)| s.eq_ignore_ascii_case(section))
        {
            Some(i) => i,
            None => {
                self.sections.push((section.to_string(), Vec::new()));
                self.sections.len() - 1
            }
        }
    }

    pub fn set(&mut self, section: &str, key: &str, value: impl Display) {
        // Never allow line breaks or NUL bytes to inject extra INI keys or sections.
        let value = value.to_string().replace(['\r', '\n', '\0'], "");
        let i = self.section_index(section);
        let entries = &mut self.sections[i].1;
        match entries
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            Some(entry) => entry.1 = value,
            None => entries.push((key.to_string(), value)),
        }
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(section))
            .and_then(|(_, entries)| entries.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .map(|(_, v)| v.as_str())
    }

    pub fn section_names(&self) -> Vec<&str> {
        self.sections.iter().map(|(s, _)| s.as_str()).collect()
    }

    /// Lenient parser: BOM, `;` / `#` / `//` comments, spaces around `=`; lines before the first
    /// section and lines without `=` are ignored.
    pub fn parse(text: &str) -> IniDoc {
        let mut doc = IniDoc::new();
        let mut current: Option<String> = None;
        for raw in text.trim_start_matches('\u{feff}').lines() {
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let name = name.trim().to_string();
                doc.section_index(&name);
                current = Some(name);
            } else if let (Some(section), Some((key, value))) = (&current, line.split_once('=')) {
                doc.set(section, key.trim(), value.trim());
            }
        }
        doc
    }

    pub fn to_ini_string(&self) -> String {
        let mut out = String::new();
        for (name, entries) in &self.sections {
            out.push('[');
            out.push_str(name);
            out.push_str("]\r\n");
            for (key, value) in entries {
                out.push_str(key);
                out.push('=');
                out.push_str(value);
                out.push_str("\r\n");
            }
            out.push_str("\r\n");
        }
        out
    }
}

fn strip_comment(line: &str) -> &str {
    let cut = [line.find(';'), line.find('#'), line.find("//")]
        .into_iter()
        .flatten()
        .min();
    match cut {
        Some(i) => &line[..i],
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_keeps_order_and_overwrites_case_insensitively() {
        let mut ini = IniDoc::new();
        ini.set("RACE", "TRACK", "spa");
        ini.set("CAR_0", "MODEL", "-");
        ini.set("race", "track", "monza");
        ini.set("RACE", "CARS", 3);
        assert_eq!(ini.get("Race", "Track"), Some("monza"));
        assert_eq!(ini.get("RACE", "CARS"), Some("3"));
        assert_eq!(ini.get("RACE", "MISSING"), None);
        assert_eq!(ini.section_names(), vec!["RACE", "CAR_0"]);
    }

    #[test]
    fn writes_crlf_with_blank_line_after_sections() {
        let mut ini = IniDoc::new();
        ini.set("HEADER", "VERSION", 2);
        ini.set("RACE", "CONFIG_TRACK", "");
        assert_eq!(
            ini.to_ini_string(),
            "[HEADER]\r\nVERSION=2\r\n\r\n[RACE]\r\nCONFIG_TRACK=\r\n\r\n"
        );
    }

    #[test]
    fn parses_leniently() {
        let text = "\u{feff}; comment\r\n[LAUNCHER]\r\nNAME = Light Fog // trailing\r\n# hash comment\r\nTEMPERATURE_COEFF=0.9\r\norphan\r\n\r\n[EMPTY]\r\n";
        let ini = IniDoc::parse(text);
        assert_eq!(ini.get("LAUNCHER", "NAME"), Some("Light Fog"));
        assert_eq!(ini.get("launcher", "temperature_coeff"), Some("0.9"));
        assert_eq!(ini.section_names(), vec!["LAUNCHER", "EMPTY"]);
    }

    #[test]
    fn keys_before_any_section_are_ignored() {
        let ini = IniDoc::parse("A=1\n[S]\nB=2\n");
        assert_eq!(ini.section_names(), vec!["S"]);
        assert_eq!(ini.get("S", "B"), Some("2"));
    }

    #[test]
    fn round_trips() {
        let mut ini = IniDoc::new();
        ini.set("A", "X", "1");
        ini.set("B", "Y", "two words");
        assert_eq!(IniDoc::parse(&ini.to_ini_string()), ini);
    }
}
