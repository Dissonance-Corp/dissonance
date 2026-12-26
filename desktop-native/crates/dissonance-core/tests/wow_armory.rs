//! The Armory answer as the server sends it (a real `GET /api/users/:id/wow-armory`
//! response, `fixtures/wow_armory.json`) reads into the model.

use dissonance_core::models::ArmoryCharacter;

#[derive(serde::Deserialize)]
struct Wrapped {
    data: ArmoryCharacter,
}

#[test]
fn reads_a_real_armory_answer() {
    let w: Wrapped = serde_json::from_str(include_str!("fixtures/wow_armory.json")).expect("armory json");
    let c = w.data;
    assert_eq!((c.name.as_str(), c.surname.as_str(), c.level), ("Vixi", "Maria", 13));
    assert_eq!((c.class_enum.as_str(), c.faction.as_str()), ("DRUID", "HORDE"));
    assert_eq!(c.ruleset.as_deref(), Some("JxJ"));
    assert!(c.render.foreground.as_deref().is_some_and(|u| u.starts_with("https://render.worldofwarcraft.com/")));
    assert_eq!(c.items.len(), 8);
    let back = c.items.iter().find(|i| i.slot == "BACK").expect("cloak");
    assert_eq!(back.quality, "COMMON");
    assert_eq!(back.sell_price.as_ref().map(|p| p.copper.as_str()), Some("34"));
    assert_eq!(c.specs.len(), 1);
    assert_eq!(c.professions.primaries.len(), 2);
    assert!(c.pvp.is_some());
}

#[test]
fn an_older_cached_answer_still_reads() {
    // Saved before the tabs existed: no specs, professions or pvp.
    let c: ArmoryCharacter = serde_json::from_str(r#"{"name":"Vixi","level":13,"items":[]}"#).unwrap();
    assert!(c.specs.is_empty() && c.professions.primaries.is_empty() && c.pvp.is_none());
}
