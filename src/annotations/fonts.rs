//! Resolve a family once per run of text. Keep the two default card fonts
//! alive, but let rarely used font collections fall out of a bounded cache.
use super::{Style, Typeface};
use ab_glyph::{Font, FontRef, FontVec, VariableFont};
use fontdb::{Database, Family, ID, Query, Weight};
use std::cell::OnceCell;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

fn database() -> &'static Database {
    static DB: OnceLock<Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        db
    })
}

pub fn font_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        // The first name is the canonical family. Other entries are localized
        // aliases, and a collection may contain several independent families.
        let mut names: Vec<_> = database()
            .faces()
            .filter_map(|f| f.families.first().map(|f| f.0.clone()))
            .filter(|s| !s.trim().is_empty())
            .collect();
        names.sort_by_cached_key(|s| (s.to_lowercase(), s.clone()));
        names.dedup();
        names
    })
}

fn by_name(name: &str, bold: bool) -> Option<ID> {
    database().query(&Query {
        families: &[Family::Name(name)],
        weight: if bold { Weight::BOLD } else { Weight::NORMAL },
        ..Default::default()
    })
}

fn builtin(family: Typeface, cjk: bool, bold: bool) -> Option<ID> {
    let (slot, names): (usize, &[&str]) = match (family, cjk) {
        (Typeface::Serif, true) => (
            0,
            &[
                "Noto Serif CJK SC",
                "Source Han Serif SC",
                "Noto Sans CJK SC",
                "Droid Sans Fallback",
            ],
        ),
        (_, true) => (
            1,
            &[
                "Noto Sans CJK SC",
                "Source Han Sans SC",
                "WenQuanYi Micro Hei",
                "Droid Sans Fallback",
            ],
        ),
        (Typeface::Serif, _) => (2, &["Noto Serif", "DejaVu Serif", "Liberation Serif"]),
        (Typeface::Mono, _) => (
            3,
            &[
                "JetBrains Mono",
                "Ubuntu Mono",
                "DejaVu Sans Mono",
                "Liberation Mono",
            ],
        ),
        _ => (
            4,
            &["Noto Sans", "DejaVu Sans", "Ubuntu", "Liberation Sans"],
        ),
    };
    static IDS: [OnceLock<Option<ID>>; 10] = [const { OnceLock::new() }; 10];
    *IDS[slot * 2 + usize::from(bold)].get_or_init(|| {
        let sample = if cjk { '中' } else { '0' };
        let db = database();
        names
            .iter()
            .filter_map(|name| by_name(name, bold))
            .chain(db.faces().map(|face| face.id))
            .find(|id| {
                db.with_face_data(*id, |data, index| {
                    FontRef::try_from_slice_and_index(data, index)
                        .is_ok_and(|f| f.glyph_id(sample).0 != 0)
                }) == Some(true)
            })
    })
}

#[derive(Clone)]
struct Face {
    font: Arc<FontVec>,
    synthetic_bold: bool,
}

const CACHE_BYTES: usize = 40 * 1024 * 1024;
const CACHE_LIMIT: usize = 8;
type Key = (ID, bool);

#[derive(Default)]
struct Cache(VecDeque<(Key, Face)>);

impl Cache {
    fn get(&mut self, key: Key) -> Option<Face> {
        let i = self.0.iter().position(|(k, _)| *k == key)?;
        let item = self.0.remove(i)?;
        let face = item.1.clone();
        self.0.push_front(item);
        Some(face)
    }

    fn put(&mut self, key: Key, face: &Face) {
        let len = face.font.as_slice().len();
        if len > CACHE_BYTES || self.get(key).is_some() {
            return;
        }
        let mut bytes = len
            + self
                .0
                .iter()
                .map(|(_, f)| f.font.as_slice().len())
                .sum::<usize>();
        while self.0.len() >= CACHE_LIMIT || bytes > CACHE_BYTES {
            let Some((_, old)) = self.0.pop_back() else {
                break;
            };
            bytes -= old.font.as_slice().len();
        }
        self.0.push_front((key, face.clone()));
    }
}

fn load(id: ID, bold: bool) -> Option<Face> {
    static CACHE: Mutex<Cache> = Mutex::new(Cache(VecDeque::new()));
    let key = (id, bold);
    if let Some(face) = CACHE.lock().ok()?.get(key) {
        return Some(face);
    }
    let db = database();
    let weight = db.face(id)?.weight;
    let face = db.with_face_data(id, |bytes, index| {
        let mut font = FontVec::try_from_vec_and_index(bytes.to_vec(), index).ok()?;
        let synthetic_bold = bold && weight.0 < 600 && !font.set_variation(b"wght", 700.);
        Some(Face {
            font: Arc::new(font),
            synthetic_bold,
        })
    })??;
    CACHE.lock().ok()?.put(key, &face);
    Some(face)
}

fn regular(cjk: bool) -> Option<&'static Face> {
    static FACES: [OnceLock<Option<Face>>; 2] = [const { OnceLock::new() }; 2];
    FACES[usize::from(cjk)]
        .get_or_init(|| load(builtin(Typeface::Sans, cjk, false)?, false))
        .as_ref()
}

pub(crate) fn font(cjk: bool) -> Option<&'static FontVec> {
    regular(cjk).map(|face| face.font.as_ref())
}

pub(super) struct Run {
    primary: Option<Face>,
    latin: OnceCell<Option<Face>>,
    cjk: OnceCell<Option<Face>>,
    style: Style,
}

impl Run {
    pub(super) fn new(style: Style) -> Self {
        let primary = match style.family {
            Typeface::Custom(i) => font_families()
                .get(i)
                .and_then(|name| by_name(name, style.bold)),
            Typeface::Sans => None,
            other => builtin(other, false, style.bold),
        }
        .and_then(|id| load(id, style.bold));
        Self {
            primary,
            latin: OnceCell::new(),
            cjk: OnceCell::new(),
            style,
        }
    }

    fn fallback(&self, cjk: bool) -> Option<&Face> {
        let cell = if cjk { &self.cjk } else { &self.latin };
        cell.get_or_init(|| {
            let serif = cjk && self.style.family == Typeface::Serif;
            if !self.style.bold && !serif {
                return regular(cjk).cloned();
            }
            let family = if serif {
                Typeface::Serif
            } else {
                Typeface::Sans
            };
            load(builtin(family, cjk, self.style.bold)?, self.style.bold)
        })
        .as_ref()
    }

    pub(super) fn glyph(&self, ch: char) -> Option<(&FontVec, u32)> {
        let supports = |face: &&Face| face.font.glyph_id(ch).0 != 0;
        let face = self
            .primary
            .as_ref()
            .filter(supports)
            .or_else(|| self.fallback(false).filter(supports))
            .or_else(|| self.fallback(true).filter(supports))
            .or_else(|| self.fallback(false))
            .or(self.primary.as_ref())?;
        let extra = if face.synthetic_bold {
            self.style.size.div_ceil(32).clamp(1, 5)
        } else {
            0
        };
        Some((face.font.as_ref(), extra))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_catalog_resolves_real_faces_and_falls_back_per_character() {
        let families = font_families();
        assert_eq!(
            families
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            families.len()
        );
        for (i, family) in families.iter().enumerate() {
            assert_eq!(Typeface::Custom(i).label(), family);
            assert!(by_name(family, false).is_some());
        }
        assert_eq!(Typeface::Custom(usize::MAX).label(), Typeface::Sans.label());
        let Some(index) = families.iter().position(|name| name == "DejaVu Serif") else {
            return;
        };
        let run = Run::new(Style {
            family: Typeface::Custom(index),
            ..Style::default()
        });
        let primary = run.primary.as_ref().unwrap();
        assert!(std::ptr::eq(
            run.glyph('A').unwrap().0,
            primary.font.as_ref()
        ));
        if font(true).is_some() && primary.font.glyph_id('文').0 == 0 {
            let (fallback, _) = run.glyph('文').unwrap();
            assert_ne!(fallback.glyph_id('文').0, 0);
            assert!(!std::ptr::eq(fallback, primary.font.as_ref()));
        }
        let bold = Run::new(Style {
            bold: true,
            ..run.style
        });
        let (bold_face, extra) = bold.glyph('A').unwrap();
        assert!(extra > 0 || bold_face.as_slice() != primary.font.as_slice());
    }

    #[test]
    fn font_cache_has_both_an_entry_limit_and_a_byte_limit() {
        let Some(face) = regular(false) else {
            return;
        };
        let mut cache = Cache::default();
        for id in database().faces().map(|f| f.id).take(CACHE_LIMIT + 5) {
            cache.put((id, false), face);
            cache.put((id, false), face);
            assert!(cache.0.len() <= CACHE_LIMIT);
            assert!(
                cache
                    .0
                    .iter()
                    .map(|(_, f)| f.font.as_slice().len())
                    .sum::<usize>()
                    <= CACHE_BYTES
            );
            if face.font.as_slice().len() <= CACHE_BYTES {
                assert!(cache.get((id, false)).is_some());
                assert_eq!(
                    cache
                        .0
                        .iter()
                        .filter(|(key, _)| *key == (id, false))
                        .count(),
                    1
                );
            }
        }
    }
}
