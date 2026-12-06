//! Prepare an external pack from locally supplied runtime data.
//!
//! Ports `tools/prepare_server_runtime.py` and the file inventory in `ow174/paths.py`.

#![forbid(unsafe_code)]

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

pub mod format;
mod graph_bundle;
mod npc_movers;
mod state_groups;
mod target_tags;

pub const LOBBY_RUNTIME_DATA: &[&str] = &[
    "schemas_174.json",
    "retail_templates.json",
    "extracted_items.json",
    "extracted_general_unlocks.json",
    "extracted_heroes.json",
    "extracted_maps.json",
    "resource_keys_174.json",
    "arcade_cards_174.json",
    "game_queues_174.json",
    "lobby_state_blob.key",
];
pub const MATCH_RUNTIME_DATA: &[&str] = &[
    "ai_spawners_174.json",
    "collision_keys_174.json",
    "collision_props_174.json",
    "combat_hurt_volumes.json",
    "combat_voice_174.json",
    "emote_aliases_174.json",
    "emote_blend_trees_174.json",
    "emote_durations_174.json",
    "emote_scalar_tracks_174.json",
    "game_graphs_174.json.gz",
    "game_heroes_174.json",
    "game_maps_174.json",
    "game_movers_174.json",
    "game_schemas_174.json",
    "game_stats_174.json",
    "greeting_durations_174.json",
    "map_environment_174.json",
    "player_voice_174.json",
    "statescript_codecs_174.json",
    "status_scripts_174.json",
    "voice_effects_174.json",
];
pub const BNET_DESCRIPTORS: &str = "bnet/descriptors.pb";
pub const JUNKENSTEIN_MAP_WORLD: &str = "data/junkenstein/junkenstein-map-world.json";
pub const JUNKENSTEIN_NPCS: &str = "data/junkenstein/junkenstein-npcs.json";
pub const COMBAT_HURT_VOLUMES: &str = "data/combat_hurt_volumes.json";
pub const WHEEL_EMOTE_ALIASES: &str = "data/emote_aliases_174.json";
pub const WHEEL_EMOTE_BLEND_TREES: &str = "data/emote_blend_trees_174.json";
pub const WHEEL_VOICE_EFFECTS: &str = "data/voice_effects_174.json";
pub const ACTOR_VOICE_CATALOG: &str = "data/player_voice_174.json";
pub const STATUS_SCRIPTS: &str = "data/status_scripts_174.json";
pub const COMBAT_VOICE_CATALOG: &str = "data/combat_voice_174.json";
pub const MAP_ENVIRONMENT: &str = "data/map_environment_174.json";
const REQUIRED_COLLISION: &[&str] = &[
    "collision/0688.col",
    "collision/0688.rays.col",
    "collision/06C9.col",
    "collision/06C9.rays.col",
];
const REQUIRED_JUNKENSTEIN: &[&str] = &[JUNKENSTEIN_MAP_WORLD, JUNKENSTEIN_NPCS];
const SIGNING_INPUT: &str = "data/lobby_state_blob.key";
const CONTENT_KEY_TABLE: &str = "data/resource_keys_174.json";
const MANIFEST_SCHEMA: &str = "orpheus-runtime-copy-v1";
const GRAPH_BUNDLE: &str = "data/game_graphs_174.json.gz";

/// Names of required inputs absent from a selected external runtime root.
pub fn missing_runtime_files(root: &Path, matches: bool, bnet: bool) -> Vec<String> {
    let match_files = if matches { MATCH_RUNTIME_DATA } else { &[] };
    let junkenstein_files = if matches { REQUIRED_JUNKENSTEIN } else { &[] };
    LOBBY_RUNTIME_DATA
        .iter()
        .chain(match_files)
        .map(|name| format!("data/{name}"))
        .chain(junkenstein_files.iter().map(|name| (*name).to_owned()))
        .chain(bnet.then(|| BNET_DESCRIPTORS.to_owned()))
        .filter(|name| !root.join(name).is_file())
        .collect()
}

/// Check all required files before opening the native server listeners.
pub fn check_practice_runtime(root: &Path) -> io::Result<()> {
    let mut missing = missing_runtime_files(root, true, true);
    for cache in REQUIRED_COLLISION {
        if !root.join(cache).is_file() {
            missing.push((*cache).into());
        }
    }
    let signing = root.join(SIGNING_INPUT);
    let invalid_signing = signing.is_file() && fs::metadata(signing)?.len() != 64;
    if missing.is_empty() && !invalid_signing {
        return Ok(());
    }

    let mut generated = Vec::new();
    let mut prepared = Vec::new();
    let mut restricted = Vec::new();
    for path in &missing {
        let group = match path.as_str() {
            SIGNING_INPUT | CONTENT_KEY_TABLE => &mut restricted,
            "data/schemas_174.json"
            | "data/game_schemas_174.json"
            | "data/retail_templates.json"
            | "data/statescript_codecs_174.json"
            | BNET_DESCRIPTORS => &mut prepared,
            _ => &mut generated,
        };
        group.push(path.as_str());
    }

    let mut report = String::from("Practice Range runtime preflight failed.");
    for (heading, files) in [
        ("Tool outputs from authorized local inputs", generated),
        ("Bring prepared research data", prepared),
        ("Blocked without restricted local inputs", restricted),
    ] {
        if !files.is_empty() {
            report.push_str(&format!("\n{heading}\n  {}", files.join("\n  ")));
        }
    }
    if invalid_signing {
        report.push_str("\nInvalid local signing input length. Expected exactly 64 bytes.");
    }
    report.push_str("\nSee data/README.md in the Rust checkout for the input checklist.");
    let kind = if missing.is_empty() {
        io::ErrorKind::InvalidData
    } else {
        io::ErrorKind::NotFound
    };
    Err(io::Error::new(kind, report))
}

#[derive(Debug)]
pub enum RuntimeError {
    Input(String),
    Io { path: PathBuf, source: io::Error },
    Manifest(serde_json::Error),
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(message) => f.write_str(message),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Manifest(error) => write!(f, "could not write the runtime manifest: {error}"),
        }
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Manifest(error) => Some(error),
            Self::Input(_) => None,
        }
    }
}

fn at<T>(path: &Path, result: io::Result<T>) -> Result<T, RuntimeError> {
    result.map_err(|source| RuntimeError::Io {
        path: path.to_owned(),
        source,
    })
}

fn destination_path(path: &Path) -> Result<PathBuf, RuntimeError> {
    let absolute = at(path, std::path::absolute(path))?;
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                match fs::canonicalize(&resolved) {
                    Ok(path) => resolved = path,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                    Err(error) => return at(&resolved, Err(error)),
                }
            }
            _ => resolved.push(component.as_os_str()),
        }
    }
    Ok(resolved)
}

fn is_map_index(text: &str) -> bool {
    (4..=8).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn caches(cache: &Path, maps: &[String]) -> Result<Vec<PathBuf>, RuntimeError> {
    if !maps.is_empty() {
        if maps.iter().any(|map| !is_map_index(map)) {
            return Err(RuntimeError::Input(
                "Map indexes must contain four to eight hexadecimal digits".into(),
            ));
        }
        return Ok(maps
            .iter()
            .map(|map| cache.join(format!("{}.col", map.to_ascii_uppercase())))
            .collect());
    }

    let entries = match fs::read_dir(cache) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return at(cache, Err(error)),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let path = at(cache, entry)?.path();
        if path.extension().is_some_and(|extension| extension == "col")
            && path
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(is_map_index)
        {
            paths.push(path);
        }
    }
    Ok(paths)
}

fn inputs(
    source: &Path,
    maps: &[String],
    game_graphs: Option<&Path>,
) -> Result<BTreeMap<String, PathBuf>, RuntimeError> {
    let mut inputs = BTreeMap::new();
    for name in LOBBY_RUNTIME_DATA.iter().chain(MATCH_RUNTIME_DATA) {
        let member = format!("data/{name}");
        inputs.insert(member.clone(), source.join(member));
    }
    if let Some(graphs) = game_graphs {
        inputs.insert(GRAPH_BUNDLE.into(), graphs.to_owned());
    }
    // Use one source layout throughout. The flat layout is also the
    // destination format, so prepared packs can be enriched directly.
    let (descriptors, collision) = if source.join("collision").is_dir() {
        (source.join(BNET_DESCRIPTORS), source.join("collision"))
    } else {
        (
            source.join("ow174").join(BNET_DESCRIPTORS),
            source.join("cache/collision"),
        )
    };
    inputs.insert(BNET_DESCRIPTORS.into(), descriptors);

    let caches = caches(&collision, maps)?;
    if caches.is_empty() {
        return Err(RuntimeError::Input(
            "No prepared collision caches were found".into(),
        ));
    }
    for cache in caches {
        let rays = cache.with_extension("rays.col");
        for path in [cache, rays] {
            let filename = path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("ASCII cache name");
            inputs.insert(format!("collision/{filename}"), path);
        }
    }
    for name in REQUIRED_JUNKENSTEIN {
        inputs.insert((*name).into(), source.join(name));
    }
    let names_path = source.join("data/statescript_names_174.json");
    if names_path.is_file() {
        inputs.insert("data/statescript_names_174.json".into(), names_path);
    }

    let missing: Vec<_> = inputs
        .iter()
        .filter(|(_, path)| !path.is_file())
        .map(|(name, _)| name.as_str())
        .collect();
    if !missing.is_empty() {
        return Err(RuntimeError::Input(format!(
            "Missing runtime inputs: {}",
            missing.join(", ")
        )));
    }
    Ok(inputs)
}

struct OutputDirectory<'a> {
    root: &'a Path,
    files: Vec<PathBuf>,
    directories: Vec<PathBuf>,
    complete: bool,
}

impl<'a> OutputDirectory<'a> {
    fn create(root: &'a Path) -> Result<Self, RuntimeError> {
        if let Some(parent) = root.parent() {
            at(parent, fs::create_dir_all(parent))?;
        }
        at(root, fs::create_dir(root))?;
        Ok(Self {
            root,
            files: Vec::new(),
            directories: Vec::new(),
            complete: false,
        })
    }

    fn mkdir(&mut self, name: &str) -> Result<(), RuntimeError> {
        let path = self.root.join(name);
        at(&path, fs::create_dir(&path))?;
        self.directories.push(path);
        Ok(())
    }

    fn file(&mut self, name: &str) -> Result<(PathBuf, BufWriter<File>), RuntimeError> {
        let path = self.root.join(name);
        let file = at(&path, File::create_new(&path))?;
        self.files.push(path.clone());
        Ok((path, BufWriter::new(file)))
    }
}

impl Drop for OutputDirectory<'_> {
    fn drop(&mut self) {
        if !self.complete {
            // Remove only files and empty directories created by this invocation.
            for file in self.files.iter().rev() {
                let _ = fs::remove_file(file);
            }
            for directory in self.directories.iter().rev() {
                let _ = fs::remove_dir(directory);
            }
            let _ = fs::remove_dir(self.root);
        }
    }
}

fn copy_and_hash(
    source: &Path,
    destination: &Path,
    output: &mut impl Write,
) -> Result<String, RuntimeError> {
    let mut input = BufReader::new(at(source, File::open(source))?);
    let mut sha256 = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        let count = at(source, input.read(&mut buffer))?;
        if count == 0 {
            break;
        }
        let bytes = &buffer[..count];
        at(destination, output.write_all(bytes))?;
        sha256.update(bytes);
    }
    at(destination, output.flush())?;
    Ok(format!("{:x}", sha256.finalize()))
}

/// Copies a runtime pack to a fresh destination and writes its SHA-256 manifest last.
pub fn prepare(
    source: &Path,
    destination: &Path,
    maps: &[String],
    game_graphs: Option<&Path>,
) -> Result<PathBuf, RuntimeError> {
    prepare_with_target_tags(source, destination, maps, game_graphs, None)
}

/// Prepare a runtime pack and optionally import target tags from local .003 XML.
pub fn prepare_with_target_tags(
    source: &Path,
    destination: &Path,
    maps: &[String],
    game_graphs: Option<&Path>,
    target_tags_xml: Option<&Path>,
) -> Result<PathBuf, RuntimeError> {
    prepare_with_graph_metadata(
        source,
        destination,
        maps,
        game_graphs,
        GraphMetadata {
            target_tags_xml,
            ..GraphMetadata::default()
        },
    )
}

/// Restore state-group (subgraph box) begin edges into a graph bundle array
/// from a DataTool `.01B` graph XML export directory. Composed into pack
/// preparation through [`GraphMetadata::state_groups_xml`].
pub fn state_groups_apply(
    input: &Path,
    xml_dir: &Path,
    graphs: &mut serde_json::Value,
) -> Result<(), RuntimeError> {
    state_groups::apply(input, xml_dir, graphs)
}

/// Optional local inputs to compose with the selected graph bundle.
#[derive(Default)]
pub struct GraphMetadata<'a> {
    pub target_tags_xml: Option<&'a Path>,
    pub mode_rulesets: Option<&'a Path>,
    /// A DataTool `.01B` graph XML directory whose item tables restore the
    /// state-group (subgraph box) begin edges the reference packer dropped.
    pub state_groups_xml: Option<&'a Path>,
}

/// Prepare a pack and hash the final graph bundle after composing local metadata.
pub fn prepare_with_graph_metadata(
    source: &Path,
    destination: &Path,
    maps: &[String],
    game_graphs: Option<&Path>,
    metadata: GraphMetadata<'_>,
) -> Result<PathBuf, RuntimeError> {
    if !source.is_dir() {
        return Err(RuntimeError::Input(
            "The prepared checkout does not exist".into(),
        ));
    }
    let source = at(source, fs::canonicalize(source))?;
    let destination = destination_path(destination)?;
    let exists = match fs::symlink_metadata(&destination) {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return at(&destination, Err(error)),
    };
    if exists || destination.starts_with(&source) {
        return Err(RuntimeError::Input(
            "Choose a new destination outside the source checkout".into(),
        ));
    }

    let inputs = inputs(&source, maps, game_graphs)?;
    let prepared_graphs = graph_bundle::rewrite(
        &inputs[GRAPH_BUNDLE],
        metadata.target_tags_xml,
        metadata.mode_rulesets,
        metadata.state_groups_xml,
    )?;
    let npc_movers = metadata
        .target_tags_xml
        .zip(inputs.get(JUNKENSTEIN_NPCS))
        .map(|(xml, catalog)| {
            npc_movers::enrich(&inputs["data/game_movers_174.json"], catalog, xml)
        })
        .transpose()?;
    let mut output = OutputDirectory::create(&destination)?;
    for directory in ["data", "bnet", "collision"] {
        output.mkdir(directory)?;
    }
    if inputs.contains_key(JUNKENSTEIN_MAP_WORLD) || inputs.contains_key(JUNKENSTEIN_NPCS) {
        output.mkdir("data/junkenstein")?;
    }
    let mut hashes = BTreeMap::new();
    for (name, input) in inputs {
        let (path, mut file) = output.file(&name)?;
        let generated = prepared_graphs
            .as_ref()
            .filter(|_| name == GRAPH_BUNDLE)
            .or_else(|| {
                npc_movers
                    .as_ref()
                    .filter(|_| name == "data/game_movers_174.json")
            });
        let hash = if let Some(graphs) = generated {
            at(&path, file.write_all(graphs))?;
            at(&path, file.flush())?;
            format!("{:x}", Sha256::digest(graphs))
        } else {
            copy_and_hash(&input, &path, &mut file)?
        };
        hashes.insert(name, hash);
    }
    let (path, mut file) = output.file("manifest.json")?;
    let manifest = serde_json::json!({"schema": MANIFEST_SCHEMA, "sha256": hashes});
    serde_json::to_writer_pretty(&mut file, &manifest).map_err(RuntimeError::Manifest)?;
    at(&path, file.write_all(b"\n"))?;
    at(&path, file.flush())?;
    output.complete = true;
    drop(output);
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture {
        temp: PathBuf,
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = temp.join(format!(
                "orpheus-runtime-test-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self { temp, root }
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            let path = self.root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn source(&self) -> PathBuf {
            for name in LOBBY_RUNTIME_DATA.iter().chain(MATCH_RUNTIME_DATA) {
                let bytes = if *name == "game_movers_174.json" {
                    br#"{"0x0400000000000001":{}}"#.as_slice()
                } else {
                    name.as_bytes()
                };
                self.write(&format!("source/data/{name}"), bytes);
            }
            self.write(
                &format!("source/{JUNKENSTEIN_MAP_WORLD}"),
                b"{\"version\":1}",
            );
            self.write(
                &format!("source/{JUNKENSTEIN_NPCS}"),
                br#"{"format_version":1,"definitions":[{"key":"1","hero":"0x02E0000000000001","body":"0x0400000000000001","name":"Fixture","health":100}]}"#,
            );
            self.write("source/ow174/bnet/descriptors.pb", b"synthetic descriptor");
            self.write("source/cache/collision/0688.col", b"practice");
            self.write("source/cache/collision/0688.rays.col", b"practice rays");
            self.write("source/cache/collision/06C9.col", b"junkenstein");
            self.write("source/cache/collision/06C9.rays.col", b"junkenstein rays");
            self.write("source/cache/collision/ABCD.col", b"another map");
            self.write("source/cache/collision/ABCD.rays.col", b"another map rays");
            self.write("source/cache/collision/not-a-map.col", b"ignore me");
            self.root.join("source")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(self.root.parent(), Some(self.temp.as_path()));
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn composes_scoped_rules_into_the_selected_bundle_and_hashes_final_bytes() {
        use flate2::{Compression, read::GzDecoder, write::GzEncoder};
        use serde_json::{Value, value::RawValue};

        use crate::format::{ModeRulesets, RuleValue};

        let fixture = Fixture::new();
        let source = fixture.source();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(
                br#"{
            "version":1,"graphs":[],"missing":[],
            "bodies":{"0x0400000000000001":{}},
            "mode_rulesets":[{"mode":"0x00000000000000A1","rules":[{"id":7,"value":-0}]}]
        }"#,
            )
            .unwrap();
        let original = encoder.finish().unwrap();
        fixture.write("selected.json.gz", &original);
        fixture.write(
            "rules.json",
            br#"[{"mode":"0x00000000000000A2","rules":[
                {"id":7,"value":1.0},
                {"id":7,"body":"0x00000000000000B1","value":null}
            ],"engine_settings":[]}]"#,
        );
        fixture.write(
            "xml/000000000001.003.xml",
            &npc_movers::tests::fixture().into_bytes(),
        );

        let selected = fixture.root.join("selected.json.gz");
        let rules = fixture.root.join("rules.json");
        let xml = fixture.root.join("xml");
        let output = prepare_with_graph_metadata(
            &source,
            &fixture.root.join("pack"),
            &[],
            Some(&selected),
            GraphMetadata {
                target_tags_xml: Some(&xml),
                mode_rulesets: Some(&rules),
                state_groups_xml: None,
            },
        )
        .unwrap();
        let gzip = fs::read(output.join(GRAPH_BUNDLE)).unwrap();
        let composed: BTreeMap<String, Box<RawValue>> =
            serde_json::from_reader(GzDecoder::new(gzip.as_slice())).unwrap();
        let rules: ModeRulesets = serde_json::from_str(composed["mode_rulesets"].get()).unwrap();
        assert_eq!(rules.value(0xA1, 0, 7), Some(RuleValue::Integer(0)));
        assert_eq!(rules.value(0xA2, 0, 7), Some(RuleValue::Float(1.0)));
        assert_eq!(rules.value(0xA2, 0xB1, 7), Some(RuleValue::Null));
        assert_eq!(rules.engine_settings(0xA1), None);
        assert!(rules.engine_settings(0xA2).unwrap().is_empty());
        let bodies: Value = serde_json::from_str(composed["bodies"].get()).unwrap();
        assert_eq!(
            bodies["0x0400000000000001"]["target_tags"],
            serde_json::json!([])
        );

        let manifest: Value =
            serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["sha256"][GRAPH_BUNDLE],
            format!("{:x}", Sha256::digest(&gzip))
        );
        assert_eq!(fs::read(&selected).unwrap(), original);

        let repacked = prepare_with_target_tags(
            &output,
            &fixture.root.join("repacked"),
            &[],
            None,
            Some(&xml),
        )
        .unwrap();
        let encoded = File::open(repacked.join(GRAPH_BUNDLE)).unwrap();
        let repacked: BTreeMap<String, Box<RawValue>> =
            serde_json::from_reader(GzDecoder::new(encoded)).unwrap();
        assert_eq!(
            repacked["mode_rulesets"].get(),
            composed["mode_rulesets"].get()
        );

        for (index, (local, expected)) in [
            (r#"[{"mode":"0x00000000000000A1"}]"#, "duplicate mode ruleset"),
            (
                r#"[{"mode":"0x00000000000000A2","rules":[{"id":7,"value":18446744073709551616}]}]"#,
                "requires null, a Boolean, a signed integer, a finite float or a canonical asset GUID",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            fixture.write("invalid-rules.json", local.as_bytes());
            let destination = fixture.root.join(format!("failed-{index}"));
            let error = prepare_with_graph_metadata(
                &source,
                &destination,
                &[],
                Some(&selected),
                GraphMetadata {
                    mode_rulesets: Some(&fixture.root.join("invalid-rules.json")),
                    ..GraphMetadata::default()
                },
            )
            .unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
            assert!(!destination.exists());
        }
    }

    #[test]
    fn prepared_pack_can_be_used_as_a_source() {
        let fixture = Fixture::new();
        let source = fixture.source();
        let maps = ["0688".to_owned()];
        let pack = prepare(&source, &fixture.root.join("pack"), &maps, None).unwrap();
        let output = prepare(&pack, &fixture.root.join("repacked"), &maps, None).unwrap();

        for member in [
            BNET_DESCRIPTORS,
            "collision/0688.col",
            "collision/0688.rays.col",
            "manifest.json",
        ] {
            assert_eq!(
                fs::read(output.join(member)).unwrap(),
                fs::read(pack.join(member)).unwrap(),
            );
        }
        assert!(!output.join("collision/ABCD.col").exists());
    }

    #[test]
    fn copies_selected_map_and_optional_rays_and_hashes_written_files() {
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.write("graphs.json.gz", b"synthetic replacement graphs");
        fixture.write(
            &format!("source/{COMBAT_HURT_VOLUMES}"),
            br#"{"version":1,"bodies":{}}"#,
        );
        fixture.write(
            &format!("source/{MAP_ENVIRONMENT}"),
            br#"{"version":1,"maps":{}}"#,
        );
        let voice = br#"{"hurt_cooldown_ticks":12,"hurt":{"minor":{"stimulus":"0x0EE0000000000001","lines":["0x0760000000000002"]}}}"#;
        fixture.write(&format!("source/{COMBAT_VOICE_CATALOG}"), voice);
        let optional = [
            STATUS_SCRIPTS,
            "data/emote_durations_174.json",
            "data/emote_scalar_tracks_174.json",
            "data/greeting_durations_174.json",
            "data/statescript_names_174.json",
        ];
        for name in optional {
            fixture.write(&format!("source/{name}"), b"{}");
        }
        let destination = fixture.root.join("new/pack");
        let output = prepare(
            &source,
            &destination,
            &["0688".into()],
            Some(&fixture.root.join("graphs.json.gz")),
        )
        .unwrap();
        assert_eq!(output, fs::canonicalize(&destination).unwrap());
        assert!(missing_runtime_files(&output, true, true).is_empty());
        assert_eq!(
            fs::read(output.join("data/game_graphs_174.json.gz")).unwrap(),
            b"synthetic replacement graphs"
        );
        assert_eq!(
            fs::read(output.join("collision/0688.col")).unwrap(),
            b"practice"
        );
        assert_eq!(
            fs::read(output.join("collision/0688.rays.col")).unwrap(),
            b"practice rays"
        );
        assert!(!output.join("collision/ABCD.col").exists());
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["schema"], MANIFEST_SCHEMA);
        let entries = manifest["sha256"].as_object().unwrap();
        assert!(entries.contains_key(MAP_ENVIRONMENT));
        assert!(entries.contains_key(COMBAT_VOICE_CATALOG));
        for name in optional {
            assert!(entries.contains_key(name));
        }
        assert_eq!(fs::read(output.join(COMBAT_VOICE_CATALOG)).unwrap(), voice);
        assert_eq!(
            entries.len(),
            LOBBY_RUNTIME_DATA.len() + MATCH_RUNTIME_DATA.len() + REQUIRED_JUNKENSTEIN.len() + 4
        );
        for (name, hash) in entries {
            let copied = fs::read(output.join(name)).unwrap();
            assert_eq!(hash, &format!("{:x}", Sha256::digest(copied)));
        }
    }

    #[test]
    fn no_map_argument_copies_all_valid_caches() {
        let fixture = Fixture::new();
        let source = fixture.source();
        let output = prepare(&source, &fixture.root.join("pack"), &[], None).unwrap();
        assert!(output.join("collision/ABCD.col").is_file());
        assert!(!output.join("collision/not-a-map.col").exists());
    }

    #[test]
    fn junkenstein_pack_includes_and_hashes_the_external_placement_data() {
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.write("source/cache/collision/06C9.col", b"castle");
        fixture.write(
            &format!("source/{JUNKENSTEIN_MAP_WORLD}"),
            b"placement fixture",
        );
        fixture.write(&format!("source/{JUNKENSTEIN_NPCS}"), b"NPC fixture");
        let output = prepare(&source, &fixture.root.join("pack"), &["06c9".into()], None).unwrap();
        let copied = fs::read(output.join(JUNKENSTEIN_MAP_WORLD)).unwrap();
        assert_eq!(copied, b"placement fixture");
        let manifest: serde_json::Value =
            serde_json::from_reader(File::open(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["sha256"][JUNKENSTEIN_MAP_WORLD],
            format!("{:x}", Sha256::digest(copied))
        );
        let npcs = fs::read(output.join(JUNKENSTEIN_NPCS)).unwrap();
        assert_eq!(npcs, b"NPC fixture");
        assert_eq!(
            manifest["sha256"][JUNKENSTEIN_NPCS],
            format!("{:x}", Sha256::digest(npcs))
        );
    }

    #[test]
    fn imports_entity_metadata_only_from_present_local_xml() {
        use flate2::{Compression, read::GzDecoder, write::GzEncoder};
        use serde_json::{Value, json};

        let fixture = Fixture::new();
        let source = fixture.source();
        let body = json!({"name":"Fixture","hero":null,"graphs":[],"manager":null,"weapons":[]});
        let mut old = body.clone();
        old["target_tags"] = json!(["0x0D60000000000009"]);
        let bundle = json!({
            "version":1,"graphs":[],"missing":[],
            "bodies":{
                "0x0400000000000001":body,"0x0400000000000002":body,
                "0x0400000000000003":body,"0x0400000000000004":old
            },
            "entities":{"0x0400000000000005":body},
            "junkenstein":{"entities":{
                "0x0400000000000001":body,"0x0400000000000002":body,
                "0x0400000000000005":body
            }}
        });
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        serde_json::to_writer(&mut encoder, &bundle).unwrap();
        let original = encoder.finish().unwrap();
        fixture.write("selected.json.gz", &original);
        let selected = fixture.root.join("selected.json.gz");
        let xml_dir = fixture.root.join("003");
        fixture.write(
            "003/000000000001.003.xml",
            br#"<STUEntityDefinition xmlns:d="https://yretenai.com/dragonml/v1">
                <d:map d:name="m_componentMap">
                    <STUTargetTagComponent d:key="1147041400">
                        <STUTargetTagComponent d:name="dragon:value">
                            <d:array d:name="m_targetTags">
                                <d:ref GUID="000000000002.06C" Target="STUTargetTag"/>
                                <d:ref GUID="000000000000.001" Target="STUTargetTag"/>
                                <d:ref GUID="000000000001.06c" Target="STUTargetTag"/>
                                <d:ref GUID="000000000002.06C" Target="STUTargetTag"/>
                            </d:array>
                        </STUTargetTagComponent>
                    </STUTargetTagComponent>
                    <STU_76AF64F0 d:key="1991206128">
                        <STU_76AF64F0 d:name="dragon:value"/>
                    </STU_76AF64F0>
                    <STUCharacterMoverComponent>
                        <STUCharacterMoverComponent d:name="dragon:value" m_1972C687="4" m_7A70E3E3="1" m_4A576BC2="1" m_03E04168="4" m_915FF368="1" m_D97B3735="1" m_6B7FDB90="1" m_E54438F7="1" m_AEBAD1B0="1" m_08FFAA0A="1" m_CFD3E635="1" m_61D6B4E9="1" m_19452F15="1" m_B470B8DA="1" m_AA6F4CE1="1" m_0DDD18C3="1" m_DAA0618B="1" m_E631BA84="1" m_E0A0FE25="1" m_6F25AA23="1" m_4E03E892="1" m_142DA8D4="1" m_031FE7EE="1" m_8895A9C8="1" m_EC289987="1" m_C2C40969="1" m_B74245E8="1" m_975F21A5="1" m_B99EC983="1" m_CEF4898C="1"/>
                    </STUCharacterMoverComponent>
                </d:map>
            </STUEntityDefinition>"#,
        );
        fixture.write(
            "003/000000000003.003.xml",
            br#"<STUEntityDefinition xmlns:d="https://yretenai.com/dragonml/v1">
                <d:map d:name="m_componentMap">
                    <STUTargetTagComponent d:key="1147041400">
                        <STUTargetTagComponent d:name="dragon:value" m_targetTags="{null}"/>
                    </STUTargetTagComponent>
                </d:map>
            </STUEntityDefinition>"#,
        );
        fixture.write("003/000000000005.003.xml", b"<STUEntityDefinition/>");
        let output = prepare_with_target_tags(
            &source,
            &fixture.root.join("pack"),
            &["0688".into()],
            Some(&selected),
            Some(&xml_dir),
        )
        .unwrap();
        let gzip = fs::read(output.join(GRAPH_BUNDLE)).unwrap();
        let enriched: Value = serde_json::from_reader(GzDecoder::new(gzip.as_slice())).unwrap();
        assert_eq!(
            enriched["bodies"]["0x0400000000000001"]["target_tags"],
            json!(["0x0D60000000000001", "0x0D60000000000002"])
        );
        assert!(
            enriched["bodies"]["0x0400000000000002"]
                .get("target_tags")
                .is_none()
        );
        assert_eq!(
            enriched["bodies"]["0x0400000000000003"]["target_tags"],
            json!([])
        );
        assert_eq!(enriched["bodies"]["0x0400000000000004"], old);
        assert_eq!(
            enriched["entities"]["0x0400000000000005"]["target_tags"],
            json!([])
        );
        let enemy = &enriched["junkenstein"]["entities"];
        assert_eq!(enemy["0x0400000000000001"]["component92_present"], true);
        assert!(
            enemy["0x0400000000000002"]
                .get("component92_present")
                .is_none()
        );
        assert_eq!(enemy["0x0400000000000005"]["component92_present"], false);
        assert_eq!(fs::read(&selected).unwrap(), original);
        let manifest: Value =
            serde_json::from_reader(File::open(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["sha256"][GRAPH_BUNDLE],
            format!("{:x}", Sha256::digest(&gzip))
        );
        fixture.write("003/000000000001.003.xml", b"<STUEntityDefinition>");
        let failed = fixture.root.join("bad-pack");
        let error =
            prepare_with_target_tags(&source, &failed, &[], Some(&selected), Some(&xml_dir))
                .unwrap_err();
        assert!(error.to_string().contains("000000000001.003.xml"));
        assert!(!failed.exists());
    }

    #[test]
    fn imports_catalog_selected_npc_movers_and_hashes_generated_table() {
        use flate2::{Compression, write::GzEncoder};
        use serde_json::{Value, json};
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.write("source/cache/collision/06C9.col", b"castle");
        fixture.write(&format!("source/{JUNKENSTEIN_MAP_WORLD}"), b"placement");
        let catalog = json!({"format_version":1,"definitions":[
            {"body":"0x0400000000000001","name":"Selected NPC"}]});
        fixture.write(
            &format!("source/{JUNKENSTEIN_NPCS}"),
            &serde_json::to_vec(&catalog).unwrap(),
        );
        let original = br#"{"0x0400000000000002":{"name":"existing","run_forward":5.5}}"#;
        fixture.write("source/data/game_movers_174.json", original);
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        serde_json::to_writer(
            &mut encoder,
            &json!({"version":1,"graphs":[],"bodies":{},"entities":{}}),
        )
        .unwrap();
        fixture.write(
            "source/data/game_graphs_174.json.gz",
            &encoder.finish().unwrap(),
        );
        let xml = npc_movers::tests::fixture();
        fixture.write("003/000000000001.003.xml", xml.as_bytes());
        // Unselected, malformed XML must never be inspected.
        fixture.write("003/000000000002.003.xml", b"<broken");
        let xml_dir = fixture.root.join("003");
        let output = prepare_with_target_tags(
            &source,
            &fixture.root.join("pack"),
            &["06C9".into()],
            None,
            Some(&xml_dir),
        )
        .unwrap();
        let bytes = fs::read(output.join("data/game_movers_174.json")).unwrap();
        let movers: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(movers.as_object().unwrap().len(), 2);
        assert_eq!(movers["0x0400000000000001"]["run_forward"], 1.0);
        assert_eq!(movers["0x0400000000000001"]["name"], "Selected NPC");
        let old: Value = serde_json::from_slice(original).unwrap();
        assert_eq!(movers["0x0400000000000002"], old["0x0400000000000002"]);
        assert_eq!(
            fs::read(source.join("data/game_movers_174.json")).unwrap(),
            original
        );
        let manifest: Value =
            serde_json::from_reader(File::open(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(
            manifest["sha256"]["data/game_movers_174.json"],
            format!("{:x}", Sha256::digest(&bytes))
        );
        fs::remove_file(xml_dir.join("000000000001.003.xml")).unwrap();
        let failed = fixture.root.join("missing-npc");
        let error =
            prepare_with_target_tags(&source, &failed, &["06C9".into()], None, Some(&xml_dir))
                .unwrap_err();
        assert!(error.to_string().contains("000000000001.003.xml"));
        assert!(!failed.exists());
    }

    #[test]
    fn rejects_existing_nested_invalid_and_missing_inputs_before_writing() {
        let fixture = Fixture::new();
        let source = fixture.source();
        let nested = source.join("new/pack");
        assert!(
            prepare(&source, &nested, &[], None)
                .unwrap_err()
                .to_string()
                .contains("outside")
        );
        assert!(!nested.exists());

        let existing = fixture.root.join("existing");
        fixture.write("existing/keep", b"existing contents");
        assert!(
            prepare(&source, &existing, &[], None)
                .unwrap_err()
                .to_string()
                .contains("new destination")
        );
        assert_eq!(
            fs::read(existing.join("keep")).unwrap(),
            b"existing contents"
        );

        let missing = fixture.root.join("missing");
        assert!(
            prepare(&source, &missing, &["../1".into()], None)
                .unwrap_err()
                .to_string()
                .contains("hexadecimal")
        );
        assert!(
            prepare(&source, &missing, &["CDEF".into()], None)
                .unwrap_err()
                .to_string()
                .contains("collision/CDEF.col")
        );
        assert!(!missing.exists());
    }

    #[test]
    fn unfinished_output_is_removed_without_touching_its_parent() {
        let fixture = Fixture::new();
        fixture.write("keep", b"existing contents");
        let path = fixture.root.join("pack");
        {
            let mut output = OutputDirectory::create(&path).unwrap();
            output.mkdir("data").unwrap();
            let (_path, mut file) = output.file("data/partial").unwrap();
            file.write_all(b"partial copy").unwrap();
            assert!(output.file("data/partial").is_err());
        }
        assert!(!path.exists());
        assert_eq!(
            fs::read(fixture.root.join("keep")).unwrap(),
            b"existing contents"
        );
    }
}
