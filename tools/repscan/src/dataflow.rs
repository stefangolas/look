//! REP-2 data-flow representation rules.
//!
//! The rules are syntactic and intra-procedural: a tag environment maps local
//! bindings, field accesses, tuple destructuring and calls to tagged functions
//! to a representation form. No regex is used to parse Rust. Kernel vocabulary
//! (entities, identity/tolerance/certified names, scan scope) is read
//! from `loop/registry/profile.toml`; this file names no kernel type.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Attribute, BinOp, Expr, GenericArgument, ImplItem, Item, Lit, Pat, ReturnType, Stmt, Type,
};

#[derive(Clone, Default)]
pub struct Profile {
    pub entities: Vec<String>,
    pub entity_hints: Vec<(String, String)>,
    pub geometric_patterns: Vec<String>,
    pub identity_patterns: Vec<String>,
    pub incidence_patterns: Vec<String>,
    pub tolerance_patterns: Vec<String>,
    pub certified_patterns: Vec<String>,
    pub coordinate_patterns: Vec<String>,
    pub residual_patterns: Vec<String>,
    pub set_types: Vec<String>,
    pub map_types: Vec<String>,
    pub tag_files: Vec<String>,
    pub boolean_globs: Vec<String>,
}

fn parse_sections(text: &str) -> Vec<(String, BTreeMap<String, String>)> {
    let mut out = Vec::new();
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line
            .strip_prefix("[[")
            .and_then(|rest| rest.strip_suffix("]]"))
        {
            if let Some(section) = current.take() {
                out.push(section);
            }
            current = Some((name.trim().to_string(), BTreeMap::new()));
            continue;
        }
        if line.starts_with('[') {
            if let Some(section) = current.take() {
                out.push(section);
            }
            current = Some((
                line.trim_matches(['[', ']']).trim().to_string(),
                BTreeMap::new(),
            ));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some((_, map)) = current.as_mut() else {
            continue;
        };
        let value = value.trim();
        let value = if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
            value[1..value.len() - 1].to_string()
        } else {
            value.to_string()
        };
        map.insert(key.trim().to_string(), value);
    }
    if let Some(section) = current {
        out.push(section);
    }
    out
}

pub fn load_profile(root: &Path, explicit: Option<&str>) -> Result<Profile, String> {
    let path = match explicit {
        Some(path) => {
            let p = PathBuf::from(path);
            if p.is_absolute() {
                p
            } else {
                root.join(path)
            }
        }
        None => root.join("loop/registry/profile.toml"),
    };
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read profile {}: {e}", path.display()))?;
    let mut profile = Profile::default();
    for (section, map) in parse_sections(&text) {
        let name = map.get("name").cloned().unwrap_or_default();
        let pattern = map
            .get("pattern")
            .cloned()
            .or_else(|| map.get("token").cloned())
            .unwrap_or_default();
        let entity = map.get("entity").cloned().unwrap_or_default();
        match section.as_str() {
            "entity" => profile.entities.push(name),
            "entity_hint" => profile.entity_hints.push((entity, pattern)),
            "geometric_type" => profile.geometric_patterns.push(pattern),
            "identity_name" => profile.identity_patterns.push(pattern),
            "incidence_name" => profile.incidence_patterns.push(pattern),
            "tolerance_name" => profile.tolerance_patterns.push(pattern),
            "certified" => profile.certified_patterns.push(pattern),
            "coordinate_name" => profile.coordinate_patterns.push(pattern),
            "residual" => profile.residual_patterns.push(name),
            "set_type" => profile.set_types.push(name),
            "map_type" => profile.map_types.push(name),
            "tag_file" => profile
                .tag_files
                .push(map.get("path").cloned().unwrap_or(pattern)),
            "boolean_glob" => profile
                .boolean_globs
                .push(map.get("path").cloned().unwrap_or(pattern)),
            _ => {}
        }
    }
    if profile.entities.is_empty() {
        return Err(format!("profile {} has no entities", path.display()));
    }
    Ok(profile)
}

fn rel_key(rel: &str, name: &str) -> String {
    let tail = rel.replace('\\', "/");
    let tail = match tail.find("/src/") {
        Some(index) => &tail[index + 5..],
        None => tail.as_str(),
    };
    format!("{tail}::{name}")
}

fn type_last(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string()),
        Type::Reference(reference) => type_last(&reference.elem),
        Type::Paren(paren) => type_last(&paren.elem),
        Type::Group(group) => type_last(&group.elem),
        Type::Slice(slice) => type_last(&slice.elem),
        Type::Array(array) => type_last(&array.elem),
        _ => None,
    }
}

fn generic_types(ty: &Type) -> Vec<&Type> {
    let mut out = Vec::new();
    if let Type::Path(path) = ty {
        if let Some(segment) = path.path.segments.last() {
            if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
                for arg in &args.args {
                    if let GenericArgument::Type(inner) = arg {
                        out.push(inner);
                    }
                }
            }
        }
    }
    out
}

fn doc_text(attrs: &[Attribute]) -> String {
    let mut out = String::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(value) = &attr.meta {
            if let Expr::Lit(lit) = &value.value {
                if let Lit::Str(text) = &lit.lit {
                    out.push_str(&text.value());
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn extract_rep(text: &str) -> Option<String> {
    let start = text.find("@rep(")?;
    let rest = &text[start..];
    let end = rest.find(')')?;
    Some(rest[..=end].to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Form {
    pub entity: String,
    pub form: String,
    pub from: Option<String>,
}

fn parse_form(rep: &str) -> Option<Form> {
    let start = rep.find("@rep(")?;
    let rest = &rep[start + 5..];
    let end = rest.find(')')?;
    let body = &rest[..end];
    if body.trim_start().starts_with("none") {
        return None;
    }
    let mut entity = None;
    let mut form = None;
    let mut from = None;
    for field in body.split(',') {
        let Some((name, value)) = field.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match name.trim() {
            "entity" => entity = Some(value),
            "form" => form = Some(value),
            "from" => from = Some(value),
            _ => {}
        }
    }
    Some(Form {
        entity: entity?,
        form: form?,
        from,
    })
}

#[derive(Default)]
struct TagIndex {
    by_item: HashMap<String, Form>,
    fn_by_name: HashMap<String, Vec<Form>>,
    field_by_name: HashMap<String, Vec<Form>>,
    struct_fields: HashMap<String, HashMap<String, Form>>,
}

impl TagIndex {
    fn insert_item(&mut self, key: &str, form: Form) {
        self.by_item.insert(key.to_string(), form.clone());
        let tail = key.rsplit("::").next().unwrap_or(key);
        if let Some(name) = tail.strip_suffix("()") {
            self.fn_by_name
                .entry(name.to_string())
                .or_default()
                .push(form.clone());
            let mut parts: Vec<&str> = key.split("::").collect();
            let _ = parts.pop();
            if let Some(owner) = parts.pop() {
                self.struct_fields
                    .entry(owner.to_string())
                    .or_default()
                    .entry(format!("{name}()"))
                    .or_insert(form);
            }
        } else {
            self.field_by_name
                .entry(tail.to_string())
                .or_default()
                .push(form.clone());
            let mut parts: Vec<&str> = key.split("::").collect();
            let _ = parts.pop();
            if let Some(owner) = parts.pop() {
                self.struct_fields
                    .entry(owner.to_string())
                    .or_default()
                    .entry(tail.to_string())
                    .or_insert(form);
            }
        }
    }
}

struct TagCollector<'a> {
    rel: &'a str,
    out: Vec<(String, String)>,
    modules: Vec<String>,
}

fn module_prefix(modules: &[String]) -> String {
    if modules.is_empty() {
        String::new()
    } else {
        format!("{}::", modules.join("::"))
    }
}

impl Visit<'_> for TagCollector<'_> {
    fn visit_item_mod(&mut self, node: &syn::ItemMod) {
        self.modules.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.modules.pop();
    }

    fn visit_item_struct(&mut self, node: &syn::ItemStruct) {
        let name = node.ident.to_string();
        let prefix = module_prefix(&self.modules);
        if let syn::Fields::Named(named) = &node.fields {
            for field in &named.named {
                if let Some(ident) = &field.ident {
                    if let Some(rep) = extract_rep(&doc_text(&field.attrs)) {
                        self.out
                            .push((rel_key(self.rel, &format!("{prefix}{name}::{ident}")), rep));
                    }
                }
            }
        }
        visit::visit_item_struct(self, node);
    }

    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        if let Some(rep) = extract_rep(&doc_text(&node.attrs)) {
            let prefix = module_prefix(&self.modules);
            self.out.push((
                rel_key(self.rel, &format!("{prefix}{}()", node.sig.ident)),
                rep,
            ));
        }
        visit::visit_item_fn(self, node);
    }

    fn visit_item_impl(&mut self, node: &syn::ItemImpl) {
        let owner = type_last(&node.self_ty).unwrap_or_default();
        let prefix = module_prefix(&self.modules);
        for item in &node.items {
            if let ImplItem::Fn(func) = item {
                if let Some(rep) = extract_rep(&doc_text(&func.attrs)) {
                    self.out.push((
                        rel_key(self.rel, &format!("{prefix}{owner}::{}()", func.sig.ident)),
                        rep,
                    ));
                }
            }
        }
        visit::visit_item_impl(self, node);
    }
}

fn load_tag_index(root: &Path, parsed: &[Parsed]) -> Result<TagIndex, String> {
    let mut index = TagIndex::default();
    let tags_path = root.join("loop/registry/tags.toml");
    if tags_path.exists() {
        let text = fs::read_to_string(&tags_path)
            .map_err(|e| format!("cannot read {}: {e}", tags_path.display()))?;
        for (name, map) in parse_sections(&text) {
            if name != "tag" {
                continue;
            }
            let item = map.get("item").cloned().unwrap_or_default();
            let rep = map.get("rep").cloned().unwrap_or_default();
            if let Some(form) = parse_form(&rep) {
                index.insert_item(&item, form);
            }
        }
    }
    for file in parsed {
        let mut collector = TagCollector {
            rel: &file.rel,
            out: Vec::new(),
            modules: Vec::new(),
        };
        collector.visit_file(&file.file);
        for (key, rep) in collector.out {
            if let Some(form) = parse_form(&rep) {
                index.insert_item(&key, form);
            }
        }
    }
    Ok(index)
}

pub struct Parsed {
    pub rel: String,
    pub source: String,
    pub file: syn::File,
}

fn parse_file(rel: &str, source: String) -> Result<Parsed, String> {
    let file = syn::parse_file(&source).map_err(|e| format!("cannot parse {rel}: {e}"))?;
    Ok(Parsed {
        rel: rel.to_string(),
        source,
        file,
    })
}

fn load_paths(root: &Path, rels: &[String]) -> Result<Vec<Parsed>, String> {
    let mut out = Vec::new();
    for rel in rels {
        let path = root.join(rel);
        let source = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        out.push(parse_file(rel, source)?);
    }
    Ok(out)
}

fn has_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .meta
                .to_token_stream()
                .to_string()
                .replace(' ', "")
                .contains("test")
    })
}

fn ident_tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            if !current.is_empty() {
                tokens.push(current.to_ascii_lowercase());
                current.clear();
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !current.is_empty() {
            tokens.push(current.to_ascii_lowercase());
            current.clear();
        }
        current.push(ch);
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    if !current.is_empty() {
        tokens.push(current.to_ascii_lowercase());
    }
    tokens
}

fn matches_token(name: &str, patterns: &[String]) -> bool {
    let tokens = ident_tokens(name);
    let lower = name.to_ascii_lowercase();
    patterns.iter().any(|pattern| {
        let p = pattern.to_ascii_lowercase();
        tokens.iter().any(|token| token == &p) || lower == p || (p.len() > 3 && lower.contains(&p))
    })
}

fn infer_entity(name: &str, profile: &Profile) -> String {
    let lower = name.to_ascii_lowercase();
    for (entity, token) in &profile.entity_hints {
        if lower.contains(&token.to_ascii_lowercase()) {
            return entity.clone();
        }
    }
    "Other".to_string()
}

fn is_tolerance(name: &str, profile: &Profile) -> bool {
    matches_token(name, &profile.tolerance_patterns)
}

fn expr_text(expr: &Expr) -> String {
    expr.to_token_stream().to_string()
}

fn is_candidate(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Path(_)
            | Expr::Field(_)
            | Expr::MethodCall(_)
            | Expr::Call(_)
            | Expr::Index(_)
            | Expr::Cast(_)
            | Expr::Unary(_)
            | Expr::Try(_)
            | Expr::Reference(_)
            | Expr::Paren(_)
            | Expr::Group(_)
            | Expr::Tuple(_)
            | Expr::Array(_)
    )
}

fn is_bits_expr(expr: &Expr) -> bool {
    match expr {
        Expr::MethodCall(call) => {
            call.method == "to_bits"
                || call.args.iter().any(is_bits_expr)
                || is_bits_expr(&call.receiver)
        }
        Expr::Call(call) => {
            let text = call.func.to_token_stream().to_string();
            text.contains("bits3") || call.args.iter().any(is_bits_expr)
        }
        Expr::Paren(paren) => is_bits_expr(&paren.expr),
        Expr::Group(group) => is_bits_expr(&group.expr),
        Expr::Reference(reference) => is_bits_expr(&reference.expr),
        Expr::Cast(cast) => is_bits_expr(&cast.expr),
        Expr::Index(index) => is_bits_expr(&index.expr),
        Expr::Binary(binary) => is_bits_expr(&binary.left) || is_bits_expr(&binary.right),
        _ => {
            let text = expr_text(expr).to_ascii_lowercase();
            text.contains("to_bits") || text.contains("bits3")
        }
    }
}

fn is_tolerance_expr(expr: &Expr, profile: &Profile) -> bool {
    match expr {
        Expr::Path(path) => path
            .path
            .segments
            .last()
            .is_some_and(|segment| is_tolerance(&segment.ident.to_string(), profile)),
        Expr::Binary(binary) => {
            is_tolerance_expr(&binary.left, profile) || is_tolerance_expr(&binary.right, profile)
        }
        Expr::Paren(paren) => is_tolerance_expr(&paren.expr, profile),
        Expr::Group(group) => is_tolerance_expr(&group.expr, profile),
        Expr::Cast(cast) => is_tolerance_expr(&cast.expr, profile),
        _ => {
            let text = expr_text(expr);
            let tokens = ident_tokens(&text);
            profile.tolerance_patterns.iter().any(|pattern| {
                let p = pattern.to_ascii_lowercase();
                tokens.iter().any(|token| token == &p) || text.to_ascii_lowercase().contains(&p)
            })
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub file: String,
    pub line: u32,
    pub function: String,
    pub rule: String,
    pub entity: String,
    pub mechanism: String,
    pub forms: Vec<String>,
}

fn push_finding(
    out: &mut Vec<Finding>,
    file: &str,
    line: usize,
    function: &str,
    rule: &str,
    entity: &str,
    mechanism: &str,
    forms: Vec<String>,
) {
    out.push(Finding {
        file: file.to_string(),
        line: line as u32,
        function: function.to_string(),
        rule: rule.to_string(),
        entity: entity.to_string(),
        mechanism: mechanism.to_string(),
        forms,
    });
}

struct FnRef<'a> {
    name: String,
    ret: String,
    body: &'a syn::Block,
    line: usize,
    is_test: bool,
}

struct FnCollector<'a> {
    out: Vec<FnRef<'a>>,
    in_test: bool,
}

impl<'a> Visit<'a> for FnCollector<'a> {
    fn visit_item_mod(&mut self, node: &'a syn::ItemMod) {
        let is_test = node.ident.to_string().starts_with("test") || has_cfg_test(&node.attrs);
        let old = self.in_test;
        self.in_test |= is_test;
        visit::visit_item_mod(self, node);
        self.in_test = old;
    }

    fn visit_item_fn(&mut self, node: &'a syn::ItemFn) {
        let ret = match &node.sig.output {
            ReturnType::Type(_, ty) => ty.to_token_stream().to_string(),
            ReturnType::Default => String::new(),
        };
        let _ = &node.sig.inputs;
        self.out.push(FnRef {
            name: node.sig.ident.to_string(),
            ret,
            body: &node.block,
            line: node.sig.ident.span().start().line,
            is_test: self.in_test,
        });
        visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'a syn::ImplItemFn) {
        let ret = match &node.sig.output {
            ReturnType::Type(_, ty) => ty.to_token_stream().to_string(),
            ReturnType::Default => String::new(),
        };
        let _ = &node.sig.inputs;
        self.out.push(FnRef {
            name: node.sig.ident.to_string(),
            ret,
            body: &node.block,
            line: node.sig.ident.span().start().line,
            is_test: self.in_test,
        });
        visit::visit_impl_item_fn(self, node);
    }
}

fn functions(parsed: &Parsed) -> Vec<FnRef<'_>> {
    let mut collector = FnCollector {
        out: Vec::new(),
        in_test: false,
    };
    collector.visit_file(&parsed.file);
    collector.out
}

fn contract_allows(a: &Form, b: &Form, contracts: &[(String, String, String, String)]) -> bool {
    let (lo, hi) = if a.form <= b.form {
        (&a.form, &b.form)
    } else {
        (&b.form, &a.form)
    };
    contracts.iter().any(|(entity, x, y, relation)| {
        entity == &a.entity
            && ((x == lo && y == hi) || (x == hi && y == lo))
            && (relation == "identical" || relation == "bounded")
    })
}

#[derive(Clone, Debug, Default)]
pub struct PairAudit {
    pub inspected: usize,
    pub reported: usize,
    pub contracted: bool,
}

pub type PairAudits = BTreeMap<(String, String, String), PairAudit>;

fn pair_key(a: &Form, b: &Form) -> (String, String, String) {
    let (lo, hi) = if a.form <= b.form {
        (a.form.clone(), b.form.clone())
    } else {
        (b.form.clone(), a.form.clone())
    };
    (a.entity.clone(), lo, hi)
}

struct R2a<'a> {
    profile: &'a Profile,
    index: &'a TagIndex,
    contracts: &'a [(String, String, String, String)],
    file: &'a str,
    function: &'a str,
    env: HashMap<String, Form>,
    findings: Vec<Finding>,
    unresolved: usize,
    inspected: usize,
    pairs: &'a mut PairAudits,
}

impl R2a<'_> {
    fn resolve(&self, expr: &Expr) -> Option<Form> {
        match expr {
            Expr::Path(path) => {
                if path.path.segments.len() == 1 {
                    let name = path.path.segments[0].ident.to_string();
                    if let Some(form) = self.env.get(&name) {
                        return Some(form.clone());
                    }
                    if let Some(forms) = self.index.fn_by_name.get(&name) {
                        if let Some(form) = forms.first() {
                            return Some(form.clone());
                        }
                    }
                }
                None
            }
            Expr::Field(field) => {
                let name = field.member.to_token_stream().to_string();
                let base = self.resolve(&field.base);
                if let Some(forms) = self.index.field_by_name.get(&name) {
                    if let Some(base) = &base {
                        if let Some(form) = forms.iter().find(|form| form.entity == base.entity) {
                            return Some(form.clone());
                        }
                    }
                    if let Some(form) = forms.first() {
                        return Some(form.clone());
                    }
                }
                base
            }
            Expr::MethodCall(call) => {
                let name = call.method.to_string();
                if name == "clone"
                    || name == "to_bits"
                    || name == "copied"
                    || name == "unwrap"
                    || name == "unwrap_or"
                    || name == "unwrap_or_else"
                    || name == "unwrap_or_default"
                {
                    return self.resolve(&call.receiver);
                }
                if let Some(forms) = self.index.fn_by_name.get(&name) {
                    if let Some(form) = forms.first() {
                        return Some(form.clone());
                    }
                }
                self.resolve(&call.receiver)
            }
            Expr::Call(call) => {
                let name = call.func.to_token_stream().to_string();
                let name = name.rsplit("::").next().unwrap_or(&name).to_string();
                if let Some(forms) = self.index.fn_by_name.get(&name) {
                    if let Some(form) = forms.first() {
                        return Some(form.clone());
                    }
                }
                call.args.iter().find_map(|arg| self.resolve(arg))
            }
            Expr::Index(index) => self.resolve(&index.expr),
            Expr::Reference(reference) => self.resolve(&reference.expr),
            Expr::Paren(paren) => self.resolve(&paren.expr),
            Expr::Group(group) => self.resolve(&group.expr),
            Expr::Cast(cast) => self.resolve(&cast.expr),
            Expr::Unary(unary) => self.resolve(&unary.expr),
            Expr::Try(try_expr) => self.resolve(&try_expr.expr),
            Expr::Tuple(tuple) => tuple.elems.iter().find_map(|elem| self.resolve(elem)),
            Expr::Array(array) => array.elems.iter().find_map(|elem| self.resolve(elem)),
            _ => None,
        }
    }

    fn looks_tagged(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Field(field) => {
                let name = field.member.to_token_stream().to_string();
                self.index.field_by_name.contains_key(&name) || self.looks_tagged(&field.base)
            }
            Expr::MethodCall(call) => {
                self.index.fn_by_name.contains_key(&call.method.to_string())
                    || self.looks_tagged(&call.receiver)
            }
            Expr::Call(call) => {
                let name = call.func.to_token_stream().to_string();
                let name = name.rsplit("::").next().unwrap_or(&name);
                self.index.fn_by_name.contains_key(name)
            }
            Expr::Path(path) => {
                path.path.segments.len() == 1
                    && self
                        .index
                        .fn_by_name
                        .contains_key(&path.path.segments[0].ident.to_string())
            }
            Expr::Index(index) => self.looks_tagged(&index.expr),
            Expr::Reference(reference) => self.looks_tagged(&reference.expr),
            Expr::Paren(paren) => self.looks_tagged(&paren.expr),
            Expr::Group(group) => self.looks_tagged(&group.expr),
            Expr::Cast(cast) => self.looks_tagged(&cast.expr),
            Expr::Unary(unary) => self.looks_tagged(&unary.expr),
            Expr::Try(try_expr) => self.looks_tagged(&try_expr.expr),
            _ => false,
        }
    }

    fn bind_pat(&mut self, pat: &Pat, form: Option<Form>, rhs: &Expr) {
        match pat {
            Pat::Ident(ident) => {
                if let Some(form) = form {
                    self.env.insert(ident.ident.to_string(), form);
                }
            }
            Pat::Type(typed) => self.bind_pat(&typed.pat, form, rhs),
            Pat::Reference(reference) => self.bind_pat(&reference.pat, form, rhs),
            Pat::Paren(paren) => self.bind_pat(&paren.pat, form, rhs),
            Pat::Tuple(tuple) => {
                if let Expr::Tuple(rhs_tuple) = rhs {
                    for (pat, expr) in tuple.elems.iter().zip(rhs_tuple.elems.iter()) {
                        let form = self.resolve(expr);
                        self.bind_pat(pat, form, expr);
                    }
                } else if let Some(form) = form {
                    for elem in &tuple.elems {
                        self.bind_pat(elem, Some(form.clone()), rhs);
                    }
                }
            }
            Pat::TupleStruct(tuple) => {
                if let Some(form) = form {
                    for elem in &tuple.elems {
                        self.bind_pat(elem, Some(form.clone()), rhs);
                    }
                }
            }
            _ => {}
        }
    }

    fn cross_forms(&self) -> bool {
        let mut by_entity: HashMap<&str, HashSet<&str>> = HashMap::new();
        for form in self.env.values() {
            by_entity
                .entry(form.entity.as_str())
                .or_default()
                .insert(form.form.as_str());
        }
        by_entity.values().any(|set| set.len() >= 2)
    }

    fn flag(&mut self, line: usize, mechanism: &str, forms: Vec<String>) {
        let entity = forms
            .first()
            .and_then(|text| text.split('.').next())
            .unwrap_or("Other")
            .to_string();
        let entity = if self.profile.entities.iter().any(|e| e == &entity) {
            entity
        } else {
            infer_entity(self.function, self.profile)
        };
        push_finding(
            &mut self.findings,
            self.file,
            line,
            self.function,
            "R2-a",
            &entity,
            mechanism,
            forms,
        );
    }
}

impl Visit<'_> for R2a<'_> {
    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            let form = self.resolve(&init.expr);
            self.bind_pat(&node.pat, form, &init.expr);
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_assign(&mut self, node: &syn::ExprAssign) {
        if let Expr::Path(path) = &*node.left {
            if path.path.segments.len() == 1 {
                let name = path.path.segments[0].ident.to_string();
                if let Some(form) = self.resolve(&node.right) {
                    self.env.insert(name, form);
                }
            }
        }
        visit::visit_expr_assign(self, node);
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        let left = self.resolve(&node.left);
        let right = self.resolve(&node.right);
        let equality = matches!(node.op, BinOp::Eq(_) | BinOp::Ne(_));
        let ordering = matches!(
            node.op,
            BinOp::Le(_) | BinOp::Lt(_) | BinOp::Ge(_) | BinOp::Gt(_)
        );
        if equality || ordering {
            let left_tolerance = is_tolerance_expr(&node.left, self.profile);
            let right_tolerance = is_tolerance_expr(&node.right, self.profile);
            let tolerance = left_tolerance || right_tolerance;
            let bits = is_bits_expr(&node.left) && is_bits_expr(&node.right);
            let candidates = is_candidate(&node.left) && is_candidate(&node.right);
            let engaged = (candidates && (left.is_some() || right.is_some())) || bits || tolerance;
            if engaged {
                self.inspected += 1;
                let tagged_but_unresolved = (left.is_none() && self.looks_tagged(&node.left))
                    || (right.is_none() && self.looks_tagged(&node.right));
                let coordinate_unresolved = if tolerance && !bits {
                    if left_tolerance {
                        right.is_none()
                    } else {
                        left.is_none()
                    }
                } else {
                    false
                };
                if tagged_but_unresolved || coordinate_unresolved {
                    self.unresolved += 1;
                }
            }
        }
        if equality {
            if is_bits_expr(&node.left) && is_bits_expr(&node.right) {
                self.flag(
                    node.span().start().line,
                    "bits_equality",
                    vec!["bits.left".to_string(), "bits.right".to_string()],
                );
            } else if let (Some(a), Some(b)) = (&left, &right) {
                if a.entity == b.entity && a.form != b.form {
                    let contracted = contract_allows(a, b, self.contracts);
                    let audit = self.pairs.entry(pair_key(a, b)).or_default();
                    audit.inspected += 1;
                    audit.contracted |= contracted;
                    if !contracted {
                        audit.reported += 1;
                        self.flag(
                            node.span().start().line,
                            "form_equality",
                            vec![
                                format!("{}.{}", a.entity, a.form),
                                format!("{}.{}", b.entity, b.form),
                            ],
                        );
                    }
                }
            }
        }
        if ordering
            && (is_tolerance_expr(&node.right, self.profile)
                || is_tolerance_expr(&node.left, self.profile))
            && self.cross_forms()
        {
            if let (Some(a), Some(b)) = (&left, &right) {
                if a.entity == b.entity && a.form != b.form {
                    let contracted = contract_allows(a, b, self.contracts);
                    let audit = self.pairs.entry(pair_key(a, b)).or_default();
                    audit.inspected += 1;
                    audit.contracted |= contracted;
                    if !contracted {
                        audit.reported += 1;
                    }
                }
            }
            let forms = self
                .env
                .values()
                .map(|form| format!("{}.{}", form.entity, form.form))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            self.flag(node.span().start().line, "tolerance_compare", forms);
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if name == "get" || name == "entry" {
            if let Some(arg) = node.args.first() {
                let text = expr_text(arg).to_ascii_lowercase();
                let bits_key = is_bits_expr(arg)
                    || ident_tokens(&text).iter().any(|token| {
                        matches!(token.as_str(), "bits" | "bit" | "key" | "coordinate")
                    });
                if bits_key {
                    self.flag(
                        node.span().start().line,
                        "bits_key_lookup",
                        vec!["coordinate.bits".to_string(), "map.entry".to_string()],
                    );
                }
            }
        }
        visit::visit_expr_method_call(self, node);
    }
}

fn analyze_r2a(
    parsed: &Parsed,
    index: &TagIndex,
    profile: &Profile,
    contracts: &[(String, String, String, String)],
    out: &mut Vec<Finding>,
    unresolved: &mut usize,
    inspected: &mut usize,
    pairs: &mut PairAudits,
) {
    for function in functions(parsed) {
        if function.is_test {
            continue;
        }
        let mut visitor = R2a {
            profile,
            index,
            contracts,
            file: &parsed.rel,
            function: &function.name,
            env: HashMap::new(),
            findings: Vec::new(),
            unresolved: 0,
            inspected: 0,
            pairs,
        };
        visitor.visit_block(function.body);
        *unresolved += visitor.unresolved;
        *inspected += visitor.inspected;
        out.extend(visitor.findings);
    }
}

fn identity_return(function: &FnRef<'_>, profile: &Profile, index: &TagIndex) -> bool {
    let name_match = matches_token(&function.name, &profile.identity_patterns)
        || function.name.starts_with("find_")
        || function.name.starts_with("nearest")
        || function.name.contains("canonical")
        || function.name.contains("identity");
    let type_match = matches_token(&function.ret, &profile.identity_patterns)
        || function.ret.contains("Id")
        || function.ret.contains("Identity")
        || function.ret.contains("Key")
        || function.ret.contains("Index");
    let tag_match = index
        .fn_by_name
        .get(&function.name)
        .is_some_and(|forms| forms.iter().any(|form| form.form == "identity"));
    name_match || type_match || tag_match
}

fn analyze_r2b(parsed: &Parsed, index: &TagIndex, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test || !identity_return(&function, profile, index) {
            continue;
        }
        let text = function.body.to_token_stream().to_string();
        let lower = text.to_ascii_lowercase();
        let mut mechanisms = Vec::new();
        if lower.contains("to_bits") {
            mechanisms.push("to_bits_key");
        }
        if lower.contains("for ")
            && lower.contains("distance")
            && (lower.contains("best") || lower.contains("nearest") || lower.contains("min"))
        {
            mechanisms.push("nearest_search");
        }
        if profile
            .tolerance_patterns
            .iter()
            .any(|pattern| lower.contains(&pattern.to_ascii_lowercase()))
        {
            mechanisms.push("tolerance_match");
        }
        if mechanisms.is_empty() {
            continue;
        }
        let entity = infer_entity(&function.name, profile);
        push_finding(
            out,
            &parsed.rel,
            function.line,
            &function.name,
            "R2-b",
            &entity,
            &mechanisms.join("+"),
            Vec::new(),
        );
    }
}

struct R2c<'a> {
    file: &'a str,
    profile: &'a Profile,
    function: String,
    out: Vec<Finding>,
    struct_names: &'a HashSet<String>,
}

impl R2c<'_> {
    fn flag(&mut self, line: usize, mechanism: &str, forms: Vec<String>) {
        let entity = infer_entity(&self.function, self.profile);
        push_finding(
            &mut self.out,
            self.file,
            line,
            &self.function,
            "R2-c",
            &entity,
            mechanism,
            forms,
        );
    }

    fn identity_ish(&self, text: &str) -> bool {
        matches_token(text, &self.profile.identity_patterns)
            || matches_token(&self.function, &self.profile.identity_patterns)
            || ident_tokens(text)
                .iter()
                .any(|token| matches!(token.as_str(), "position" | "slot" | "local"))
    }
}

impl Visit<'_> for R2c<'_> {
    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.function = old;
    }

    fn visit_impl_item_fn(&mut self, node: &syn::ImplItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.function = old;
    }

    fn visit_type_path(&mut self, node: &syn::TypePath) {
        if let Some(segment) = node.path.segments.last() {
            let type_name = segment.ident.to_string();
            if self.profile.set_types.iter().any(|name| name == &type_name) {
                for inner in generic_types(&Type::Path(node.clone())) {
                    if let Some(element) = type_last(inner) {
                        if matches_token(&element, &self.profile.incidence_patterns)
                            || self.struct_names.contains(&element)
                        {
                            self.flag(
                                node.span().start().line,
                                "identity_set",
                                vec![format!("{type_name}<{element}>")],
                            );
                        }
                    }
                }
            }
        }
        visit::visit_type_path(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if name == "dedup_by" || name == "dedup_by_key" {
            let mut count = FieldCount::default();
            for arg in &node.args {
                count.visit_expr(arg);
            }
            let receiver = expr_text(&node.receiver);
            let hint = matches_token(&receiver, &self.profile.incidence_patterns)
                || matches_token(&receiver, &self.profile.identity_patterns)
                || self.profile.incidence_patterns.iter().any(|pattern| {
                    self.file
                        .to_ascii_lowercase()
                        .contains(&pattern.to_ascii_lowercase())
                });
            if count.names.len() <= 1 && hint {
                self.flag(
                    node.span().start().line,
                    "tau_only_dedup",
                    vec!["edge.full".to_string(), "edge.tau".to_string()],
                );
            }
        }
        if name == "unwrap_or" || name == "unwrap_or_else" {
            let receiver = expr_text(&node.receiver).to_ascii_lowercase();
            let argument = node
                .args
                .first()
                .map(|arg| expr_text(arg).to_ascii_lowercase())
                .unwrap_or_default();
            let fallback = argument.contains("max")
                || argument.contains("usize::max")
                || receiver.contains("try_from");
            if fallback && (self.identity_ish(&receiver) || self.identity_ish(&argument)) {
                self.flag(
                    node.span().start().line,
                    "id_fallback",
                    vec!["identity.try_from".to_string(), "identity.max".to_string()],
                );
            }
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        if matches!(node.op, BinOp::BitAnd(_)) {
            let left_literal = matches!(&*node.left, Expr::Lit(lit) if matches!(&lit.lit, Lit::Int(int) if int.to_token_stream().to_string().starts_with("0x")));
            let right_literal = matches!(&*node.right, Expr::Lit(lit) if matches!(&lit.lit, Lit::Int(int) if int.to_token_stream().to_string().starts_with("0x")));
            if left_literal || right_literal {
                let other = if left_literal {
                    expr_text(&node.right)
                } else {
                    expr_text(&node.left)
                };
                if self.identity_ish(&other) {
                    self.flag(
                        node.span().start().line,
                        "mask_identity",
                        vec!["identity.masked".to_string()],
                    );
                }
            }
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_expr_cast(&mut self, node: &syn::ExprCast) {
        let ty = type_last(&node.ty).unwrap_or_default();
        if matches!(ty.as_str(), "u8" | "u16" | "u32") {
            let inner = expr_text(&node.expr);
            if self.identity_ish(&inner) {
                self.flag(
                    node.span().start().line,
                    "narrow_identity",
                    vec![format!("identity.as_{ty}")],
                );
            }
        }
        visit::visit_expr_cast(self, node);
    }
}

#[derive(Default)]
struct FieldCount {
    names: HashSet<String>,
}

impl Visit<'_> for FieldCount {
    fn visit_expr_field(&mut self, node: &syn::ExprField) {
        self.names.insert(node.member.to_token_stream().to_string());
        visit::visit_expr_field(self, node);
    }
}

fn collect_struct_names(parsed: &Parsed) -> HashSet<String> {
    let mut out = HashSet::new();
    for item in &parsed.file.items {
        if let Item::Struct(item_struct) = item {
            out.insert(item_struct.ident.to_string());
        }
    }
    out
}

fn analyze_r2c(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    let struct_names = collect_struct_names(parsed);
    let mut visitor = R2c {
        file: &parsed.rel,
        profile,
        function: String::new(),
        out: Vec::new(),
        struct_names: &struct_names,
    };
    visitor.visit_file(&parsed.file);
    out.extend(visitor.out);
}

struct WeaknessVisitor<'a> {
    profile: &'a Profile,
    hits: Vec<&'static str>,
}

fn body_has_weakness(body: &syn::Block, profile: &Profile) -> Vec<&'static str> {
    let mut visitor = WeaknessVisitor {
        profile,
        hits: Vec::new(),
    };
    visitor.visit_block(body);
    visitor.hits
}

impl Visit<'_> for WeaknessVisitor<'_> {
    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        if matches!(
            node.op,
            BinOp::Le(_) | BinOp::Lt(_) | BinOp::Ge(_) | BinOp::Gt(_)
        ) && (is_tolerance_expr(&node.right, self.profile)
            || is_tolerance_expr(&node.left, self.profile))
            && !self.hits.contains(&"tolerance")
        {
            self.hits.push("tolerance");
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        match node.method.to_string().as_str() {
            "clamp" => {
                if !self.hits.contains(&"clamp") {
                    self.hits.push("clamp");
                }
            }
            "round" => {
                if !self.hits.contains(&"round") {
                    self.hits.push("round");
                }
            }
            "unwrap_or" | "unwrap_or_else" | "unwrap_or_default" => {
                if !self.hits.contains(&"unwrap_or") {
                    self.hits.push("unwrap_or");
                }
            }
            _ => {}
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_expr_match(&mut self, node: &syn::ExprMatch) {
        let text = node.to_token_stream().to_string().replace(' ', "");
        if text.contains("_=>")
            && (text.contains("left") || text.contains("input") || text.contains("value"))
            && !self.hits.contains(&"fallback_arm")
        {
            self.hits.push("fallback_arm");
        }
        if text.contains("for") && text.contains("distance") && !self.hits.contains(&"nearest") {
            self.hits.push("nearest");
        }
        visit::visit_expr_match(self, node);
    }

    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            let text = expr_text(&init.expr);
            let lower = text.to_ascii_lowercase();
            if (lower.contains("0.0") || lower.contains("1.0")) && !self.hits.contains(&"snap") {
                if let Pat::Ident(ident) = &node.pat {
                    let name = ident.ident.to_string();
                    if matches_token(&name, &self.profile.coordinate_patterns) {
                        self.hits.push("snap");
                    }
                }
            }
        }
        visit::visit_local(self, node);
    }
}

fn has_certified(body: &syn::Block, profile: &Profile) -> Option<usize> {
    struct Certified<'a> {
        profile: &'a Profile,
        line: Option<usize>,
    }
    impl Visit<'_> for Certified<'_> {
        fn visit_expr_path(&mut self, node: &syn::ExprPath) {
            let text = node.to_token_stream().to_string();
            if self
                .profile
                .certified_patterns
                .iter()
                .any(|pattern| text.contains(pattern))
            {
                self.line.get_or_insert(node.span().start().line);
            }
            visit::visit_expr_path(self, node);
        }
        fn visit_expr_call(&mut self, node: &syn::ExprCall) {
            let text = node.func.to_token_stream().to_string();
            if self
                .profile
                .certified_patterns
                .iter()
                .any(|pattern| text.contains(pattern))
            {
                self.line.get_or_insert(node.span().start().line);
            }
            visit::visit_expr_call(self, node);
        }
        fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
            let name = node.method.to_string();
            if self
                .profile
                .certified_patterns
                .iter()
                .any(|pattern| name.contains(pattern))
            {
                self.line.get_or_insert(node.span().start().line);
            }
            visit::visit_expr_method_call(self, node);
        }
    }
    let mut visitor = Certified {
        profile,
        line: None,
    };
    visitor.visit_block(body);
    visitor.line
}

fn analyze_r2d(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test {
            continue;
        }
        let Some(line) = has_certified(function.body, profile) else {
            continue;
        };
        let weaknesses = body_has_weakness(function.body, profile);
        if weaknesses.is_empty() {
            continue;
        }
        let entity = infer_entity(&function.name, profile);
        push_finding(
            out,
            &parsed.rel,
            line,
            &function.name,
            "R2-d",
            &entity,
            &format!("strengthened_grade:{}", weaknesses.join("+")),
            Vec::new(),
        );
    }
}

fn produces_identity(function: &FnRef<'_>, profile: &Profile) -> bool {
    matches_token(&function.name, &profile.identity_patterns)
        || matches_token(&function.ret, &profile.identity_patterns)
        || function.name.contains("canonical")
        || function.name.contains("identity")
        || function.name.contains("vertices")
        || function.name.contains("seed")
        || function.name.contains("edge")
        || function.ret.contains("Id")
        || function.ret.contains("Identity")
        || function.ret.contains("Key")
}

fn analyze_r2e(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test || !produces_identity(&function, profile) {
            continue;
        }
        let text = function.body.to_token_stream().to_string();
        let lower = text.to_ascii_lowercase();
        let first_wins = lower.contains("or_insert")
            || lower.contains("or_default")
            || lower.contains("dedup()");
        if !first_wins {
            continue;
        }
        if lower.contains("==") || lower.contains("!=") {
            continue;
        }
        let line = find_line(function.body, &["or_insert", "or_default", "dedup"])
            .unwrap_or(function.line);
        let entity = infer_entity(&function.name, profile);
        push_finding(
            out,
            &parsed.rel,
            line,
            &function.name,
            "R2-e",
            &entity,
            "first_wins",
            Vec::new(),
        );
    }
}

fn find_line(body: &syn::Block, needles: &[&str]) -> Option<usize> {
    struct LineFinder<'a> {
        needles: &'a [&'a str],
        best: Option<usize>,
    }
    impl Visit<'_> for LineFinder<'_> {
        fn visit_stmt(&mut self, node: &syn::Stmt) {
            let text = node.to_token_stream().to_string();
            if self.needles.iter().any(|needle| text.contains(needle)) {
                let line = node.span().start().line;
                if self.best.map_or(true, |current| line < current) {
                    self.best = Some(line);
                }
            }
            visit::visit_stmt(self, node);
        }
    }
    let mut finder = LineFinder {
        needles,
        best: None,
    };
    finder.visit_block(body);
    finder.best
}

struct TransformVisitor<'a> {
    profile: &'a Profile,
    out: Vec<(usize, String, String)>,
}

fn analyze_r2f(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test {
            continue;
        }
        let text = function.body.to_token_stream().to_string();
        let lower = text.to_ascii_lowercase();
        let has_residual = profile
            .residual_patterns
            .iter()
            .any(|pattern| lower.contains(&pattern.to_ascii_lowercase()));
        if has_residual {
            continue;
        }
        let mut visitor = TransformVisitor {
            profile,
            out: Vec::new(),
        };
        visitor.visit_block(function.body);
        for (line, name, operation) in visitor.out {
            let entity = infer_entity(&function.name, profile);
            push_finding(
                out,
                &parsed.rel,
                line,
                &function.name,
                "R2-f",
                &entity,
                &format!("unchecked_{operation}:{name}"),
                Vec::new(),
            );
        }
    }
}

impl Visit<'_> for TransformVisitor<'_> {
    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            if let Pat::Ident(ident) = &node.pat {
                let name = ident.ident.to_string();
                if matches_token(&name, &self.profile.coordinate_patterns) {
                    let text = expr_text(&init.expr);
                    let lower = text.to_ascii_lowercase();
                    let operation = if lower.contains("clamp") {
                        Some("clamp")
                    } else if lower.contains("round") {
                        Some("round")
                    } else if lower.contains("project") {
                        Some("projection")
                    } else if lower.contains("0.0") || lower.contains("1.0") {
                        Some("snap")
                    } else {
                        None
                    };
                    if let Some(operation) = operation {
                        self.out
                            .push((node.span().start().line, name, operation.to_string()));
                    }
                }
            }
        }
        visit::visit_local(self, node);
    }
}

fn reasonless_allow(attrs: &[Attribute]) -> Option<usize> {
    for attr in attrs {
        if attr.path().is_ident("allow") {
            let text = attr.meta.to_token_stream().to_string();
            if !text.contains("reason") {
                return Some(attr.span().start().line);
            }
        }
    }
    None
}

fn analyze_r2g(parsed: &Parsed, out: &mut Vec<Finding>) {
    struct AllowVisitor<'a> {
        file: &'a str,
        out: &'a mut Vec<Finding>,
    }
    impl Visit<'_> for AllowVisitor<'_> {
        fn visit_item_fn(&mut self, node: &syn::ItemFn) {
            if let Some(line) = reasonless_allow(&node.attrs) {
                push_finding(
                    self.out,
                    self.file,
                    line,
                    &node.sig.ident.to_string(),
                    "R2-g",
                    "Other",
                    "reasonless_allow",
                    Vec::new(),
                );
            }
            visit::visit_item_fn(self, node);
        }
        fn visit_impl_item_fn(&mut self, node: &syn::ImplItemFn) {
            if let Some(line) = reasonless_allow(&node.attrs) {
                push_finding(
                    self.out,
                    self.file,
                    line,
                    &node.sig.ident.to_string(),
                    "R2-g",
                    "Other",
                    "reasonless_allow",
                    Vec::new(),
                );
            }
            visit::visit_impl_item_fn(self, node);
        }
        fn visit_item_struct(&mut self, node: &syn::ItemStruct) {
            if let Some(line) = reasonless_allow(&node.attrs) {
                push_finding(
                    self.out,
                    self.file,
                    line,
                    &node.ident.to_string(),
                    "R2-g",
                    "Other",
                    "reasonless_allow",
                    Vec::new(),
                );
            }
            visit::visit_item_struct(self, node);
        }
    }
    let mut visitor = AllowVisitor {
        file: &parsed.rel,
        out,
    };
    visitor.visit_file(&parsed.file);
}

struct CensusVisitor<'a> {
    file: &'a str,
    profile: &'a Profile,
    function: String,
    out: Vec<Finding>,
}

impl CensusVisitor<'_> {
    fn flag(&mut self, line: usize, rule: &str, mechanism: &str) {
        let entity = infer_entity(&self.function, self.profile);
        push_finding(
            &mut self.out,
            self.file,
            line,
            &self.function,
            rule,
            &entity,
            mechanism,
            Vec::new(),
        );
    }
}

impl Visit<'_> for CensusVisitor<'_> {
    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.function = old;
    }

    fn visit_impl_item_fn(&mut self, node: &syn::ImplItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.function = old;
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if matches!(
            name.as_str(),
            "unwrap_or" | "unwrap_or_else" | "unwrap_or_default"
        ) {
            let semantic = node.args.first().is_some_and(|arg| match arg {
                Expr::Lit(lit) => matches!(lit.lit, Lit::Bool(_)),
                other => {
                    let text = expr_text(other);
                    let last = text.rsplit("::").next().unwrap_or(&text).trim().to_string();
                    last.chars().next().is_some_and(|c| c.is_uppercase())
                        && !matches!(last.as_str(), "None" | "Some")
                }
            });
            if semantic {
                self.flag(
                    node.span().start().line,
                    "R2-semantic-default",
                    "semantic_default",
                );
            }
        }
        if (name == "get" || name == "entry" || name == "insert")
            && node.args.iter().any(is_bits_expr)
        {
            self.flag(node.span().start().line, "R2-b-proxy", "to_bits_key");
        }
        if name == "dedup_by" || name == "dedup_by_key" {
            let mut count = FieldCount::default();
            for arg in &node.args {
                count.visit_expr(arg);
            }
            if count.names.len() <= 1 {
                self.flag(node.span().start().line, "R2-c-type", "tau_only_dedup");
            }
        }
        visit::visit_expr_method_call(self, node);
    }

    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            if let Some((_, diverge)) = &init.diverge {
                let text = expr_text(&init.expr).to_ascii_lowercase();
                let body = expr_text(diverge).to_ascii_lowercase();
                let lost = body.contains("continue") || body.contains("return");
                let keyed = text.contains("to_bits")
                    || text.contains("bits3")
                    || ["find_", "nearest", "lookup", "index"]
                        .iter()
                        .any(|token| text.contains(token));
                if lost && keyed {
                    self.flag(node.span().start().line, "R2-silent-loss", "let_else_loss");
                }
            }
        }
        visit::visit_local(self, node);
    }

    fn visit_type_path(&mut self, node: &syn::TypePath) {
        if let Some(segment) = node.path.segments.last() {
            let type_name = segment.ident.to_string();
            if self.profile.set_types.iter().any(|name| name == &type_name) {
                for inner in generic_types(&Type::Path(node.clone())) {
                    if let Some(element) = type_last(inner) {
                        if matches_token(&element, &self.profile.incidence_patterns) {
                            self.flag(node.span().start().line, "R2-c-type", "identity_set");
                        }
                    }
                }
            }
        }
        visit::visit_type_path(self, node);
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        if matches!(node.op, BinOp::BitAnd(_)) {
            let left_literal = matches!(&*node.left, Expr::Lit(lit) if matches!(&lit.lit, Lit::Int(int) if int.to_token_stream().to_string().starts_with("0x")));
            let right_literal = matches!(&*node.right, Expr::Lit(lit) if matches!(&lit.lit, Lit::Int(int) if int.to_token_stream().to_string().starts_with("0x")));
            if left_literal || right_literal {
                let other = if left_literal {
                    expr_text(&node.right)
                } else {
                    expr_text(&node.left)
                };
                if matches_token(&other, &self.profile.identity_patterns) {
                    self.flag(node.span().start().line, "R2-c-type", "mask_identity");
                }
            }
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &syn::TraitItemFn) {
        if let Some(default) = &node.default {
            let empty = match default.stmts.last() {
                Some(Stmt::Expr(expr, _)) => match expr {
                    Expr::Path(path) => path
                        .path
                        .segments
                        .last()
                        .is_some_and(|segment| segment.ident == "None"),
                    Expr::Call(call) => {
                        let text = call.to_token_stream().to_string();
                        text.contains("Vec::new")
                            || text.contains("BTreeMap::new")
                            || text.contains("HashMap::new")
                            || text.contains("Default::default")
                            || text.contains("VecDeque::new")
                    }
                    Expr::Array(array) => array.elems.is_empty(),
                    _ => false,
                },
                _ => false,
            };
            if empty {
                self.flag(
                    node.sig.ident.span().start().line,
                    "R2-defaulted",
                    "defaulted_empty",
                );
            }
        }
        visit::visit_trait_item_fn(self, node);
    }

    fn visit_attribute(&mut self, node: &Attribute) {
        if node.path().is_ident("allow") {
            let text = node.meta.to_token_stream().to_string();
            if !text.contains("reason") {
                self.flag(node.span().start().line, "R2-g", "reasonless_allow");
            }
        }
        visit::visit_attribute(self, node);
    }
}

fn analyze_tag_free(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    let mut visitor = CensusVisitor {
        file: &parsed.rel,
        profile,
        function: String::new(),
        out: Vec::new(),
    };
    visitor.visit_file(&parsed.file);
    out.extend(visitor.out);
}

fn analyze_r2e_proxy(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test || !produces_identity(&function, profile) {
            continue;
        }
        let text = function
            .body
            .to_token_stream()
            .to_string()
            .to_ascii_lowercase();
        if (text.contains("or_insert") || text.contains("or_default") || text.contains("dedup"))
            && !text.contains("==")
            && !text.contains("!=")
        {
            let line = find_line(function.body, &["or_insert", "or_default", "dedup"])
                .unwrap_or(function.line);
            let entity = infer_entity(&function.name, profile);
            push_finding(
                out,
                &parsed.rel,
                line,
                &function.name,
                "R2-e",
                &entity,
                "first_wins",
                Vec::new(),
            );
        }
    }
}

fn test_line_ranges(parsed: &Parsed) -> Vec<(usize, usize)> {
    struct Ranges {
        out: Vec<(usize, usize)>,
    }
    impl Visit<'_> for Ranges {
        fn visit_item_mod(&mut self, node: &syn::ItemMod) {
            let is_test = node.ident.to_string().starts_with("test") || has_cfg_test(&node.attrs);
            if is_test {
                self.out
                    .push((node.span().start().line, node.span().end().line));
            }
            visit::visit_item_mod(self, node);
        }
    }
    let mut visitor = Ranges { out: Vec::new() };
    visitor.visit_file(&parsed.file);
    visitor.out
}

fn scan_text_rules(parsed: &Parsed, out: &mut Vec<Finding>) {
    let test_ranges = test_line_ranges(parsed);
    for (index, line) in parsed.source.lines().enumerate() {
        let line_no = index + 1;
        if test_ranges
            .iter()
            .any(|(start, end)| line_no >= *start && line_no <= *end)
        {
            continue;
        }
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("as_ptr()asusize")
            || compact.contains("as*const_*asusize")
            || compact.contains("as*const_asusize")
            || (compact.contains("addr_of!")
                && (compact.contains("asusize") || compact.contains("asu64")))
        {
            push_finding(
                out,
                &parsed.rel,
                line_no,
                "<top>",
                "R2-address",
                "Other",
                "address_key",
                Vec::new(),
            );
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        for name in ["relation", "verdict", "conflicts", "cause"] {
            let mut search = line;
            while let Some(at) = search.find(name) {
                let after = search[at + name.len()..].trim_start();
                if let Some(rest) = after.strip_prefix(['=', ':']) {
                    let rest = rest.trim_start();
                    if rest.starts_with('"')
                        || rest.starts_with(|c: char| c.is_ascii_digit())
                        || rest.starts_with('-')
                        || rest.starts_with("true")
                        || rest.starts_with("false")
                    {
                        push_finding(
                            out,
                            &parsed.rel,
                            line_no,
                            "<top>",
                            "R2-literal-verdict",
                            "Other",
                            "literal_verdict",
                            Vec::new(),
                        );
                        break;
                    }
                }
                search = &search[at + name.len()..];
            }
        }
    }
}

fn analyze_r2b_proxy(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test {
            continue;
        }
        let text = function
            .body
            .to_token_stream()
            .to_string()
            .to_ascii_lowercase();
        let map_key = text.contains("to_bits")
            && (text.contains(".get(") || text.contains(".entry(") || text.contains(".insert("));
        let nearest = text.contains("for ")
            && text.contains("distance")
            && (text.contains("best") || text.contains("nearest") || text.contains("min"));
        let returns_identity = identity_return(&function, profile, &TagIndex::default());
        if map_key || (nearest && returns_identity) {
            let mechanism = if map_key {
                "to_bits_key"
            } else {
                "nearest_search"
            };
            let entity = infer_entity(&function.name, profile);
            push_finding(
                out,
                &parsed.rel,
                function.line,
                &function.name,
                "R2-b-proxy",
                &entity,
                mechanism,
                Vec::new(),
            );
        }
    }
}

fn analyze_r2c_type(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    let struct_names = collect_struct_names(parsed);
    let mut visitor = R2c {
        file: &parsed.rel,
        profile,
        function: String::new(),
        out: Vec::new(),
        struct_names: &struct_names,
    };
    visitor.visit_file(&parsed.file);
    for mut finding in visitor.out {
        finding.rule = "R2-c-type".to_string();
        out.push(finding);
    }
}

fn dedup_sort(out: &mut Vec<Finding>) {
    out.sort();
    out.dedup();
}

fn glob_match(pattern: &str, rel: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').collect();
    let r: Vec<&str> = rel.split('/').collect();
    fn go(p: &[&str], r: &[&str]) -> bool {
        match (p.first(), r.first()) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some(&"**"), _) => go(&p[1..], r) || (!r.is_empty() && go(p, &r[1..])),
            (Some(part), Some(name)) => {
                let matches = if *part == "*" {
                    true
                } else if let Some(prefix) = part.strip_suffix('*') {
                    name.starts_with(prefix)
                } else if let Some(suffix) = part.strip_prefix('*') {
                    name.ends_with(suffix)
                } else {
                    *part == *name
                };
                matches && go(&p[1..], &r[1..])
            }
            _ => false,
        }
    }
    go(&p, &r)
}

fn walk_rs(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let path = entry.path();
        if path.is_dir() {
            walk_rs(&path, &child_rel, out);
        } else if name.ends_with(".rs") {
            out.push(child_rel);
        }
    }
}

fn boolean_files(root: &Path, profile: &Profile) -> Result<Vec<String>, String> {
    let mut all = Vec::new();
    walk_rs(root, "", &mut all);
    let mut out: Vec<String> = all
        .into_iter()
        .filter(|rel| {
            profile
                .boolean_globs
                .iter()
                .any(|pattern| glob_match(pattern, rel))
        })
        .collect();
    out.sort();
    out.dedup();
    Ok(out)
}

fn tag_files(root: &Path, profile: &Profile) -> Result<Vec<String>, String> {
    let mut out = profile.tag_files.clone();
    out.sort();
    out.dedup();
    for rel in &out {
        if !root.join(rel).exists() {
            return Err(format!("tag file {rel} is missing"));
        }
    }
    Ok(out)
}

fn load_contracts(root: &Path) -> Result<Vec<(String, String, String, String)>, String> {
    let path = root.join("loop/registry/contracts.toml");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (name, map) in parse_sections(&text) {
        if name != "contract" {
            continue;
        }
        out.push((
            map.get("entity").cloned().unwrap_or_default(),
            map.get("a").cloned().unwrap_or_default(),
            map.get("b").cloned().unwrap_or_default(),
            map.get("relation").cloned().unwrap_or_default(),
        ));
    }
    Ok(out)
}

pub struct Run {
    pub findings: Vec<Finding>,
    pub unresolved: usize,
    pub inspected: usize,
    pub pairs: PairAudits,
}

fn run_tag_rules(root: &Path, profile: &Profile, only: Option<&str>) -> Result<Run, String> {
    let rels = tag_files(root, profile)?;
    let parsed = load_paths(root, &rels)?;
    let index = load_tag_index(root, &parsed)?;
    let contracts = load_contracts(root)?;
    let mut findings = Vec::new();
    let mut unresolved = 0usize;
    let mut inspected = 0usize;
    let mut pairs = PairAudits::new();
    let rules = ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"];
    for rule in rules {
        if only.is_some_and(|only| only != rule) {
            continue;
        }
        for file in &parsed {
            match rule {
                "R2-a" => analyze_r2a(
                    file,
                    &index,
                    profile,
                    &contracts,
                    &mut findings,
                    &mut unresolved,
                    &mut inspected,
                    &mut pairs,
                ),
                "R2-b" => analyze_r2b(file, &index, profile, &mut findings),
                "R2-c" => analyze_r2c(file, profile, &mut findings),
                "R2-d" => analyze_r2d(file, profile, &mut findings),
                "R2-e" => analyze_r2e(file, profile, &mut findings),
                "R2-f" => analyze_r2f(file, profile, &mut findings),
                "R2-g" => analyze_r2g(file, &mut findings),
                _ => {}
            }
        }
    }
    dedup_sort(&mut findings);
    Ok(Run {
        findings,
        unresolved,
        inspected,
        pairs,
    })
}

pub struct Census {
    pub findings: Vec<Finding>,
}

fn run_census(root: &Path, profile: &Profile) -> Result<Census, String> {
    let rels = boolean_files(root, profile)?;
    let parsed = load_paths(root, &rels)?;
    let mut findings = Vec::new();
    for file in &parsed {
        analyze_tag_free(file, profile, &mut findings);
        analyze_r2b_proxy(file, profile, &mut findings);
        analyze_r2c_type(file, profile, &mut findings);
        analyze_r2e_proxy(file, profile, &mut findings);
        scan_text_rules(file, &mut findings);
    }
    dedup_sort(&mut findings);
    Ok(Census { findings })
}

fn rule_is_warn(rule: &str) -> bool {
    rule == "R2-f"
}

fn read_count(path: &Path) -> Result<usize, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    text.trim()
        .parse::<usize>()
        .map_err(|e| format!("bad count in {}: {e}", path.display()))
}

fn write_count(path: &Path, count: usize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, format!("{count}\n"))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn rule_count_path(root: &Path, rule: &str) -> PathBuf {
    root.join("loop/registry").join(format!("{rule}.count"))
}

pub fn check_all(root: &Path, profile: &Profile) -> Result<Vec<String>, String> {
    let run = run_tag_rules(root, profile, None)?;
    let mut errors = Vec::new();
    for rule in ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"] {
        if rule_is_warn(rule) {
            continue;
        }
        let count = run
            .findings
            .iter()
            .filter(|finding| finding.rule == rule)
            .count();
        let path = rule_count_path(root, rule);
        let ceiling = if path.exists() {
            read_count(&path)?
        } else {
            errors.push(format!("missing ratchet file {}", path.display()));
            continue;
        };
        if count > ceiling {
            errors.push(format!(
                "{rule} ratchet exceeded: {count} sites > ceiling {ceiling}"
            ));
        }
    }
    for ((entity, a, b), audit) in &run.pairs {
        if !audit.contracted && audit.reported == 0 {
            errors.push(format!(
                "inspected cross-producer pair {entity} {a} / {b} is neither contracted nor reported"
            ));
        }
    }
    let census = run_census(root, profile)?;
    let mut by_file: BTreeMap<(String, String), usize> = BTreeMap::new();
    for finding in &census.findings {
        *by_file
            .entry((finding.file.clone(), finding.rule.clone()))
            .or_insert(0) += 1;
    }
    for ((file, rule), count) in by_file {
        let path = census_count_path(root, &file, &rule);
        let ceiling = if path.exists() { read_count(&path)? } else { 0 };
        if count > ceiling {
            errors.push(format!(
                "boolean census ratchet exceeded: {file} {rule} {count} > {ceiling}"
            ));
        }
    }
    Ok(errors)
}

pub fn check_rule(root: &Path, profile: &Profile, rule: &str) -> Result<Vec<String>, String> {
    if rule.starts_with("R2-address")
        || rule == "R2-b-proxy"
        || rule == "R2-c-type"
        || rule == "R2-semantic-default"
        || rule == "R2-silent-loss"
        || rule == "R2-defaulted"
        || rule == "R2-literal-verdict"
    {
        let census = run_census(root, profile)?;
        let mut errors = Vec::new();
        let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
        for finding in &census.findings {
            if finding.rule == rule {
                *by_file.entry(finding.file.clone()).or_insert(0) += 1;
            }
        }
        for (file, count) in by_file {
            let path = census_count_path(root, &file, rule);
            let ceiling = if path.exists() { read_count(&path)? } else { 0 };
            if count > ceiling {
                errors.push(format!(
                    "boolean census ratchet exceeded: {file} {rule} {count} > {ceiling}"
                ));
            }
        }
        return Ok(errors);
    }
    let run = run_tag_rules(root, profile, Some(rule))?;
    if rule_is_warn(rule) {
        return Ok(Vec::new());
    }
    let count = run
        .findings
        .iter()
        .filter(|finding| finding.rule == rule)
        .count();
    let path = rule_count_path(root, rule);
    let ceiling = if path.exists() {
        read_count(&path)?
    } else {
        return Ok(vec![format!("missing ratchet file {}", path.display())]);
    };
    let mut errors = Vec::new();
    if count > ceiling {
        errors.push(format!(
            "{rule} ratchet exceeded: {count} sites > ceiling {ceiling}"
        ));
    }
    if rule == "R2-a" {
        for ((entity, a, b), audit) in &run.pairs {
            if !audit.contracted && audit.reported == 0 {
                errors.push(format!(
                    "inspected cross-producer pair {entity} {a} / {b} is neither contracted nor reported"
                ));
            }
        }
    }
    Ok(errors)
}

fn census_slug(file: &str) -> String {
    file.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

fn census_count_path(root: &Path, file: &str, rule: &str) -> PathBuf {
    root.join("loop/registry/boolean")
        .join(format!("{}.{}.count", census_slug(file), rule))
}

fn finding_json(finding: &Finding) -> serde_json::Value {
    serde_json::json!({
        "file": finding.file,
        "line": finding.line,
        "function": finding.function,
        "rule": finding.rule,
        "entity": finding.entity,
        "mechanism": finding.mechanism,
        "forms": finding.forms,
    })
}

pub fn emit_dataflow(
    root: &Path,
    profile: &Profile,
    out_path: Option<&str>,
) -> Result<String, String> {
    let run = run_tag_rules(root, profile, None)?;
    let census = run_census(root, profile)?;
    let mut by_rule: BTreeMap<String, Vec<&Finding>> = BTreeMap::new();
    for finding in run.findings.iter().chain(census.findings.iter()) {
        by_rule
            .entry(finding.rule.clone())
            .or_default()
            .push(finding);
    }
    let rules: Vec<serde_json::Value> = by_rule
        .iter()
        .map(|(rule, findings)| {
            serde_json::json!({
                "rule": rule,
                "count": findings.len(),
                "sites": findings.iter().map(|finding| finding_json(finding)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let pairs: Vec<serde_json::Value> = run
        .pairs
        .iter()
        .map(|((entity, a, b), audit)| {
            serde_json::json!({
                "entity": entity,
                "a": a,
                "b": b,
                "inspected": audit.inspected,
                "contracted": audit.contracted,
                "reported": audit.reported,
            })
        })
        .collect();
    let document = serde_json::json!({
        "tool": "repscan",
        "profile": "loop/registry/profile.toml",
        "unresolved_operands": run.unresolved,
        "inspected_comparisons": run.inspected,
        "inspected_pairs": pairs,
        "rules": rules,
    });
    let text = serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|e| format!("cannot serialize dataflow: {e}"))?;
    let path = match out_path {
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        None => root.join("loop/registry/dataflow.json"),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(text)
}

pub fn emit_boolean_census(
    root: &Path,
    profile: &Profile,
    out_path: Option<&str>,
) -> Result<String, String> {
    let census = run_census(root, profile)?;
    let mut per_file: BTreeMap<String, BTreeMap<String, Vec<&Finding>>> = BTreeMap::new();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for finding in &census.findings {
        per_file
            .entry(finding.file.clone())
            .or_default()
            .entry(finding.rule.clone())
            .or_default()
            .push(finding);
        *totals.entry(finding.rule.clone()).or_insert(0) += 1;
    }
    let mut files = Vec::new();
    for (file, rules) in &per_file {
        let mut rule_json = Vec::new();
        for (rule, findings) in rules {
            rule_json.push(serde_json::json!({
                "rule": rule,
                "count": findings.len(),
                "sites": findings.iter().map(|finding| finding_json(finding)).collect::<Vec<_>>(),
            }));
        }
        files.push(serde_json::json!({
            "file": file,
            "rules": rule_json,
        }));
    }
    let mut densest: BTreeMap<String, Vec<serde_json::Value>> = BTreeMap::new();
    for rule in totals.keys() {
        let mut rows: Vec<(&String, usize)> = per_file
            .iter()
            .filter_map(|(file, rules)| rules.get(rule).map(|findings| (file, findings.len())))
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        rows.truncate(10);
        densest.insert(
            rule.clone(),
            rows.into_iter()
                .map(|(file, count)| serde_json::json!({"file": file, "count": count}))
                .collect(),
        );
    }
    let document = serde_json::json!({
        "tool": "repscan",
        "profile": "loop/registry/profile.toml",
        "totals": totals,
        "densest": densest,
        "files": files,
    });
    let text = serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|e| format!("cannot serialize boolean census: {e}"))?;
    let path = match out_path {
        Some(path) => {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        None => root.join("loop/registry/boolean_census.json"),
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(text)
}

pub fn write_counts(root: &Path, profile: &Profile) -> Result<(), String> {
    let run = run_tag_rules(root, profile, None)?;
    for rule in ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"] {
        let count = run
            .findings
            .iter()
            .filter(|finding| finding.rule == rule)
            .count();
        write_count(&rule_count_path(root, rule), count)?;
    }
    let census = run_census(root, profile)?;
    let mut by_file: BTreeMap<(String, String), usize> = BTreeMap::new();
    for finding in &census.findings {
        *by_file
            .entry((finding.file.clone(), finding.rule.clone()))
            .or_insert(0) += 1;
    }
    for ((file, rule), count) in by_file {
        write_count(&census_count_path(root, &file, &rule), count)?;
    }
    Ok(())
}

pub fn scan_one(
    root: &Path,
    profile: &Profile,
    rule: &str,
    rel: &str,
) -> Result<Vec<Finding>, String> {
    let path = if Path::new(rel).is_absolute() {
        PathBuf::from(rel)
    } else {
        root.join(rel)
    };
    let source =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let parsed = vec![parse_file(rel, source)?];
    let index = load_tag_index(root, &parsed)?;
    let contracts = load_contracts(root)?;
    let mut findings = Vec::new();
    let mut unresolved = 0usize;
    let mut inspected = 0usize;
    let mut pairs = PairAudits::new();
    for file in &parsed {
        match rule {
            "R2-a" => analyze_r2a(
                file,
                &index,
                profile,
                &contracts,
                &mut findings,
                &mut unresolved,
                &mut inspected,
                &mut pairs,
            ),
            "R2-b" => analyze_r2b(file, &index, profile, &mut findings),
            "R2-c" => {
                analyze_r2c(file, profile, &mut findings);
                analyze_r2c_type(file, profile, &mut findings);
            }
            "R2-d" => analyze_r2d(file, profile, &mut findings),
            "R2-e" => analyze_r2e(file, profile, &mut findings),
            "R2-f" => analyze_r2f(file, profile, &mut findings),
            "R2-g" => analyze_r2g(file, &mut findings),
            "R2-address"
            | "R2-b-proxy"
            | "R2-c-type"
            | "R2-semantic-default"
            | "R2-silent-loss"
            | "R2-defaulted"
            | "R2-literal-verdict" => {
                analyze_tag_free(file, profile, &mut findings);
                analyze_r2b_proxy(file, profile, &mut findings);
                analyze_r2c_type(file, profile, &mut findings);
                analyze_r2e_proxy(file, profile, &mut findings);
                scan_text_rules(file, &mut findings);
                findings.retain(|finding| finding.rule == rule);
            }
            _ => return Err(format!("unknown rule {rule}")),
        }
    }
    dedup_sort(&mut findings);
    Ok(findings)
}

pub fn render_findings(findings: &[Finding]) -> String {
    let mut out = String::new();
    for finding in findings {
        let forms = if finding.forms.is_empty() {
            String::new()
        } else {
            format!(" forms={}", finding.forms.join(","))
        };
        out.push_str(&format!(
            "repscan: {} {}:{} {} [{}] {}{}\n",
            finding.rule,
            finding.file,
            finding.line,
            finding.function,
            finding.entity,
            finding.mechanism,
            forms
        ));
    }
    out
}

pub fn render_counts(root: &Path, profile: &Profile) -> Result<String, String> {
    let run = run_tag_rules(root, profile, None)?;
    let census = run_census(root, profile)?;
    let mut out = String::new();
    for rule in ["R2-a", "R2-b", "R2-c", "R2-d", "R2-e", "R2-f", "R2-g"] {
        let count = run
            .findings
            .iter()
            .filter(|finding| finding.rule == rule)
            .count();
        out.push_str(&format!("{rule}: {count}\n"));
    }
    out.push_str(&format!(
        "unresolved_operands: {} of {} inspected comparisons\n",
        run.unresolved, run.inspected
    ));
    let mut totals: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &census.findings {
        *totals.entry(finding.rule.as_str()).or_insert(0) += 1;
    }
    for (rule, count) in totals {
        out.push_str(&format!("census {rule}: {count}\n"));
    }
    Ok(out)
}

pub fn read_recovered(root: &Path, profile: &Profile) -> Result<String, String> {
    let run = run_tag_rules(root, profile, Some("R2-b"))?;
    let entries: Vec<serde_json::Value> = run
        .findings
        .iter()
        .map(|finding| {
            serde_json::json!({
                "file": finding.file,
                "line": finding.line,
                "function": finding.function,
                "entity": finding.entity,
                "mechanism": finding.mechanism,
            })
        })
        .collect();
    let document = serde_json::json!({
        "tool": "repscan",
        "rule": "R2-b",
        "count": entries.len(),
        "sites": entries,
    });
    let text = serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|e| format!("cannot serialize recovered identities: {e}"))?;
    let path = root.join("loop/registry/recovered_identities.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(&path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(text)
}
