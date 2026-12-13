use super::{release_digest, stage_release_files};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{fs, path::Path};

// Local practice copies retain node/point IDs. Only rewrite file references,
// never text, callbacks or formulas that happen to contain a resource path.
fn rebase(value: &mut Value, old: &str, new: &Path) -> Result<()> {
    match value {
        Value::Array(items) => {
            for item in items {
                rebase(item, old, new)?
            }
        }
        Value::Object(map) => {
            for (key, field) in map {
                if key == "filePath" {
                    if let Some(s) = field.as_str() {
                        let plain = s.replace('\\', "/");
                        let end = old.len();
                        ensure!(plain.get(..end).is_some_and(|p|p.eq_ignore_ascii_case(old))&&plain.as_bytes().get(end)==Some(&b'/'),"The Studio design refers to an outside source. Rescan the script before copying.");
                        let rel = Path::new(&plain[end + 1..]);
                        ensure!(
                            rel.components()
                                .all(|c| matches!(c, std::path::Component::Normal(_))),
                            "Unexpected source path in the Studio design."
                        );
                        *field = Value::String(
                            new.join(rel)
                                .to_string_lossy()
                                .replace('/', std::path::MAIN_SEPARATOR_STR),
                        );
                    }
                } else {
                    rebase(field, old, new)?
                }
            }
        }
        _ => (),
    }
    Ok(())
}
fn design(script: &Path) -> Result<Option<Vec<u8>>> {
    let root = script.join(".scout");
    if !root.try_exists()? {
        return Ok(None);
    }
    ensure!(
        root.symlink_metadata()?.is_dir() && root.canonicalize()?.starts_with(script),
        "Unexpected Studio folder."
    );
    let file = root.join("studio.json");
    if !file.try_exists()? {
        return Ok(None);
    }
    let meta = file.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= 32 * 1024 * 1024,
        "Expected a regular Studio design under 32 MB."
    );
    Ok(Some(fs::read(file)?))
}

pub fn create(target: &Path, parent: &Path, expected: &str) -> Result<String> {
    let script = target.canonicalize()?;
    let destination = parent.canonicalize()?;
    ensure!(
        destination.is_dir() && !destination.starts_with(&script),
        "Choose a folder outside the original script."
    );
    ensure!(
        !destination
            .ancestors()
            .any(|d| d.join("server.cfg").exists()
                || d.join("fxmanifest.lua").exists()
                || d.file_name()
                    .is_some_and(|s| s.eq_ignore_ascii_case("resources"))),
        "Choose a separate folder outside server and resource folders."
    );
    ensure!(
        script.join("fxmanifest.lua").symlink_metadata()?.is_file(),
        "Choose a single resource with fxmanifest.lua."
    );
    ensure!(
        expected == release_digest(&script, &script)?,
        "Source files changed. Review the copy again."
    );
    let data = design(&script)?;
    let wrapper = tempfile::Builder::new()
        .prefix("Scout-practice-")
        .tempdir_in(&destination)?;
    let copy = wrapper
        .path()
        .join(script.file_name().context("Missing resource name")?);
    fs::create_dir(&copy)?;
    stage_release_files(&script, &copy)?;
    let display = copy
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    if let Some(raw) = data.as_ref() {
        let mut doc: Value = serde_json::from_slice(raw)
            .context("Read the original Studio design before making a copy.")?;
        let old = script
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/");
        rebase(&mut doc, &old, Path::new(&display))?;
        fs::create_dir(copy.join(".scout"))?;
        fs::write(
            copy.join(".scout/studio.json"),
            serde_json::to_vec_pretty(&doc)?,
        )?;
    }
    ensure!(
        expected == release_digest(&script, &copy)?
            && expected == release_digest(&script, &script)?
            && design(&script)? == data,
        "Files changed while preparing the copy. Review it again."
    );
    let _ = wrapper.keep();
    Ok(display)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_rebinds_only_sources_preserving_ids_and_runtime_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("server/resources/market");
        fs::create_dir_all(root.join(".scout"))?;
        fs::write(root.join("fxmanifest.lua"), "game 'rdr3'")?;
        fs::write(root.join("map.lua"), "-- test\n")?;
        fs::write(root.join(".env"), "private")?;
        fs::write(root.join(".scout/chat"), "private")?;
        let old = root.join("map.lua");
        let doc = serde_json::json!({"map":{"features":[{"id":"bakery","source":{"filePath":old},"name":old}]}});
        fs::write(root.join(".scout/studio.json"), serde_json::to_vec(&doc)?)?;
        let digest = release_digest(&root, &root)?;
        assert!(create(&root, root.parent().unwrap(), &digest).is_err());
        assert!(create(&root, tmp.path(), "stale").is_err());
        let path = create(&root, tmp.path(), &digest)?;
        let copy = Path::new(&path);
        assert!(copy.ends_with("market"));
        assert!(!copy.join(".env").exists() && !copy.join(".scout/chat").exists());
        let loaded: Value = serde_json::from_slice(&fs::read(copy.join(".scout/studio.json"))?)?;
        let item = &loaded["map"]["features"][0];
        assert_eq!(item["id"], "bakery");
        assert_eq!(item["name"], old.to_string_lossy().as_ref());
        assert_eq!(
            item["source"]["filePath"],
            copy.join("map.lua").to_string_lossy().as_ref()
        );
        fs::write(copy.join("map.lua"), "changed")?;
        assert_eq!(fs::read_to_string(root.join("map.lua"))?, "-- test\n");
        Ok(())
    }
}
