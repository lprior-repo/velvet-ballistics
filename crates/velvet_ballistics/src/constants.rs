#![forbid(unsafe_code)]

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) const HELP: &str = "\
velvet-ballistics - compiled workflow runtime

commands:
  validate   <workflow.yaml> [--emit text|yaml|postcard]
  verify     <workflow.yaml> [--profile <quick|standard|full>] [--emit text|yaml|postcard]
  explain    <workflow.yaml> [--emit text|yaml|postcard]
  compile    <workflow.yaml> --emit <ir|yaml|postcard> --out <file>
  run        <workflow.yaml> --input-bin <file> --durability <mode> [--db <path>] [--emit text|yaml|postcard]
  run-compiled <workflow.vbir> --input-bin <file> --durability <mode> [--db <path>] [--emit text|yaml|postcard]
  run-flow   <workflow.vl> --contract <host.json> --input <value.json> --db <path> [--emit text|yaml|postcard]
  ipc-serve  --socket <path> --db <path> [--checkpoint-mode shadow|on] [--checkpoint-every-rows <n>] [--checkpoint-max-bytes <1..1048576>]
             Off by default. Mode alone uses 4096 rows. A positive interval alone
             selects shadow. Zero rows disables reads and writes even with a mode.
             Shadow compares with full replay. On uses a valid checkpoint.
             The byte cap defaults to 1048576 and does not enable checkpoints.
  inspect    <run_id> --db <path> [--emit text|yaml|postcard]
  events     <run_id> --db <path> [--emit text|yaml|postcard]
  replay     <run_id> --db <path> [--emit text|yaml|postcard]
  trace      <run_id> --db <path> [--emit text|yaml|postcard]
  retry      <run_id> [--step <u16>] [--from-start] --db <path> [--emit text|yaml|postcard]
  resume     <run_id> --db <path> [--emit text|yaml|postcard]
  cancel     <run_id> --db <path> [--socket <path>] [--reason <text>] [--emit text|yaml|postcard]
  kill       <run_id> --db <path> [--emit text|yaml|postcard]
  action     <list|inspect <action_name>> [--registry <registered|empty|uninitialized>] [--emit text|yaml|postcard]
  bench-run  <workflow.yaml> [--emit text|yaml|postcard]
  doctor     [--db <path>] [--emit text|yaml|postcard]
  inspect-pending-ask <run_id> --db <path> [--emit text|yaml|postcard]
  list-set-aside <run_id> --db <path> [--limit <N>] [--emit text|yaml|postcard]
  command-outcome <run_id> --ticket <N> --db <path> [--emit text|yaml|postcard]
  events-with-stats <run_id> --db <path> [--from-sequence <N>] [--emit text|yaml|postcard]
  answer     <run_id> --slot <N> --boundary-seq <N> --value <file> --db <path> [--emit text|yaml|postcard]
  graph      <workflow.yaml> [--emit text|yaml|postcard]
  diff       <run_a> <run_b> --db <path> [--emit text|yaml|postcard]
  diff       <workflow.yaml> (--against <old.yaml> | --db <path>) [--emit text|yaml|postcard]  (exit 0 no semantic change, 1 changed, 2 error)
  incident   <run_id> --db <path> [--emit text|yaml|postcard]
  submit     <workflow.yaml> --input-bin <file> --db <path> --durability <mode> [--emit text|yaml|postcard]
  simulate   <workflow.yaml> [--emit text|yaml|postcard]
  status     [--active-runs <N>] [--queue-depth <N>] [--trace-dropped <N>] [--emit text|yaml]
  system status [--profile <quick|standard|full>] [--server none] [--emit text|yaml]
  agent-context [--deliver stdout|file:<absolute-path>]
  ai-context <run_id> --db <path> [--emit text|yaml|postcard]
  help
  version

architecture: nightly Rust, compiled IR, in-memory engine, bounded IPC, Fjall journal, no HTTP hot path

notes: workflow inputs are files only (no stdin, no '-' path); flags accept '--flag value' and '--flag=value'
exit codes: 0 success, 1 runtime failed, 2 validation failed, 3 compile failed, 4 verification failed, 5 storage error, 6 ipc error, 7 action policy, 8 replay divergence, 9 lifecycle error";
