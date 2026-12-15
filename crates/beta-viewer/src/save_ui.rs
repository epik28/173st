use crate::*;
/// Build the bounded player save state from live viewer state. The
/// controller position is the feet point; the saved `Pos` is the eye point
/// (`feet.y + (double) 1.62f`, exactly as native `sn.d` writes it).
pub(crate) fn viewer_player_save_state(
    feet: [f64; 3],
    health: i16,
    air: i32,
    fire: i32,
    inventory: &Inventory,
) -> beta_viewer::player_inventory_save::PlayerSaveState {
    let clamp = |value: i32| value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    beta_viewer::player_inventory_save::PlayerSaveState {
        position: beta_viewer::player_inventory_save::saved_eye_position(feet),
        health,
        air: clamp(air),
        fire: clamp(fire),
        inventory: inventory.clone(),
    }
}
/// Re-hash the source world files (a Prism save or a viewer-created world)
/// against the pins taken when the snapshot was made. Read-only: any mismatch
/// aborts the save before a single byte is written anywhere.
pub(crate) fn verify_source_pins(
    source_world: &std::path::Path,
    pins: &[loader::PreviewSourcePin],
) -> Result<(), String> {
    use sha2::Digest as _;
    if pins.is_empty() {
        return Err("no source pins recorded for this world".to_owned());
    }
    for pin in pins {
        if pin.name.is_empty() || pin.name.contains('/') || pin.name.contains('\\') {
            return Err(format!("unsafe source pin name {:?}", pin.name));
        }
        let path = if pin.name == "level.dat" {
            source_world.join(&pin.name)
        } else {
            source_world.join("region").join(&pin.name)
        };
        let bytes =
            fs::read(&path).map_err(|error| format!("read source {}: {error}", path.display()))?;
        let digest = format!("{:x}", sha2::Sha256::digest(&bytes));
        if bytes.len() != pin.size || digest != pin.sha256 {
            return Err(format!(
                "source world changed since snapshot ({}); refusing to save",
                pin.name
            ));
        }
    }
    Ok(())
}
/// Parse a snapshot region file name (`r.<x>.<z>.mcr`) into region coords.
pub(crate) fn parse_region_coords(name: &str) -> Option<(i32, i32)> {
    let body = name.strip_prefix("r.")?.strip_suffix(".mcr")?;
    let (x, z) = body.split_once('.')?;
    Some((x.parse().ok()?, z.parse().ok()?))
}
pub(crate) fn save_level_long(
    root: &beta_core::nbt::NamedTag,
    name: &'static str,
) -> Result<i64, String> {
    let fields = beta_core::save::level_data_fields(root).map_err(|error| error.to_string())?;
    match beta_core::save::compound_field(fields, name).map_err(|error| error.to_string())? {
        beta_core::nbt::Tag::Long(value) => Ok(*value),
        _ => Err(format!("Data.{name} is not a Long")),
    }
}
