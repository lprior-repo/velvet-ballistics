//! Declaration lookup, host/source meets, and annotation lowering.
use std::collections::{BTreeMap, BTreeSet};

use crate::ast::{Name, Type, TypeDecl};
use crate::diag::{Code, Phase};

use super::lower::{self, Declarations};
use super::{Ty, finding};

#[derive(Clone, Debug)]
pub struct Types {
    effective: BTreeMap<String, Ty>,
    source: BTreeMap<String, Ty>,
    host: BTreeMap<String, Ty>,
}

impl Types {
    /// Resolve source declarations after their host counterparts, including forward references.
    pub fn resolve(host: &[TypeDecl], source: &[TypeDecl]) -> Phase<Self> {
        let host_types =
            BTreeMap::from_iter(host.iter().map(|decl| (decl.name.text.clone(), decl)));
        let source_types =
            BTreeMap::from_iter(source.iter().map(|decl| (decl.name.text.clone(), decl)));
        if host.len() != host_types.len() || source.len() != source_types.len() {
            let _name = source
                .iter()
                .map(|decl| decl.name.text.clone())
                .collect::<BTreeSet<_>>();
            let duplicate = source.iter().find(|decl| {
                source
                    .iter()
                    .filter(|other| other.name.text == decl.name.text)
                    .count()
                    > 1
            });
            return Err(vec![finding(
                Code::Duplicate,
                duplicate.map_or(super::no_span(), |decl| decl.name.span),
                "type declaration",
                "unique type names",
            )]);
        }
        let mut declarations = DeclarationEnv {
            host: &host_types,
            source: &source_types,
            host_done: BTreeMap::new(),
            source_done: BTreeMap::new(),
            visiting: BTreeSet::new(),
        };
        declarations.add_problem()?;
        for name in source_types.keys() {
            declarations.expand(name)?;
        }
        for name in host_types.keys() {
            declarations.expand_host(name)?;
        }
        let mut effective = BTreeMap::new();
        let names = host_types.keys().chain(source_types.keys());
        for name in names {
            let value = declarations.effective(name)?;
            effective.insert(name.clone(), value);
        }
        Ok(Self {
            effective,
            source: declarations.source_done,
            host: declarations.host_done,
        })
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Ty> {
        self.effective.get(name)
    }

    #[must_use]
    pub fn source(&self, name: &str) -> Option<&Ty> {
        self.source.get(name)
    }

    #[must_use]
    pub fn host(&self, name: &str) -> Option<&Ty> {
        self.host.get(name)
    }

    pub fn lower(&self, ty: &Type) -> Phase<Ty> {
        let mut env = AnnotationEnv { types: self };
        let result = lower::lower(&mut env, ty)?;
        lower::validate_siblings(&result)?;
        Ok(result)
    }

    /// Apply a host type to a source annotation. An absent host declaration adds no restriction.
    pub fn effective_type(&self, name: &str, source: &Type) -> Phase<Ty> {
        let source_type = self.lower(source)?;
        match self.host.get(name) {
            Some(host) => {
                let met = host.meet(&source_type)?;
                if !source_type.is_subset(&met)? {
                    return Err(vec![finding(
                        Code::Widen,
                        source.span,
                        "host/source bounds",
                        "source within host",
                    )]);
                }
                if !met.is_closed() {
                    return Err(super::type_error(source.span, "closed effective type"));
                }
                Ok(met)
            }
            None => Ok(source_type),
        }
    }
}

struct DeclarationEnv<'a> {
    host: &'a BTreeMap<String, &'a TypeDecl>,
    source: &'a BTreeMap<String, &'a TypeDecl>,
    host_done: BTreeMap<String, Ty>,
    source_done: BTreeMap<String, Ty>,
    visiting: BTreeSet<String>,
}

impl DeclarationEnv<'_> {
    fn add_problem(&mut self) -> Phase<()> {
        self.source_done.insert(
            "problem".to_owned(),
            Ty::one(super::Alt::Record(super::Record {
                fields: BTreeMap::from_iter([
                    ("cause".to_owned(), problem_field("cause", 256)),
                    ("class".to_owned(), problem_field("class", 64)),
                    ("code".to_owned(), problem_field("code", 64)),
                    ("origin".to_owned(), problem_field("origin", 64)),
                ]),
                open: false,
                len: super::Len::exact(4),
                len_written: true,
                rest: None,
            })),
        );
        Ok(())
    }

    fn expand(&mut self, name: &str) -> Phase<()> {
        if self.source_done.contains_key(name) {
            return Ok(());
        }
        if !self.visiting.insert(name.to_owned()) {
            let span = self
                .source
                .get(name)
                .map_or(super::no_span(), |decl| decl.name.span);
            return Err(vec![finding(
                Code::Cycle,
                span,
                "type declaration",
                "acyclic expansion",
            )]);
        }
        let Some(decl) = self.source.get(name).copied() else {
            self.visiting.remove(name);
            return Err(vec![finding(
                Code::Unknown,
                super::no_span(),
                "type reference",
                name,
            )]);
        };
        let result = self.lower_decl(decl);
        self.visiting.remove(name);
        let ty = result?;
        self.source_done.insert(name.to_owned(), ty);
        Ok(())
    }

    fn expand_host(&mut self, name: &str) -> Phase<()> {
        if self.host_done.contains_key(name) {
            return Ok(());
        }
        if !self.visiting.insert(format!("host:{name}")) {
            return Err(vec![finding(
                Code::Cycle,
                super::no_span(),
                "host type declaration",
                "acyclic expansion",
            )]);
        }
        let Some(decl) = self.host.get(name).copied() else {
            self.visiting.remove(&format!("host:{name}"));
            return Ok(());
        };
        let result = self.lower_host_decl(decl);
        self.visiting.remove(&format!("host:{name}"));
        let ty = result?;
        self.host_done.insert(name.to_owned(), ty);
        Ok(())
    }

    fn lower_decl(&mut self, decl: &TypeDecl) -> Phase<Ty> {
        let mut annotation = AnnotationEnv {
            types: &Types {
                effective: self.source_done.clone(),
                source: self.source_done.clone(),
                host: self.host_done.clone(),
            },
        };
        let source = lower::lower(&mut annotation, &decl.ty)?;
        if self.host.contains_key(&decl.name.text) {
            self.expand_host(&decl.name.text)?;
            let host_type = self.host_done.get(&decl.name.text).ok_or_else(|| {
                vec![finding(
                    Code::Unknown,
                    decl.name.span,
                    "host declaration",
                    &decl.name.text,
                )]
            })?;
            let met = host_type.meet(&source)?;
            if !source.is_subset(&met)? {
                return Err(vec![finding(
                    Code::Widen,
                    decl.ty.span,
                    "host/source bounds",
                    "source within host",
                )]);
            }
            Ok(met)
        } else {
            Ok(source)
        }
    }

    fn lower_host_decl(&mut self, decl: &TypeDecl) -> Phase<Ty> {
        let mut annotation = AnnotationEnv {
            types: &Types {
                effective: self.host_done.clone(),
                source: BTreeMap::new(),
                host: self.host_done.clone(),
            },
        };
        let ty = lower::lower(&mut annotation, &decl.ty)?;
        lower::validate_siblings(&ty)?;
        Ok(ty)
    }

    fn effective(&self, name: &str) -> Phase<Ty> {
        let source = self.source_done.get(name);
        let host = self.host_done.get(name);
        match (source, host) {
            (Some(source), Some(host)) => host.meet(source),
            (Some(source), None) => Ok(source.clone()),
            (None, Some(host)) => Ok(host.clone()),
            (None, None) => Err(vec![finding(
                Code::Unknown,
                super::no_span(),
                "type reference",
                name,
            )]),
        }
    }
}

struct AnnotationEnv<'a> {
    types: &'a Types,
}

impl Declarations for AnnotationEnv<'_> {
    fn named(&mut self, name: &Name, _depth: usize) -> Phase<Ty> {
        self.types.get(&name.text).cloned().ok_or_else(|| {
            vec![finding(
                Code::Unknown,
                name.span,
                "type reference",
                &name.text,
            )]
        })
    }
}

impl Declarations for DeclarationEnv<'_> {
    fn named(&mut self, name: &Name, _depth: usize) -> Phase<Ty> {
        if self.source.contains_key(&name.text) {
            self.expand(&name.text)?;
            self.source_done.get(&name.text).cloned().ok_or_else(|| {
                vec![finding(
                    Code::Unknown,
                    name.span,
                    "type reference",
                    &name.text,
                )]
            })
        } else {
            self.expand_host(&name.text)?;
            self.host_done.get(&name.text).cloned().ok_or_else(|| {
                vec![finding(
                    Code::Unknown,
                    name.span,
                    "type reference",
                    &name.text,
                )]
            })
        }
    }
}

fn problem_field(name: &str, max: u64) -> super::Field {
    let text = Ty::one(super::Alt::Str {
        text: super::Text::Any,
        len: super::Len {
            ranges: vec![super::LenRange {
                lo: 0,
                hi: Some(max),
            }],
            len_written: true,
        },
    });
    super::Field {
        presence: crate::ast::Presence::Plain,
        wire: name.to_owned(),
        ty: text,
    }
}
