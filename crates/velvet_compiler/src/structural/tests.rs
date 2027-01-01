use super::check;

const HEADER: &str = concat!(
    "wf v=1 name=a to=20s max_bytes=2048 root=g\n",
    "graph g input=arg result=out start=start\n",
);

#[test]
fn quoted_words_are_data() {
    let body = concat!(
        "node start kind=succeed uses=[] sets=[]\n",
        "  succeed out=\"v.name |> foo( \\\" in.x\"\n",
    );
    assert_eq!(check(&format!("{HEADER}{body}")), Ok(()));
}

#[test]
fn untrusted_calls_are_not_data() {
    let body = concat!(
        "node start kind=succeed uses=[] sets=[]\n",
        "  succeed out=false?false:remote(true)\n",
    );
    let src = format!("{HEADER}{body}");
    assert_eq!(check(&src), Err("E_INTRINSIC"));
    assert_eq!(
        check(&src.replace("remote(true)", "true|>size()")),
        Err("E_SYNTAX")
    );
}

#[test]
fn incompatible_scopes() {
    let body = concat!(
        "node start kind=choice uses=[in] sets=[]\n",
        "  when cond=(in) set=[] next=a\n",
        "  else set=[] next=b\n",
        "node a kind=pass uses=[] sets=[t]\n",
        "  pass set=[t=1] next=end\n",
        "node b kind=pass uses=[] sets=[]\n",
        "  pass set=[] next=end\n",
        "node end kind=succeed uses=[] sets=[]\n",
        "  succeed out=true\n",
    );
    let src = format!("{HEADER}{body}");
    assert_eq!(check(&src), Err("E_JOIN"));
    let good = src
        .replace("sets=[t]", "sets=[]")
        .replace("set=[t=1]", "set=[]");
    assert_eq!(check(&good), Ok(()));
}

#[test]
fn one_owner() {
    let body = concat!(
        "node start kind=parallel uses=[] sets=[]\n",
        "  branch id=a graph=h arg=1\n",
        "  branch id=b graph=h arg=2\n",
        "  ok set=[] succeed=res\n",
        "  err on=[*] class=error next=stop\n",
        "node stop kind=fail uses=[] sets=[]\n",
        "  fail err=err.code cause=err.cause\n",
        "graph h input=item result=out start=end\n",
        "node end kind=succeed uses=[in] sets=[]\n",
        "  succeed out=in\n",
    );
    assert_eq!(check(&format!("{HEADER}{body}")), Err("E_OWNER"));
}

#[test]
fn missing_fields_and_scopes() {
    let src = format!("{HEADER}node start kind=pass uses=[in] sets=[]\n  pass set=[] succeed=in\n");
    assert_eq!(check(&src), Ok(()));
    for changed in [
        src.replace("uses=[in]", "uses=[]"),
        src.replace("set=[] ", ""),
        src.replace("uses=[in]", "uses=[in,in]"),
        src.replace("succeed=in", "succeed=v.in"),
    ] {
        assert!(check(&changed).is_err());
    }
}
