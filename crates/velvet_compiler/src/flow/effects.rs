use super::*;

const COMMON: &[&str] = &[
    "name", "contract", "caps", "arg", "result", "timeout", "public", "mutates", "dedup", "fence",
];

fn caps(raw: &str, g: &Json) -> R<()> {
    let requested = fields(wrap(raw, '[', ']')?)?;
    let held = g.key("caps")?.array()?;
    need(held.len() == requested.len(), "E_CAP")?;
    let mut prev = "";
    for (cap, grant) in requested.into_iter().zip(held) {
        need(id(cap)? > prev && grant.text()? == cap, "E_CAP")?;
        prev = cap;
    }
    Ok(())
}

fn origin(raw: &str) -> R<()> {
    let host = raw.strip_prefix("https://").ok_or("E_HTTPS")?;
    need(host.len() <= 253, "E_ORIGIN")?;
    for part in host.split('.') {
        need(
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "E_ORIGIN",
        )?;
    }
    Ok(())
}

fn protected(name: &str) -> bool {
    matches!(
        name,
        "authorization"
            | "cookie"
            | "host"
            | "user-agent"
            | "proxy-authorization"
            | "content-length"
            | "transfer-encoding"
            | "connection"
            | "keep-alive"
            | "upgrade"
            | "te"
            | "trailer"
            | "origin"
            | "referer"
    ) || ["x-forwarded-", "sec-fetch-", "sec-ch-ua"]
        .iter()
        .any(|p| name.starts_with(p))
}

fn headers(g: &Json, ty: &Ty) -> R<()> {
    let aliases = g.key("headers")?.object()?;
    need(aliases.len() <= 64, "E_HEADER")?;
    let mut used = BTreeSet::new();
    for (key, wire) in aliases {
        id(key)?;
        let name = wire.text()?.to_ascii_lowercase();
        need(
            (1..=64).contains(&name.len())
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !protected(&name)
                && used.insert(name),
            "E_HEADER",
        )?;
    }
    let Ty::Record(map) = ty else {
        return Err("E_HEADER");
    };
    for (alias, t) in map {
        need(
            aliases.contains_key(alias) && matches!(t, Ty::Text(..) | Ty::Labels(_)),
            "E_HEADER",
        )?;
        if let Ty::Labels(values) = t {
            need(
                values.iter().all(|s| !s.chars().any(char::is_control)),
                "E_HEADER",
            )?;
        }
    }
    Ok(())
}

fn path(t: &Ty) -> R<()> {
    need(t.subset(&Ty::Text(1, i64::from(u32::MAX))), "E_PATH")?;
    if let Ty::Labels(values) = t {
        for value in values {
            need(
                value.starts_with('/')
                    && !value.starts_with("//")
                    && !value.contains(['?', '#', '\\', '%'])
                    && !value.split('/').any(|part| matches!(part, "." | ".."))
                    && value.chars().all(|c| !c.is_control() && !c.is_whitespace()),
                "E_PATH",
            )?;
        }
    }
    Ok(())
}

impl<'h> Context<'_, 'h> {
    fn grant(&mut self, role: &str, alias: &str, c: &str, to: &str, arg: &Ty) -> R<&'h Json> {
        let site = format!("{}.{role}", self.site);
        let grant = self.host.key("grants")?.key(&site)?;
        let mut keys = COMMON.to_vec();
        match role {
            "task" => keys.push("mode"),
            "http" => keys.extend(["method", "origin", "secret", "headers"]),
            _ => {}
        }
        grant.keys(&keys)?;
        id(grant.key("contract")?.text()?)?;
        caps(c, grant)?;
        need(
            grant.key("public")?.boolean()? && grant.key("name")?.text()? == id(alias)?,
            "E_GRANT",
        )?;
        let timeout = grant.key("timeout")?.int()?;
        self.proof.timeout_s = self.proof.timeout_s.max(sec(to)?);
        need(
            u32::try_from(timeout).is_ok() && timeout >= sec(to)?,
            "E_TIMEOUT",
        )?;
        let fence = grant.key("fence")?.boolean()?;
        let dedup = grant.key("dedup")?.boolean()?;
        need(!dedup || fence, "E_FENCE")?;
        need(arg.subset(&self.ty(grant.key("arg")?.text()?)?), "E_ARG")?;
        if role == "writer" {
            arg.list()?.2.fits(self.program.cap)?;
        } else {
            arg.fits(self.program.cap)?;
        }
        self.proof.note("grant", &site)?;
        need(self.claimed.insert(site), "E_DUPLICATE")?;
        Ok(grant)
    }

    pub(super) fn simple(&mut self, role: &str, alias: &str, c: &str, to: &str, arg: &Ty) -> R<Ty> {
        let g = self.grant(role, alias, c, to, arg)?;
        let mutation = g.key("mutates")?.boolean()?;
        if role == "reader" {
            need(!mutation, "E_READER")?;
        }
        if role == "writer" {
            need(mutation && g.key("dedup")?.boolean()?, "E_FENCE")?;
        }
        let t = self.ty(g.key("result")?.text()?)?;
        t.fits(self.program.cap)?;
        Ok(t)
    }

    fn http(&mut self, args: &[&str], env: &Env) -> R<&'h Json> {
        let [
            method,
            target,
            url,
            permissions,
            secret,
            to,
            _,
            _,
            hdr,
            qry,
            body,
        ] = args
        else {
            return Err("E_HTTP");
        };
        let mut data = Env::new();
        for (k, raw) in [("path", url), ("hdr", hdr), ("qry", qry), ("body", body)] {
            data.insert(k.into(), self.eval(raw, env)?);
        }
        let request = Ty::Record(data);
        let g = self.grant("http", target, permissions, to, &request)?;
        need(
            matches!(
                *method,
                "GET" | "HEAD" | "OPTIONS" | "PATCH" | "POST" | "DELETE" | "PUT"
            ),
            "E_METHOD",
        )?;
        need(
            g.key("method")?.text()? == *method && g.key("secret")?.text()? == id(secret)?,
            "E_GRANT",
        )?;
        let mutation = g.key("mutates")?.boolean()?;
        need(
            mutation || matches!(*method, "GET" | "HEAD" | "OPTIONS"),
            "E_MUTATION",
        )?;
        need(sec(to)? <= 60, "E_TIMEOUT")?;
        origin(g.key("origin")?.text()?)?;
        headers(g, request.field("hdr")?)?;
        path(request.field("path")?)?;
        crate::expr::http_path(url, env)?;
        need(matches!(request.field("qry")?, Ty::Record(_)), "E_QUERY")?;
        self.proof
            .note("adapter", "normalize final headers, path and wire data")?;
        Ok(g)
    }

    pub(super) fn action(&mut self, n: &Node<'_>, env: &Env, local: &mut Local<'_>) -> R<Ty> {
        let m = &mut local.metrics;
        m.retries = self.attempts(n, &mut m.delay_s)?;
        m.sends = counts::add(m.retries, 1)?;
        let (g, to, hb, key) = match (n.op, n.args.as_slice()) {
            ("task", [mode, alias, c, to, hb, key, token, raw]) => {
                let arg = self.eval(raw, env)?;
                let grant = self.grant("task", alias, c, to, &arg)?;
                need(
                    matches!(*mode, "req" | "sync" | "token")
                        && grant.key("mode")?.text()? == *mode,
                    "E_MODE",
                )?;
                if *mode == "token" {
                    m.tokens = m.sends;
                    need(*token == "ctx.task.token", "E_TOKEN")?;
                } else {
                    need(*token == "none", "E_TOKEN")?;
                }
                (grant, to, hb, key)
            }
            ("http", [_, _, _, _, _, to, hb, key, _, _, _]) => {
                (self.http(&n.args, env)?, to, hb, key)
            }
            _ => return Err("E_ACTION"),
        };
        if *hb != "none" {
            let interval = sec(hb)?;
            let beats = self.limit("heartbeats_per_attempt")?;
            need(
                beats > 0 && interval > 1 && interval < sec(to)?,
                "E_HEARTBEAT",
            )?;
            m.beats = counts::product(m.sends, beats, self.proof)?;
        }
        let mutation = g.key("mutates")?.boolean()?;
        match *key {
            "logical" => need(mutation && g.key("dedup")?.boolean()?, "E_FENCE")?,
            "none" => need(!mutation || m.retries == 0, "E_IDEM")?,
            _ => return Err("E_KEY"),
        }
        self.ty(g.key("result")?.text()?)
    }

    pub(super) fn observe(&mut self, n: &Node<'_>, local: &mut Local<'_>) -> R<Ty> {
        let [kind] = n.args.as_slice() else {
            return Err("E_OBSERVE");
        };
        need(
            self.host.key("observe")?.key(&self.site)?.text()? == *kind,
            "E_OBSERVE",
        )?;
        self.observed.insert(self.site.clone());
        local.metrics.observations = 1;
        match *kind {
            "time" => Ok(Ty::Instant(-62135596800, 253402300799)),
            "uuid" => Ok(Ty::Text(36, 36)),
            "random" => Ok(Ty::Int(0, i64::MAX)),
            _ => Err("E_OBSERVE"),
        }
    }
}
