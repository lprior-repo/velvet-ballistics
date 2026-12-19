use super::{Calls, Method, excluded};
use quote::ToTokens;
use std::{collections::BTreeMap, path::Path};
use syn::{Block, FnArg, ImplItem, Item, Pat, Signature, Type, visit::Visit};

#[derive(Default)]
pub(super) struct Borrowed {
    entries: BTreeMap<String, String>,
}

impl Borrowed {
    pub(super) fn collect(
        &mut self,
        path: &Path,
        items: &[Item],
        methods: &mut BTreeMap<String, Method>,
    ) -> Result<(), String> {
        for item in items {
            match item {
                Item::Fn(f) if !excluded(&f.attrs) => {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .ok_or("invalid shard module")?;
                    self.register(stem, &f.sig, &f.block, f, methods)?;
                }
                Item::Impl(i) if !excluded(&i.attrs) => {
                    let Type::Path(p) = &*i.self_ty else { continue };
                    let Some(owner) = p.path.segments.last() else {
                        continue;
                    };
                    if owner.ident == "Shard" {
                        continue;
                    }
                    for member in &i.items {
                        if let ImplItem::Fn(f) = member
                            && !excluded(&f.attrs)
                        {
                            self.register(&owner.ident.to_string(), &f.sig, &f.block, f, methods)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn register(
        &mut self,
        owner: &str,
        sig: &Signature,
        body: &Block,
        item: &impl ToTokens,
        methods: &mut BTreeMap<String, Method>,
    ) -> Result<(), String> {
        for (position, arg) in sig
            .inputs
            .iter()
            .filter_map(|a| match a {
                FnArg::Typed(p) => Some(p),
                _ => None,
            })
            .enumerate()
        {
            let Type::Reference(r) = &*arg.ty else {
                continue;
            };
            let Type::Path(p) = &*r.elem else { continue };
            if !p.path.segments.last().is_some_and(|s| s.ident == "Shard") {
                continue;
            }
            let Pat::Ident(name) = &*arg.pat else {
                return Err("destructured shard parameter".into());
            };
            if position != 0 || sig.asyncness.is_some() {
                return Err(format!("unsupported shard parameter in {}", sig.ident));
            }
            let key = if sig.receiver().is_some() {
                sig.ident.to_string()
            } else {
                format!("{owner}__{}", sig.ident)
            };
            let node = format!("via_{owner}__{}", sig.ident);
            let mut calls = Calls {
                borrowed: Some(name.ident.to_string()),
                ..Calls::default()
            };
            calls.visit_block(body);
            let method = Method {
                controls: String::new(),
                digest: blake3::hash(item.to_token_stream().to_string().as_bytes()),
                calls,
            };
            if self.entries.insert(key.clone(), node.clone()).is_some()
                || methods.insert(node, method).is_some()
            {
                return Err(format!("ambiguous borrowed shard helper {key}"));
            }
        }
        Ok(())
    }

    pub(super) fn resolve(&self, name: &str) -> Result<&str, String> {
        if let Some(target) = self.entries.get(name) {
            return Ok(target);
        }
        let mut candidates = self
            .entries
            .iter()
            .filter(|(key, _)| key.rsplit_once("__").is_some_and(|(_, f)| f == name));
        match (candidates.next(), candidates.next()) {
            (Some((_, target)), None) => Ok(target),
            _ => Err(format!("unresolved borrowed shard helper {name}")),
        }
    }
}
