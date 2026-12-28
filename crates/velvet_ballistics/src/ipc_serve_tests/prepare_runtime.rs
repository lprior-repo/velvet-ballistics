use super::*;
use vb_ipc::server::WorkflowResolver;

fn workflow(name: &str) -> Result<vb_core::CompiledWorkflow, vb_compile::CompileErrors> {
    vb_compile::compile_workflow(format!("version: velvet-ballistics/v1\nname: resolver_secret\nwhen: {{manual: {{}}}}\nsecrets: {{token: {name:?}}}\nsteps:\n  - id: done\n    finish: {{result: '$secrets.token'}}\n").as_bytes())
}

#[test]
fn prepare_runtime_replays_tlc_names() -> TestResult {
    const ABSENT: &str = "VB_TLC_RESOLVER_MISSING_20261228";
    check_condition!(std::env::var_os("PATH").is_some());
    check_condition!(std::env::var_os(ABSENT).is_none());
    let rows = include_str!("../../tests/fixtures/prepare_runtime.txt");
    check_assert_eq!(rows.lines().count(), 4);
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [prior, request, present, missing] = fields[..] else {
            return Err(row.into());
        };
        let mut runtime = vb_runtime::runtime::Runtime::new(
            NonZeroUsize::MIN,
            vb_runtime::shard::ShardConfig {
                policy: vb_core::RuntimePolicy::Relaxed,
                ..Default::default()
            },
            vb_runtime::journal::NoopRuntimeJournal::shared(),
        )?;
        let mut resolver = StorageWorkflowResolver {
            journal: Arc::clone(&service.journal),
            available_names: Default::default(),
        };
        let available = workflow("PATH")?;
        let unavailable = workflow(ABSENT)?;
        match prior {
            "TRUE" => resolver.prepare_runtime(&mut runtime, &available),
            "FALSE" => (),
            _ => return Err(row.into()),
        }
        let requested = match request {
            "present" => &available,
            "missing" => &unavailable,
            _ => return Err(row.into()),
        };
        resolver.prepare_runtime(&mut runtime, requested);
        for (id, probe, expected) in [(1, available, present), (2, unavailable, missing)] {
            let actual = match runtime.submit_compiled(vb_core::RunId::new(id), probe) {
                Ok(_) => "TRUE",
                Err(vb_runtime::RuntimeError::SecretUnavailable) => "FALSE",
                Err(error) => return Err(error.into()),
            };
            check_assert_eq!(actual, expected, "{row}");
        }
    }
    Ok(())
}
