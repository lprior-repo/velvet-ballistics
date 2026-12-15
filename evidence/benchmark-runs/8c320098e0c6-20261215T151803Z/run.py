#!/usr/bin/env python3
"""Stage real benchmark evidence outside the working tree. Python 3.11+, Linux.
Run from a full Git clone with the candidate commit and its baseline available.
Use a quiet CPU whose SMT siblings are idle. No sudo or estimated counters.
Default uses hardware perf. --callgrind records simulated process Ir separately
and does not qualify as a hardware counter measurement.
Prebuilt mode expects files PREFIX{A,B}.json, PREFIX-{A,B}, PREFIX-{A,B}.sha256
from the same two builds. The source directory comes from Cargo's artifact log.
"""
import argparse
import datetime as dt
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import statistics
import subprocess as sp
import tomllib

PACKAGE = "velvet-ballistics-workspace-tests"
BENCH = "velvet_ballistics"
METRICS = {
    "bench_engine_step_once_save_const_single_transition": ("runtime_core", 3),
    "ipc_frame_decode": ("storage_ipc", 5),
    "engine_run_until_blocked_budget_10_small_workflow": ("runtime_core", 3),
}
ARGS = ["--bench", "--noplot", "--sample-size", "100", "--warm-up-time", "3", "--measurement-time", "5"]
NIGHTLY = "nightly-2026-04-28"
ENV = os.environ.copy()
for name in list(ENV):
    if name.startswith(("CARGO_PROFILE_", "CARGO_TARGET_", "CARGO_ENCODED_", "RUSTC_", "RAYON_")) or name in (
        "RUSTC", "RUSTUP_TOOLCHAIN", "CRITERION_HOME", "VB_BENCH_LATENCY_BUDGET_US", "LD_PRELOAD"):
        ENV.pop(name)
ENV.update(LC_ALL="C", RUSTFLAGS="-Dwarnings", CARGO_INCREMENTAL="0", CARGO_BUILD_JOBS="2")

def require(condition, error):
    if not condition:
        raise SystemExit(error)

def query(*args, cwd=None):
    return sp.check_output(args, cwd=cwd, env=ENV, text=True).strip()

def logrun(cmd, cwd, log, **env):
    print(shlex.join(map(str, cmd)), flush=True)
    with log.open("xb") as file:
        sp.run(cmd, cwd=cwd, env=ENV | env, stdout=file, stderr=sp.STDOUT, check=True)

def sha(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()

def perf_count(csv):
    rows = [line.split(";") for line in csv.splitlines() if "instructions:u" in line]
    require(len(rows) == 1 and len(rows[0]) >= 5, "Missing unique user-space instructions event")
    count, _, event, _, fraction = rows[0][:5]
    require(event.strip() == "instructions:u" and count.strip().isdigit() and int(count)>0,
            "No measured hardware instructions")
    require(float(fraction.strip().rstrip("%")) == 100.0, "Multiplexed instruction count")
    return int(count)

def perf(output):
    return ["perf","stat","--no-big-num","-x",";","-e","instructions:u","-o",str(output),"--"]

def heap_totals(report, histogram):
    calls = re.search(r"calls to allocation functions:\s*(\d+)\s", report)
    require(calls, "Missing heaptrack allocation count")
    counts = [tuple(map(int,row.split())) for row in histogram.splitlines() if row.strip()]
    require(counts and all(len(x)==2 and min(x)>=0 for x in counts), "Invalid histogram")
    count = int(calls[1])
    require(count > 0 and sum(n for size,n in counts)==count, "Incomplete histogram")
    return count, sum(size*n for size,n in counts)

def model(cpu):
    for block in Path("/proc/cpuinfo").read_text().split("\n\n"):
        fields = dict(tuple(s.strip() for s in line.split(":",1)) for line in block.splitlines() if ":" in line)
        if fields.get("processor")==str(cpu):
            return fields["model name"]
    raise SystemExit("Cannot identify requested processor")

def governor(cpu,callgrind=False):
    file = Path(f"/sys/devices/system/cpu/cpu{cpu}/cpufreq/scaling_governor")
    if callgrind and not file.exists():
        return "unavailable: host cpufreq interface absent"
    require(file.is_file(), "CPU governor unavailable")
    value = file.read_text().strip()
    require(value=="performance", f"Expected performance governor, found {value}")
    return value

def positive(v):
    require(math.isfinite(v) and v>0, f"Invalid sample {v!r}")
    return v

def parse_run(path, metric, count=100):
    results = list(path.rglob("new/benchmark.json"))
    require(len(results)==1, f"Expected one Criterion result in {path}")
    new = results[0].parent
    entry = json.loads(results[0].read_text())
    full = entry["full_id"]
    require(full.startswith(METRICS[metric][0]+"/"+metric+";"), f"Wrong metric {full}")
    digest = re.search(r";fixture_bytes=([0-9]+);fixture_digest=([a-f0-9]{64})$",full)
    require(digest and int(digest[1])>0, "Missing or empty fixture")
    samples = json.loads((new/"sample.json").read_text())
    require(len(samples["iters"])==len(samples["times"])==count, "Wrong sample count")
    values = [positive(t)/positive(n) for n,t in zip(samples["iters"],samples["times"],strict=True)]
    est = json.loads((new/"estimates.json").read_text())
    mean = positive(est["mean"]["point_estimate"])
    require(math.isclose(mean, statistics.fmean(values),rel_tol=1e-7), "Inconsistent Criterion mean")
    return full, digest[2], mean, values

def validate_snapshot(root,tree,commit):
    paths=["Cargo.toml","Cargo.lock","rust-toolchain.toml",".cargo","crates","fuzz"]
    entries=sp.check_output(["git","ls-tree","-rz",commit,"--",*paths],cwd=root)
    for entry in entries.split(b"\0"):
        if not entry:
            continue
        fields,filename=entry.split(b"\t",1)
        mode,kind,oid=fields.decode().split()
        f=tree/filename.decode()
        data=os.fsencode(os.readlink(f)) if mode=="120000" else f.read_bytes()
        require(kind=="blob" and hashlib.sha1(f"blob {len(data)}\0".encode()+data).hexdigest()==oid,
                f"Benchmark inputs do not match commit {commit}: {f}")

def prebuilt(root,label,commit,base,evidence):
    log=Path(f"{base}{label}.json")
    binary=Path(f"{base}-{label}")
    expected=Path(f"{binary}.sha256").read_text().split()[0]
    require(binary.is_file() and os.access(binary,os.X_OK) and sha(binary)==expected, "Binary checksum mismatch")
    artifact=None
    finished=False
    for line in log.read_text().splitlines():
        record=json.loads(line)
        if record.get("reason")=="build-finished":
            finished=record["success"]
        target=record.get("target",{})
        if target.get("kind")==["bench"] and target["name"]==BENCH and record.get("executable"):
            require(artifact is None and not record["fresh"], "Expected a single fresh benchmark build")
            artifact=record
    require(finished and artifact is not None,"Incomplete or failed cargo bench")
    tree=Path(artifact["manifest_path"]).resolve().parents[2]
    source=tree/"crates/workspace_tests/benches/velvet_ballistics.rs"
    require(source==Path(artifact["target"]["src_path"]).resolve(), "Wrong benchmark source")
    require(query("rustup","run",NIGHTLY,"rustc","--version",cwd=tree)==query("rustc","--version",cwd=tree),
            "Wrong rustc")
    validate_snapshot(root,tree,commit)
    lock=tomllib.loads((tree/"Cargo.lock").read_text())
    criterion,=[pkg["version"] for pkg in lock["package"] if pkg["name"]=="criterion"]
    return tree,binary,dict(commit=commit,binary_sha256=expected,lock_sha256=sha(tree/"Cargo.lock"),
                  harness_sha256=sha(source),criterion=criterion,cargo_log_sha256=sha(log),
                  command="RUSTFLAGS=-Dwarnings CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo bench --locked --no-run -p velvet-ballistics-workspace-tests --bench velvet_ballistics --message-format=json",
                  profile=artifact["profile"],features=artifact["features"],artifact_name=Path(artifact["executable"]).name)

def build(root, label, commit, out, evidence):
    tree = out/label
    target = out/("target-"+label)
    logrun(["git","clone","--shared","--no-checkout",str(root),str(tree)],out,evidence/(label+"-clone.log"))
    query("git","sparse-checkout","set","crates","fuzz","contracts","fixtures",".cargo",".moon","scripts","xtask",cwd=tree)
    logrun(["git","checkout","--detach",commit],tree,evidence/(label+"-checkout.log"))
    require(query("git","rev-parse","HEAD",cwd=tree)==commit, "Checkout mismatch")
    lock = tomllib.loads((tree/"Cargo.lock").read_text())
    criterion, = [p["version"] for p in lock["package"] if p["name"]=="criterion"]
    tool = tomllib.loads((tree/"rust-toolchain.toml").read_text())["toolchain"]["channel"]
    require(tool==NIGHTLY, "Toolchain mismatch")
    cmd = ["rustup","run",tool,"cargo","bench","--locked","--no-run","-p",PACKAGE,
           "--bench",BENCH,"--message-format=json"]
    log = out/(label+"-build.log")
    logrun(cmd,tree,log,CARGO_TARGET_DIR=str(target))
    bins = []
    for line in log.read_text().splitlines():
        if not line.startswith("{"):
            continue
        obj = json.loads(line)
        t = obj.get("target",{})
        if t.get("kind")==["bench"] and t["name"]==BENCH and obj.get("executable"):
            bins.append(Path(obj["executable"]))
    binary, = bins
    require(binary.is_relative_to(target) and binary.is_file(), "Missing bench executable")
    bench_src = tree/"crates/workspace_tests/benches/velvet_ballistics.rs"
    return tree, binary, dict(commit=commit, binary_sha256=sha(binary), lock_sha256=sha(tree/"Cargo.lock"),
                              harness_sha256=sha(bench_src), criterion=criterion, command=shlex.join(cmd))

def measure(metric, builds, args, evidence, run_path, scratch, meta):
    group, threshold = METRICS[metric]
    dest = evidence/metric
    dest.mkdir()
    means = {"A":[], "B":[]}
    values = {"A":[], "B":[]}
    identities = set()
    def run(label,prefix=()):
        require(governor(args.cpu,args.callgrind)==meta["cpu_governor"],"Governor changed")
        side=label[0]
        tree,binary,_ = builds[side]
        flags=ARGS if not prefix else ["--bench","--noplot","--sample-size","10","--warm-up-time","1","--measurement-time","1","--nresamples","1000"]
        cmd=["taskset","-c",str(args.cpu),*prefix,str(binary),f"^{group}/{metric};",*flags]
        logrun(cmd,scratch,dest/(label+".log"),CRITERION_HOME=str(dest/label),RAYON_NUM_THREADS="1")
        full,digest,mean,samples = parse_run(dest/label,metric,10 if prefix else 100)
        identities.add((full,digest))
        require(len(identities)==1, "Benchmark or fixture differs across samples")
        return mean,samples
    for idx in range(1,7):
        for side in ("AB" if idx%2 else "BA"):
            mean,samples=run(side+str(idx))
            means[side].append(mean)
            values[side].extend(samples)
    instructions={}
    for side in "AB":
        if args.callgrind:
            data=scratch/(metric+"-"+side+".callgrind")
            label=side+"-callgrind"
            run(label,["valgrind","--tool=callgrind","--error-exitcode=73",f"--callgrind-out-file={data}"])
            text=data.read_text(errors="replace")
            events=re.findall(r"^events: (.+)$",text,re.M)
            totals=re.findall(r"^totals: (.+)$",text,re.M)
            require(events==["Ir"] and len(totals)==1 and totals[0].strip().isdigit(),"Missing Callgrind Ir totals")
            n=int(totals[0])
            pid, = re.findall(r"^pid: ([0-9]+)$",text,re.M)
            refs=re.findall("=="+pid+r"== I\s+refs:\s+([0-9,]+)",(dest/(label+".log")).read_text())
            require(n>0 and len(refs)==1 and int(refs[0].replace(",",""))==n,"Callgrind Ir mismatch")
            instructions[side]=n
            (dest/(label+".txt")).write_text("sha256="+sha(data)+"\n"+"\n".join(
                line for line in text.splitlines() if line.startswith(("version:","creator:","events:","summary:","totals:")))+"\n")
        else:
            csv=dest/(side+"-perf.csv")
            run(side+"-perf",perf(csv))
            instructions[side]=perf_count(csv.read_text())
    trace=scratch/(metric+".data")
    run("B-heap",["heaptrack","--record-only","--output",str(trace),"--"])
    artifact, = scratch.glob(metric+".data*")
    histogram=dest/"histogram.txt"
    report=dest/"heaptrack.txt"
    logrun(["heaptrack_print","-f",str(artifact),"-H",str(histogram)],scratch,report)
    calls,total=heap_totals(report.read_text(),histogram.read_text())
    (full,digest),=identities
    latency={s:round(1000*statistics.fmean(means[s])) for s in "AB"}
    require(min(latency.values())>0, "Nonpositive latency")
    percentiles={s:{str(p):round(1000*sorted(values[s])[math.ceil(len(values[s])*p/100)-1]) for p in (50,95,99)} for s in "AB"}
    summary=dict(full_id=full,means_ns=means,mean_ps=latency,percentiles_ps=percentiles,
                 process_instructions=instructions,heap_calls=calls,heap_bytes=total,trace_sha256=sha(artifact))
    (dest/"summary.json").write_text(json.dumps(summary,indent=2)+"\n")
    ipc=metric=="ipc_frame_decode"
    return dict(metric=metric,instruction_source=meta["instruction_source"],claim="Interleaved single-CPU A/B. Arithmetic mean of six Criterion means per side. No speedup claim.",
        baseline_value=latency["A"],result_value=latency["B"],unit="picoseconds",threshold_percent=threshold,
        raw_log=f"{run_path}/{metric}/B1.log",summary=f"{run_path}/{metric}/summary.json",
        command=meta["command"],commit=args.candidate,baseline_commit=args.baseline,rustc_version=meta["rustc"],
        nightly_date=NIGHTLY[8:],cpu_model=meta["cpu_model"],cpu_governor=meta["cpu_governor"],kernel_version=meta["kernel_version"],
        build_profile="bench",rustflags=ENV["RUSTFLAGS"],benchmark_tool_version="Criterion "+builds["B"][2]["criterion"],
        sample_count_or_instruction_count="6 x 100 samples per side. Nearest-rank percentiles of 600 candidate sample averages. Separate whole-process instruction and heaptrack runs use 10 samples, 1s warmup, 1s measurement, 1000 resamples, including Criterion setup and harness work.",
        input_fixture_digest="blake3:"+digest,durability_profile="in memory, no journal writes",mode="ir-interpreter",
        p50_latency=percentiles["B"]["50"],p95_latency=percentiles["B"]["95"],p99_latency=percentiles["B"]["99"],
        instruction_count=instructions["B"],allocation_count=calls,bytes_allocated=total,
        fjall_write_latency="not applicable, in memory",direct_api_latency="not applicable, IPC decoder" if ipc else latency["B"],
        ipc_latency=latency["B"] if ipc else "not applicable, engine API")

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for opt in ("baseline","candidate","output","cpu"):
        parser.add_argument("--"+opt,required=True,type=int if opt=="cpu" else str)
    parser.add_argument("--callgrind",action="store_true")
    parser.add_argument("--prebuilt-prefix",type=Path)
    parser.add_argument("--policy-binary",type=Path)
    a=parser.parse_args()
    root=Path(query("git","rev-parse","--show-toplevel"))
    out=Path(a.output).resolve()
    require(not out.is_relative_to(root) and not out.exists(),"Use a fresh output directory outside the checkout")
    for sha1 in [a.baseline,a.candidate]:
        require(re.fullmatch("[0-9a-f]{40}",sha1) and query("git","rev-parse","--verify",sha1+"^{commit}")==sha1,"Full commit SHA required")
    require(a.baseline!=a.candidate and query("git","merge-base",a.baseline,a.candidate)==a.baseline,"Expected distinct ancestor baseline")
    require(a.cpu in os.sched_getaffinity(0),"Invalid CPU affinity")
    missing=[x for x in ["valgrind" if a.callgrind else "perf","heaptrack","heaptrack_print","taskset","rustup"] if not shutil.which(x,path=ENV["PATH"])]
    require(not missing,"Missing benchmark tools: "+", ".join(missing))
    if not a.callgrind:
        require(Path("/sys/bus/event_source/devices/cpu").exists(),"No hardware CPU performance monitoring unit")
    gov=governor(a.cpu,a.callgrind)
    out.mkdir(parents=True)
    scratch=out/"instrumentation"
    scratch.mkdir()
    if not a.callgrind:
        csv=scratch/"probe.csv"
        logrun(["taskset","-c",str(a.cpu),*perf(csv),"true"],out,scratch/"probe.log")
        perf_count(csv.read_text())
    name=a.candidate[:12]+"-"+dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    run_path="evidence/benchmark-runs/"+name
    bundle=out/"bundle"
    evidence=bundle/run_path
    evidence.mkdir(parents=True)
    shutil.copyfile(__file__, evidence/"run.py")
    meta=dict(cpu=a.cpu,cpu_model=model(a.cpu),cpu_governor=gov,kernel_version=platform.release(),
              rustc=query("rustup","run",NIGHTLY,"rustc","--version"),instruction_source=("Valgrind Callgrind simulated user-mode Ir totals for entire process; no hardware-counter signoff" if a.callgrind else "perf stat hardware instructions:u, whole process"),
              instrument_version=query("valgrind" if a.callgrind else "perf","--version"),
              heaptrack=query("heaptrack","--version"),protocol="AB BA AB BA AB BA, same CPU. No discarded rounds.",
              command=shlex.join(["python3",run_path+"/run.py","--baseline",a.baseline,"--candidate",a.candidate,
                                  "--cpu",str(a.cpu),"--output","/tmp/vb-bench-new"]+(["--callgrind"] if a.callgrind else [])))
    builds={s:(prebuilt(root,s,rev,a.prebuilt_prefix.resolve(),evidence) if a.prebuilt_prefix else build(root,s,rev,out,evidence)) for s,rev in [("A",a.baseline),("B",a.candidate)]}
    meta["builds"]={s:d for s,(_,_,d) in builds.items()}
    require(meta["builds"]["A"]["criterion"]==meta["builds"]["B"]["criterion"],"Criterion versions differ")
    (evidence/"provenance.json").write_text(json.dumps(meta,indent=2)+"\n")
    rows=[measure(m,builds,a,evidence,run_path,scratch,meta) for m in METRICS]
    require(governor(a.cpu,a.callgrind)==gov,"Governor changed")
    for tree,binary,build_info in builds.values():
        validate_snapshot(root,tree,build_info["commit"])
        require(sha(binary)==build_info["binary_sha256"],
                "Bench binary or tracked inputs changed")
    claims=bundle/"evidence/benchmark-evidence.jsonl"
    claims.write_text("".join(json.dumps(row)+"\n" for row in rows))
    tree=builds["B"][0]
    if a.prebuilt_prefix:
        tree=out/"policy-checkout"
        logrun(["git","clone","--shared","--no-checkout",str(root),str(tree)],out,out/"clone.log")
        query("git","sparse-checkout","set","crates","fuzz","contracts","fixtures",".cargo",".moon","scripts","xtask",cwd=tree)
        logrun(["git","checkout","--detach",a.candidate],tree,out/"checkout.log")
    shutil.copytree(bundle/"evidence",tree/"evidence",dirs_exist_ok=True)
    runner=[str(a.policy_binary.resolve())] if a.policy_binary else ["rustup","run",NIGHTLY,"cargo","run","--locked","-p",PACKAGE,"--bin","benchmark-policy","--all-features","--"]
    logrun([*runner,"--budget","contracts/perf-budget.yaml","--evidence","evidence/benchmark-evidence.jsonl"],tree,out/"policy.log",
            CARGO_TARGET_DIR=str(out/"target-B"))
    require("claims=3" in (out/"policy.log").read_text(),"No policy success receipt")
    print("Validated bundle:",bundle)

if __name__=="__main__":
    main()
