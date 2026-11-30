//! Usage providers known to the app, their logos and default colours.
//! Fetching lives in `sources`.

/// Edge length of each embedded logo mask (see build.rs).
pub const LOGO_MASK_SIZE: u32 = 128;

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub company: &'static str,
    /// Default logo and bar colour.
    pub color: [u8; 3],
    /// Row labels shown before the first poll (short window first).
    pub rows: &'static [&'static str],
    /// 8-bit alpha mask, `LOGO_MASK_SIZE` square, from `assets/logos/<id>.svg`.
    pub logo: &'static [u8],
}

macro_rules! logo {
    ($id:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $id, "-logo.a8"))
    };
}

/// Order of the Settings window's Provider list (matches the mockup).
pub const PROVIDERS: [Provider; 7] = [
    Provider { id: "claude", name: "Claude Code", company: "Anthropic", color: [0xD9, 0x77, 0x57], rows: &["5h", "7d"], logo: logo!("claude") },
    Provider { id: "codex", name: "Codex", company: "OpenAI", color: [0x7A, 0x9D, 0xFF], rows: &["5h", "7d"], logo: logo!("codex") },
    Provider { id: "antigravity", name: "Antigravity", company: "Google", color: [0x00, 0xB9, 0x5C], rows: &["5h", "7d"], logo: logo!("antigravity") },
    Provider { id: "opencode", name: "OpenCode", company: "OpenCode Go", color: [0xCF, 0xCF, 0xCF], rows: &["5h", "7d"], logo: logo!("opencode") },
    Provider { id: "cursor", name: "Cursor", company: "Cursor", color: [0x9C, 0xA3, 0xAF], rows: &["mo", "API"], logo: logo!("cursor") },
    Provider { id: "grok", name: "Grok", company: "xAI", color: [0xFF, 0xFF, 0xFF], rows: &["7d"], logo: logo!("grok") },
    Provider { id: "copilot", name: "Copilot", company: "GitHub", color: [0x89, 0x57, 0xE5], rows: &["30d"], logo: logo!("copilot") },
];

pub fn get(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_is_embedded_and_visible() {
        for p in &PROVIDERS {
            assert_eq!(p.logo.len(), (LOGO_MASK_SIZE * LOGO_MASK_SIZE) as usize, "{}", p.id);
            let covered = p.logo.iter().filter(|&&a| a > 128).count();
            let total = p.logo.len();
            assert!(covered > total / 30 && covered < total * 9 / 10, "{} covers {covered}/{total}", p.id);
        }
        assert_eq!(PROVIDERS[0].id, "claude");
        assert!(get("grok").is_some() && get("nope").is_none());
    }
}
