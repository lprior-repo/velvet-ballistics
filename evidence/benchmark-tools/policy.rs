use super::*;
pub(super) fn policy(args: &Options, bundle: &Path) -> Result<()> {
    let out = &args.output;
    let tree = out.join("policy-checkout");
    logged(
        Command::new("git")
            .args(["clone", "--shared", "--no-checkout", "."])
            .arg(&tree),
        &out.join("clone.log"),
    )?;
    output(
        Command::new("git")
            .args([
                "sparse-checkout",
                "set",
                "crates",
                "fuzz",
                "contracts",
                "fixtures",
                ".cargo",
                ".moon",
                "scripts",
                "xtask",
            ])
            .current_dir(&tree),
    )?;
    logged(
        Command::new("git")
            .args(["checkout", "--detach", &args.candidate])
            .current_dir(&tree),
        &out.join("checkout.log"),
    )?;
    output(
        Command::new("cp")
            .arg("-R")
            .arg(bundle.join("evidence"))
            .arg(&tree),
    )?;
    let log = out.join("policy.log");
    logged(
        Command::new(&args.policy)
            .args([
                "--budget",
                "contracts/perf-budget.yaml",
                "--evidence",
                "evidence/benchmark-evidence.jsonl",
            ])
            .current_dir(&tree),
        &log,
    )?;
    require(
        fs::read_to_string(log)?
            .split_whitespace()
            .any(|t| t == "claims=3"),
        "missing policy success receipt",
    )
}
