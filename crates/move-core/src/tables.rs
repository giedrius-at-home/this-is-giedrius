//! The Dutch food tables of the RIVM, read from the files the owner
//! downloaded (they are not in this repository: the RIVM's conditions are
//! agreed to by whoever requests the files).
//!
//! - NEVO-online, the Dutch food composition table: what 100 g of some
//!   2300 foods gives. `NEVO2025_v9.0.csv`: fields separated by `|`,
//!   numbers in quotes with a decimal comma.
//! - Portie-online: what a piece, a slice, a spoon or a glass of a food
//!   weighs. One CSV per food group as the site's "Download deze lijst"
//!   gives it: fields in quotes separated by `;`.
//!
//! Both may be used unchanged with their source and version named, and
//! what is worked out from NEVO has to say so ([`nevo_credit`]). Nothing
//! is changed here: the figures are taken over as they are, and a column
//! that is not needed is left out.

use move_types::Product;

use crate::Res;

/// The measures of a food that a unit of ours goes by, as the beginning
/// of their names in lower case: "stuk" is "stuks", "stukje" and "stuks
/// middel (zonder schil)". Which of them weighs the unit is
/// [`weight_of`]'s to say.
const MEASURES: [(&str, &[&str]); 7] = [
    ("piece", &["stuk"]),
    ("slice", &["snee", "plak", "voorgesneden plak", "schijf"]),
    (
        "glass",
        &[
            "glas",
            "longdrinkglas",
            "limonadeglas",
            "waterglas",
            "bierglas",
            "wijnglas",
        ],
    ),
    ("cup", &["kop", "beker", "mok"]),
    ("spoon", &["eetlepel"]),
    ("teaspoon", &["theelepel"]),
    (
        "portion",
        &[
            "portie",
            "1-persoonsportie",
            "schaaltje",
            "dessertschaaltje",
            "bord",
            "diep bord",
            "kom",
        ],
    ),
];

/// Which reading of the files this is: a new number has them read again
/// by a server that had read them before.
pub const READING: &str = "2";

/// A weight from the table and an estimate are of the same thing when
/// neither is more than this many times the other.
const NEAR: f64 = 2.0;

/// A food of NEVO with what it is found by.
#[derive(Clone, Debug, PartialEq)]
pub struct NevoFood {
    pub product: Product,
    /// Its Dutch name, English name and synonyms, lower case.
    pub search: String,
}

/// One measure of a food: its NEVO code, the measure ("stuks") in lower
/// case, and what it weighs in grams (a millilitre counts as a gram).
#[derive(Clone, Debug, PartialEq)]
pub struct Measure {
    pub code: String,
    pub measure: String,
    pub grams: f64,
}

/// The rows of a text of separated fields, where a field may stand in
/// double quotes (and then hold the separator, a line break, or a quote
/// written twice). Empty lines are left out.
pub fn rows(text: &str, separator: char) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            c if c == separator && !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            c => field.push(c),
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.is_empty()) {
        rows.push(row);
    }
    rows
}

/// "76,2" or "128" as a number; empty (not measured) is `None`.
fn number(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// Where the column whose heading begins with `heading` is.
fn column(head: &[String], heading: &str) -> Res<usize> {
    head.iter()
        .position(|h| h.trim().starts_with(heading))
        .ok_or_else(|| format!("The file has no column \"{heading}\"."))
}

/// NEVO's foods and its version as the file names it ("NEVO-Online 2025
/// 9.0"). The columns are found by their headings, so a later version
/// that adds or moves columns still reads.
pub fn nevo(text: &str) -> Res<(String, Vec<NevoFood>)> {
    let rows = rows(text, '|');
    let Some((head, foods)) = rows.split_first() else {
        return Err("The NEVO file is empty.".into());
    };
    let at = |heading: &str| column(head, heading);
    let (code, dutch, english, synonym) = (
        at("NEVO-code")?,
        at("Voedingsmiddelnaam")?,
        at("Engelse naam")?,
        at("Synoniem")?,
    );
    let (kcal, protein, fat, carbs, fibre) = (
        at("ENERCC (kcal)")?,
        at("PROT (g)")?,
        at("FAT (g)")?,
        at("CHO (g)")?,
        at("FIBT (g)")?,
    );
    let mut version = String::new();
    let mut found = Vec::new();
    for row in foods {
        let cell = |i: usize| row.get(i).map_or("", |f| f.trim());
        if cell(code).is_empty() || cell(dutch).is_empty() {
            continue;
        }
        if version.is_empty() {
            version = cell(0).to_owned();
        }
        found.push(NevoFood {
            product: Product {
                source: "nevo".into(),
                code: cell(code).to_owned(),
                name: cell(dutch).to_owned(),
                brand: String::new(),
                kcal: number(cell(kcal)),
                protein: number(cell(protein)),
                carbs: number(cell(carbs)),
                fat: number(cell(fat)),
                fibre: number(cell(fibre)),
                serving_g: None,
                pack_g: None,
                shops: String::new(),
            },
            search: format!("{} {} {}", cell(dutch), cell(english), cell(synonym)).to_lowercase(),
        });
    }
    if found.is_empty() {
        return Err("The NEVO file has no foods in it.".into());
    }
    Ok((version, found))
}

/// The words of a food's name as both tables would write them: NEVO
/// shortens "met", "zonder", "gemiddeld" and "van" to a letter or three.
fn name_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "m" => "met",
            "z" => "zonder",
            "gem" => "gemiddeld",
            "v" => "van",
            other => other,
        })
        .map(str::to_owned)
        .collect()
}

/// Portie-online's measures of the NEVO foods, from the texts of its
/// lists. Portie-online hangs several of its products on one NEVO code,
/// the nearest food in composition, which need not be the same thing to
/// weigh (frogs' legs on "Kipfilet rauw"). One product speaks for a code:
/// the one called as NEVO calls the food, else the one whose name shares
/// the most words with it, else the first.
pub fn measures<'a>(texts: impl IntoIterator<Item = &'a str>) -> Res<Vec<Measure>> {
    // (product, NEVO name, measure) in the order of the lists
    let mut all: Vec<(String, String, Measure)> = Vec::new();
    for text in texts {
        let rows = rows(text, ';');
        let Some((head, lines)) = rows.split_first() else {
            continue;
        };
        let at = |heading: &str| column(head, heading);
        let (product, code, name, measure, amount) = (
            at("Productnaam")?,
            at("NEVO-code")?,
            at("NEVO-naam")?,
            at("Maat")?,
            at("Hoeveelheid")?,
        );
        for row in lines {
            let cell = |i: usize| row.get(i).map_or("", |f| f.trim());
            let Some(grams) = number(cell(amount)).filter(|g| *g > 0.0 && *g <= 5000.0) else {
                continue;
            };
            if cell(code).is_empty() || cell(measure).is_empty() {
                continue;
            }
            all.push((
                cell(product).to_owned(),
                cell(name).to_owned(),
                Measure {
                    code: cell(code).to_owned(),
                    measure: cell(measure).to_lowercase(),
                    grams,
                },
            ));
        }
    }
    // The product that speaks for each code.
    let mut speaks: std::collections::HashMap<String, (u8, usize, String)> =
        std::collections::HashMap::new();
    for (product, name, m) in &all {
        let (ours, theirs) = (name_words(name), name_words(product));
        let shared = ours.iter().filter(|w| theirs.contains(w)).count();
        let same = u8::from(product.eq_ignore_ascii_case(name));
        // Shared words in a thousand of all the words of both names.
        let alike = shared * 1000 / (ours.len() + theirs.len() - shared).max(1);
        match speaks.get_mut(&m.code) {
            Some(best) if (same, alike) > (best.0, best.1) => {
                *best = (same, alike, product.clone());
            }
            Some(_) => {}
            None => {
                speaks.insert(m.code.clone(), (same, alike, product.clone()));
            }
        }
    }
    let mut found: Vec<Measure> = Vec::new();
    for (product, _, m) in all {
        if speaks.get(&m.code).is_some_and(|best| best.2 == product)
            && !found
                .iter()
                .any(|f| f.code == m.code && f.measure == m.measure)
        {
            found.push(m);
        }
    }
    Ok(found)
}

/// How plain a measure is, the plainest first: one word ("stuks",
/// "snee", "kopje"), then the middle size ("stuks middel (zonder
/// schil)", "stuks enkel"); and of those the one of what is eaten,
/// without the skin, the core or the bone, as NEVO's figures are. `None`
/// for a size or a sort of its own ("stuks groot", "plakje met
/// kaasschaaf"), which only an estimate can point at.
fn plain(measure: &str) -> Option<(u8, u8)> {
    let words: Vec<&str> = measure
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let middle = words
        .iter()
        .any(|w| matches!(*w, "middel" | "gemiddeld" | "medium" | "enkel"));
    let size = if !measure.contains(' ') {
        0
    } else if middle {
        1
    } else {
        return None;
    };
    let eaten = if words.contains(&"zonder") {
        0
    } else if words.contains(&"met") {
        2
    } else {
        1
    };
    Some((size, eaten))
}

/// What one `unit` of a food weighs by its `measures` (measure, grams).
/// The plain measure of the unit ("stuks" for a piece) when the food has
/// one; `guess`, what one was estimated to weigh, chooses otherwise: a
/// plain measure more than twice the estimate or less than half of it is
/// of something else (a whole bar where a square was eaten), and then
/// the measure nearest the estimate is taken ("stuks dubbel" for a
/// double chicken breast), or none when none is near. The weight is
/// always one of the table's own.
pub fn weight_of(unit: &str, measures: &[(String, f64)], guess: Option<f64>) -> Option<f64> {
    let (_, begins) = MEASURES.iter().find(|(key, _)| *key == unit)?;
    // (which beginning, measure, grams) of the measures the unit goes by
    let family: Vec<(usize, &str, f64)> = measures
        .iter()
        .filter_map(|(name, grams)| {
            let at = begins.iter().position(|b| name.starts_with(b))?;
            Some((at, name.as_str(), *grams))
        })
        .collect();
    let plainest = family
        .iter()
        .filter_map(|(at, name, grams)| Some(((plain(name)?, *at, name.len(), *name), *grams)))
        .min_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, grams)| grams);
    let Some(guess) = guess.filter(|g| *g > 0.0) else {
        return plainest;
    };
    let apart = |grams: f64| (grams / guess).max(guess / grams);
    if let Some(grams) = plainest.filter(|g| apart(*g) <= NEAR) {
        return Some(grams);
    }
    family
        .iter()
        .filter(|(_, _, grams)| apart(*grams) <= NEAR)
        .min_by(|a, b| {
            apart(a.2)
                .total_cmp(&apart(b.2))
                .then_with(|| (a.1.len(), a.1).cmp(&(b.1.len(), b.1)))
        })
        .map(|(_, _, grams)| *grams)
}

/// "NEVO-Online 2025 9.0" as the reference the RIVM asks for.
pub fn nevo_credit(version: &str) -> String {
    let parts: Vec<&str> = version.split_whitespace().collect();
    let number = match parts.as_slice() {
        [.., year, version] => format!(" version {year}/{version}"),
        _ => String::new(),
    };
    format!("Based on data from NEVO online{number}, RIVM, Bilthoven and other data sources")
}

/// "2026/2.0" as the reference the RIVM asks for.
pub fn portie_credit(version: &str) -> String {
    let version = version.trim();
    if version.is_empty() {
        "Portie-online, RIVM, Bilthoven".to_owned()
    } else {
        format!("Portie-online versie {version}, RIVM, Bilthoven")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_cut_at_the_separator_outside_quotes() {
        let text = "\u{feff}\"a\";\"b;c\";\"say \"\"hi\"\"\"\r\n\r\n1;;\"two\nlines\"\n";
        assert_eq!(
            rows(text, ';'),
            [vec!["a", "b;c", "say \"hi\""], vec!["1", "", "two\nlines"]]
        );
        assert!(rows("", '|').is_empty());
    }

    const NEVO: &str = "\"NEVO-versie/NEVO-version\"|\"Voedingsmiddelgroep\"|\"Food group\"|\"NEVO-code\"|\"Voedingsmiddelnaam/Dutch food name\"|\"Engelse naam/Food name\"|\"Synoniem\"|\"Hoeveelheid/Quantity\"|\"ENERCJ (kJ)\"|\"ENERCC (kcal)\"|\"PROT (g)\"|\"PROTPL (g)\"|\"FAT (g)\"|\"CHO (g)\"|\"FIBT (g)\"\n\
        Test-Online 2025 9.0|Eieren|Eggs|84|Ei gekookt|Egg boiled|Eieren gekookt|per 100g|\"535\"|\"128\"|\"12,3\"|\"0\"|\"8,8\"|\"0\"|\n\
        Test-Online 2025 9.0|Fruit|Fruits|151|Banaan|Banana|Bananen|per 100g|\"391\"|\"92\"|\"1,1\"|\"1,1\"|\"0,3\"|\"20\"|\"1,9\"\n\
        Test-Online 2025 9.0|Fruit|Fruits||No code|||per 100g|||||||\n";

    #[test]
    fn nevo_is_read_by_its_headings() {
        let (version, foods) = nevo(NEVO).unwrap();
        assert_eq!(version, "Test-Online 2025 9.0");
        assert_eq!(foods.len(), 2);
        assert_eq!(
            foods[0].product,
            Product {
                source: "nevo".into(),
                code: "84".into(),
                name: "Ei gekookt".into(),
                kcal: Some(128.0),
                protein: Some(12.3),
                carbs: Some(0.0),
                fat: Some(8.8),
                // Not measured is not nothing.
                fibre: None,
                ..Product::default()
            }
        );
        assert_eq!(foods[1].search, "banaan banana bananen");
        assert!(nevo("a|b\n1|2\n").is_err());
        assert!(nevo("").is_err());
    }

    #[test]
    fn measures_keep_the_nevo_foods_own_and_weigh_a_unit() {
        let head = "\"Productnaam\";\"NEVO-code\";\"NEVO-naam\";\"Maat\";\"Hoeveelheid\";\"Eenheid\";\"Maat-Toelichting\"\r\n";
        let first = format!(
            "{head}\"Ei gevuld\";\"\";\"\";\"stuks\";\"34\";\"gram\";\"\"\r\n\
            \"Ei scharrel\";\"84\";\"Ei gekookt\";\"Stuks\";\"55\";\"gram\";\"\"\r\n\
            \"Ei gekookt\";\"84\";\"Ei gekookt\";\"stuks\";\"50\";\"gram\";\"\"\r\n\
            \"Ei gekookt\";\"84\";\"Ei gekookt\";\"plakje\";\"7\";\"gram\";\"\"\r\n\
            \"Ei gekookt\";\"84\";\"Ei gekookt\";\"stuks large (L)\";\"60\";\"gram\";\"\"\r\n\
            \"Banaan\";\"151\";\"Banaan\";\"stuks groot (zonder schil)\";\"165\";\"gram\";\"\"\r\n\
            \"Banaan\";\"151\";\"Banaan\";\"stuks middel (met schil)\";\"186\";\"gram\";\"\"\r\n\
            \"Banaan\";\"151\";\"Banaan\";\"stuks middel (zonder schil)\";\"130\";\"gram\";\"\"\r\n\
            \"Banaan\";\"151\";\"Banaan\";\"niets\";\"\";\"gram\";\"\"\r\n"
        );
        // Another list: frogs' legs hang on the chicken's code, and the
        // potato is spelled out where NEVO shortens.
        let second = format!(
            "{head}\"Kikkerbillen rauw\";\"1634\";\"Kipfilet rauw\";\"stuks\";\"15\";\"gram\";\"\"\r\n\
            \"Kipfilet rauw\";\"1634\";\"Kipfilet rauw\";\"stuks enkel\";\"125\";\"gram\";\"\"\r\n\
            \"Kipfilet rauw\";\"1634\";\"Kipfilet rauw\";\"stuks dubbel\";\"250\";\"gram\";\"\"\r\n\
            \"Krieltjes rauw\";\"1\";\"Aardappelen z schil rauw gem\";\"stuks\";\"30\";\"gram\";\"\"\r\n\
            \"Aardappelen rauw zonder schil gemiddeld\";\"1\";\"Aardappelen z schil rauw gem\";\"stuks\";\"70\";\"gram\";\"\"\r\n\
            \"Melk\";\"286\";\"Melk\";\"kopje\";\"125\";\"ml\";\"\"\r\n\
            \"Melk\";\"286\";\"Melk\";\"beker/mok\";\"250\";\"ml\";\"\"\r\n\
            \"Reep\";\"9\";\"Reep\";\"stuks\";\"100\";\"gram\";\"\"\r\n"
        );
        let found = measures([first.as_str(), second.as_str()]).unwrap();
        // The food called as NEVO calls it speaks for the code.
        assert_eq!(
            found[0],
            Measure {
                code: "84".into(),
                measure: "stuks".into(),
                grams: 50.0
            }
        );
        let of = |code: &str| -> Vec<(String, f64)> {
            found
                .iter()
                .filter(|m| m.code == code)
                .map(|m| (m.measure.clone(), m.grams))
                .collect()
        };
        assert_eq!(of("84").len(), 3);
        assert_eq!(of("1"), [("stuks".to_owned(), 70.0)]);
        // The plain measure, also when the estimate is a little off.
        assert_eq!(weight_of("piece", &of("84"), None), Some(50.0));
        assert_eq!(weight_of("piece", &of("84"), Some(60.0)), Some(50.0));
        assert_eq!(weight_of("slice", &of("84"), None), Some(7.0));
        // The middle size of what is eaten.
        assert_eq!(weight_of("piece", &of("151"), None), Some(130.0));
        assert_eq!(weight_of("glass", &of("151"), None), None);
        assert_eq!(weight_of("g", &of("151"), None), None);
        // The single breast, not the frogs' legs; the double one when
        // the estimate says so.
        assert_eq!(weight_of("piece", &of("1634"), None), Some(125.0));
        assert_eq!(weight_of("piece", &of("1634"), Some(150.0)), Some(125.0));
        assert_eq!(weight_of("piece", &of("1634"), Some(280.0)), Some(250.0));
        // A Dutch cup, and a mug when that is what was meant.
        assert_eq!(weight_of("cup", &of("286"), Some(240.0)), Some(125.0));
        assert_eq!(weight_of("cup", &of("286"), Some(300.0)), Some(250.0));
        // A square of a bar is not the bar: the table stays out of it.
        assert_eq!(weight_of("piece", &of("9"), Some(8.0)), None);
        assert!(measures(["a;b\n1;2\n"]).is_err());
    }

    #[test]
    fn the_sources_are_named_as_the_rivm_asks() {
        assert_eq!(
            nevo_credit("NEVO-Online 2025 9.0"),
            "Based on data from NEVO online version 2025/9.0, RIVM, Bilthoven and other data sources"
        );
        assert_eq!(
            portie_credit(" 2026/2.0\n"),
            "Portie-online versie 2026/2.0, RIVM, Bilthoven"
        );
        assert_eq!(portie_credit(""), "Portie-online, RIVM, Bilthoven");
    }

    /// The real files, when `MOVE_RIVM_DIR` points at a folder holding
    /// them (they are not in the repository).
    #[test]
    fn the_real_files_read() {
        let Some(dir) = std::env::var_os("MOVE_RIVM_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let text = std::fs::read_to_string(dir.join("NEVO2025_v9.0.csv")).unwrap();
        let (version, foods) = nevo(&text).unwrap();
        assert_eq!(version, "NEVO-Online 2025 9.0");
        assert!(foods.len() > 2000);
        let egg = foods.iter().find(|f| f.product.code == "84").unwrap();
        assert_eq!(
            (egg.product.kcal, egg.product.protein),
            (Some(128.0), Some(12.3))
        );
        let mut texts = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("portie-maten-") && name.ends_with(".csv") {
                texts.push(std::fs::read_to_string(path).unwrap());
            }
        }
        let all = measures(texts.iter().map(String::as_str)).unwrap();
        assert!(all.len() > 5000);
        let of = |code: &str| -> Vec<(String, f64)> {
            all.iter()
                .filter(|m| m.code == code)
                .map(|m| (m.measure.clone(), m.grams))
                .collect()
        };
        // An egg, a banana and an apple without what is not eaten, a
        // slice of wholemeal bread, a glass of milk, a spoon of peanut
        // butter, a single chicken breast and a double one.
        assert_eq!(weight_of("piece", &of("84"), Some(60.0)), Some(50.0));
        assert_eq!(weight_of("piece", &of("151"), None), Some(130.0));
        assert_eq!(weight_of("piece", &of("875"), None), Some(135.0));
        assert_eq!(weight_of("slice", &of("246"), None), Some(35.0));
        assert_eq!(weight_of("glass", &of("286"), None), Some(200.0));
        assert_eq!(weight_of("spoon", &of("455"), None), Some(20.0));
        assert_eq!(weight_of("piece", &of("1634"), None), Some(125.0));
        assert_eq!(weight_of("piece", &of("1634"), Some(280.0)), Some(250.0));
    }
}
