use super::SELECTORS;
use std::collections::BTreeSet;

pub(super) fn check_manifest(text: &str) -> Result<(), String> {
    let manifest: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let package = manifest
        .get("package")
        .and_then(toml::Value::as_table)
        .ok_or("missing package")?;
    if package.get("name").and_then(toml::Value::as_str) != Some("vb_runtime")
        || ["build", "links", "autolib"]
            .iter()
            .any(|k| package.contains_key(*k))
        || [
            "lib",
            "bin",
            "example",
            "bench",
            "test",
            "build-dependencies",
        ]
        .iter()
        .any(|k| manifest.contains_key(*k))
    {
        return Err("runtime build targets or build script changed".into());
    }
    let target: toml::Table = r#"['cfg(kani)'.dependencies]
kani_support = { path = "../kani_support" }"#
        .parse()
        .map_err(|e: toml::de::Error| e.to_string())?;
    if manifest.get("target").and_then(toml::Value::as_table) != Some(&target) {
        return Err("runtime Kani dependency matrix changed".into());
    }
    let features = manifest
        .get("features")
        .and_then(toml::Value::as_table)
        .ok_or("missing features")?;
    let expected: BTreeSet<_> = SELECTORS
        .iter()
        .copied()
        .chain(["default", "test-util"])
        .collect();
    if features.keys().map(String::as_str).collect::<BTreeSet<_>>() != expected
        || !features
            .values()
            .all(|v| v.as_array().is_some_and(Vec::is_empty))
    {
        return Err("selector names or dependency edges changed".into());
    }
    for section in ["dependencies", "dev-dependencies"] {
        if let Some(deps) = manifest.get(section).and_then(toml::Value::as_table)
            && deps.iter().any(|(name, dep)| {
                name == "kani_support"
                    || dep.get("package").and_then(toml::Value::as_str) == Some("kani_support")
                    || dep.get("path").and_then(toml::Value::as_str) == Some("../kani_support")
            })
        {
            return Err(format!("unconditional Kani dependency in {section}"));
        }
        if let Some(deps) = manifest.get(section).and_then(toml::Value::as_table)
            && deps
                .values()
                .any(|dep| dep.get("optional").and_then(toml::Value::as_bool) == Some(true))
        {
            return Err(format!("optional runtime dependency in {section}"));
        }
    }
    Ok(())
}
