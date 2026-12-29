use crate::app_impl::prelude::*;

pub(super) fn runtime(
    shard_count: std::num::NonZeroUsize,
    config: vb_runtime::shard::ShardConfig,
    journal: &Arc<vb_storage::FjallJournal>,
    policy: vb_core::RuntimePolicy,
    output: OutputFormat,
) -> Result<vb_runtime::runtime::Runtime, ExitCode> {
    let shared = match policy {
        vb_core::RuntimePolicy::Strict => {
            vb_runtime::journal::StorageRuntimeJournal::shared_strict(Arc::clone(journal))
        }
        _ => vb_runtime::journal::StorageRuntimeJournal::shared_journaled(Arc::clone(journal)),
    };
    vb_runtime::runtime::Runtime::new(shard_count, config, shared).map_err(|error| {
        crate::run_compiled_runtime::report_runtime_error(
            format_args!("runtime construction failed: {error}"),
            output,
        );
        CliExitCode::RuntimeFailed.into()
    })
}
