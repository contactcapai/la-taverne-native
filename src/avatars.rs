//! The painted portraits, one per race, class and sex. The six oldest have no sex in their name:
//! five men and the Éolide shaman woman. Portraits generated with ChatGPT (see docs).
pub struct Avatar {
    race: &'static str,
    class: &'static str,
    female: bool,
    pub key: &'static str,
    pub bytes: &'static [u8],
}
macro_rules! avatar {
    ($race:literal, $class:literal, $female:literal, $file:literal) => {
        Avatar {
            race: $race,
            class: $class,
            female: $female,
            key: $file,
            bytes: include_bytes!(concat!("../assets/avatars/", $file, ".jpg")),
        }
    };
}
pub const ALL: &[Avatar] = &[
    avatar!("eolide", "shaman", true, "eolide-shaman"),
    avatar!("orc", "hunter", true, "orc-hunter-female"),
    avatar!("orc", "hunter", false, "orc-hunter-male"),
    avatar!("orc", "rogue", true, "orc-rogue-female"),
    avatar!("orc", "rogue", false, "orc-rogue-male"),
    avatar!("orc", "shaman", true, "orc-shaman-female"),
    avatar!("orc", "shaman", false, "orc-shaman-male"),
    avatar!("orc", "warlock", false, "orc-warlock"),
    avatar!("orc", "warlock", true, "orc-warlock-female"),
    avatar!("orc", "warrior", false, "orc-warrior"),
    avatar!("orc", "warrior", true, "orc-warrior-female"),
    avatar!("tauren", "druid", false, "tauren-druid"),
    avatar!("tauren", "druid", true, "tauren-druid-female"),
    avatar!("tauren", "hunter", true, "tauren-hunter-female"),
    avatar!("tauren", "hunter", false, "tauren-hunter-male"),
    avatar!("tauren", "shaman", true, "tauren-shaman-female"),
    avatar!("tauren", "shaman", false, "tauren-shaman-male"),
    avatar!("tauren", "warrior", true, "tauren-warrior-female"),
    avatar!("tauren", "warrior", false, "tauren-warrior-male"),
    avatar!("troll", "hunter", false, "troll-hunter"),
    avatar!("troll", "hunter", true, "troll-hunter-female"),
    avatar!("troll", "mage", true, "troll-mage-female"),
    avatar!("troll", "mage", false, "troll-mage-male"),
    avatar!("troll", "priest", true, "troll-priest-female"),
    avatar!("troll", "priest", false, "troll-priest-male"),
    avatar!("troll", "rogue", true, "troll-rogue-female"),
    avatar!("troll", "rogue", false, "troll-rogue-male"),
    avatar!("troll", "shaman", true, "troll-shaman-female"),
    avatar!("troll", "shaman", false, "troll-shaman-male"),
    avatar!("troll", "warrior", true, "troll-warrior-female"),
    avatar!("troll", "warrior", false, "troll-warrior-male"),
    avatar!("undead", "mage", true, "undead-mage-female"),
    avatar!("undead", "mage", false, "undead-mage-male"),
    avatar!("undead", "paladin", false, "undead-paladin-male"),
    avatar!("undead", "priest", true, "undead-priest-female"),
    avatar!("undead", "priest", false, "undead-priest-male"),
    avatar!("undead", "rogue", false, "undead-rogue"),
    avatar!("undead", "rogue", true, "undead-rogue-female"),
    avatar!("undead", "warlock", true, "undead-warlock-female"),
    avatar!("undead", "warlock", false, "undead-warlock-male"),
    avatar!("undead", "warrior", true, "undead-warrior-female"),
    avatar!("undead", "warrior", false, "undead-warrior-male"),
];
impl Avatar {
    /// « Troll · Chasseur · femme », for the tooltip of the portrait picker.
    pub fn label(&self) -> String {
        let race = match self.race {
            "orc" => "Orc",
            "tauren" => "Tauren",
            "troll" => "Troll",
            "undead" => "Mort-vivant",
            _ => "Éolide",
        };
        let class = match self.class {
            "warrior" => "Guerrier",
            "paladin" => "Paladin",
            "hunter" => "Chasseur",
            "rogue" => "Voleur",
            "priest" => "Prêtre",
            "shaman" => "Chaman",
            "mage" => "Mage",
            "warlock" => "Démoniste",
            _ => "Druide",
        };
        format!("{race} · {class} · {}", if self.female { "femme" } else { "homme" })
    }
    /// The six first portraits travel by name; every client and the server know them.
    pub fn known_by_name(&self) -> bool {
        !self.key.ends_with("-male") && !self.key.ends_with("-female")
    }
}
/// The game's race, as its language-independent token or its French name of either gender.
fn race(name: &str) -> Option<(&'static str, bool)> {
    Some(match name.to_lowercase().as_str() {
        "orc" => ("orc", false),
        "orque" => ("orc", true),
        "tauren" => ("tauren", false),
        "taurène" => ("tauren", true),
        "troll" => ("troll", false),
        "trollesse" => ("troll", true),
        "scourge" | "undead" | "mort-vivant" => ("undead", false),
        "morte-vivante" => ("undead", true),
        "éolide" | "eolide" => ("eolide", false),
        _ => return None,
    })
}
fn class(name: &str) -> Option<(&'static str, bool)> {
    Some(match name.to_lowercase().as_str() {
        "warrior" | "guerrier" => ("warrior", false),
        "guerrière" => ("warrior", true),
        "paladin" => ("paladin", false),
        "hunter" | "chasseur" => ("hunter", false),
        "chasseresse" | "chasseuse" => ("hunter", true),
        "rogue" | "voleur" => ("rogue", false),
        "voleuse" => ("rogue", true),
        "priest" | "prêtre" => ("priest", false),
        "prêtresse" => ("priest", true),
        "shaman" | "chaman" => ("shaman", false),
        "chamane" => ("shaman", true),
        "mage" => ("mage", false),
        "warlock" | "démoniste" => ("warlock", false),
        "druid" | "druide" => ("druid", false),
        "druidesse" => ("druid", true),
        _ => return None,
    })
}
/// The portrait of a character: its own sex when painted, else the other one. `sex` is the
/// game's (2 man, 3 woman); without it a feminine French name is enough.
pub fn find(race_name: &str, class_name: &str, sex: Option<u8>) -> Option<&'static Avatar> {
    let (r, race_female) = race(race_name)?;
    let (c, class_female) = class(class_name)?;
    let female = match sex {
        Some(3) => true,
        Some(2) => false,
        _ => race_female || class_female,
    };
    let of = |female: bool| ALL.iter().find(|a| a.race == r && a.class == c && a.female == female);
    of(female).or_else(|| of(!female))
}
/// Key of the portrait in the textures, « emblem » when none fits.
pub fn key(race_name: &str, class_name: &str, sex: Option<u8>) -> &'static str {
    find(race_name, class_name, sex).map_or("emblem", |a| a.key)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portraits_follow_race_class_and_sex() {
        assert_eq!(key("Orc", "Guerrier", None), "orc-warrior");
        assert_eq!(key("Orc", "WARRIOR", Some(3)), "orc-warrior-female");
        assert_eq!(key("Orque", "Guerrière", None), "orc-warrior-female");
        assert_eq!(key("Scourge", "PALADIN", Some(2)), "undead-paladin-male");
        // Only the man is painted: the woman borrows it rather than the emblem.
        assert_eq!(key("Scourge", "PALADIN", Some(3)), "undead-paladin-male");
        assert_eq!(key("Mort-vivant", "Voleur", Some(3)), "undead-rogue-female");
        assert_eq!(key("Éolide", "Chaman", Some(2)), "eolide-shaman");
        assert_eq!(key("Tauren", "Mage", None), "emblem");
        assert_eq!(key("Humain", "Guerrier", None), "emblem");
    }
    #[test]
    fn every_portrait_is_a_distinct_readable_image() {
        let mut keys = std::collections::BTreeSet::new();
        for a in ALL {
            assert!(keys.insert(a.key), "{}", a.key);
            assert!(a.bytes.starts_with(&[0xff, 0xd8]), "{}", a.key);
        }
        assert_eq!(ALL.len(), 42);
    }
}
