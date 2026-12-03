use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use deadlock_data::{Error, Result, sha256};
use deadlock_guides::{HeroBuildCatalog, ImbueTarget, build_hero_presentation};
use deadlock_steam::{encode_hero_build, wrap_hero_build};

pub fn check_imbue_encoding() -> Result<()> {
    let catalog: HeroBuildCatalog = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/imbue-catalog.json"
    ))?;
    catalog.validate()?;
    let root = tempfile::tempdir()?;
    let path = root.path().join("hero-builds.json");
    catalog.write(&path)?;
    let restored = HeroBuildCatalog::read(&path)?;
    if catalog != restored {
        return Err(Error::new(
            "Catalog serialization changed the imbue targets",
        ));
    }
    let build = catalog
        .heroes
        .first()
        .ok_or_else(|| Error::new("Imbue fixture has no hero"))?;
    let presentation =
        build_hero_presentation(build, &catalog, &sha256(b"imbue fixture"), "Reference")?;
    let bytes = encode_hero_build(&presentation, 1, 7, 1)?;
    let wrapped = wrap_hero_build(bytes)?;
    let reference = STANDARD
        .decode(include_str!("../../../../tests/fixtures/imbue-steam-build.pb.b64").trim())
        .map_err(|error| Error::new(format!("Cannot decode the Steam build reference: {error}")))?;
    if wrapped != reference {
        return Err(Error::new(
            "Steam encoding differs from the native imbue reference",
        ));
    }
    check_invalid_catalogs(&catalog)
}

fn check_invalid_catalogs(catalog: &HeroBuildCatalog) -> Result<()> {
    for (ability_id, matches, observations) in [
        (0, 30, 40),
        (999, 30, 40),
        (101, 19, 19),
        (101, 20, 40),
        (101, 21, 20),
    ] {
        let mut invalid = catalog.clone();
        invalid.heroes[0].core[0].imbue_target = Some(ImbueTarget {
            ability_id,
            matches,
            observations,
        });
        if invalid.validate().is_ok() {
            return Err(Error::new(
                "Catalog accepted an invalid native imbue target",
            ));
        }
    }
    let mut old = catalog.clone();
    old.schema_version = 3;
    if old.validate().is_ok() {
        return Err(Error::new(
            "Catalog accepted the schema without imbue selection",
        ));
    }
    Ok(())
}
