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
    pub verifiers: Vec<String>,
    pub set_types: Vec<String>,
    pub map_types: Vec<String>,
    pub tag_files: Vec<String>,
    pub boolean_globs: Vec<String>,
    pub boolean_excludes: Vec<(String, String)>,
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
            "verifier" => profile.verifiers.push(name),
            "set_type" => profile.set_types.push(name),
            "map_type" => profile.map_types.push(name),
            "tag_file" => profile
                .tag_files
                .push(map.get("path").cloned().unwrap_or(pattern)),
            "boolean_glob" => profile
                .boolean_globs
                .push(map.get("path").cloned().unwrap_or(pattern)),
            "boolean_exclude" => profile.boolean_excludes.push((
                map.get("path").cloned().unwrap_or(pattern),
                map.get("reason").cloned().unwrap_or_default(),
            )),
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

/// Whether `contracts.toml` records this pair at all, under any relation.
fn contract_known(a: &Form, b: &Form, contracts: &[(String, String, String, String)]) -> bool {
    contracts.iter().any(|(entity, x, y, _)| {
        entity == &a.entity && ((x == &a.form && y == &b.form) || (x == &b.form && y == &a.form))
    })
}

#[derive(Clone, Debug, Default)]
pub struct PairAudit {
    pub inspected: usize,
    pub reported: usize,
    pub contracted: bool,
    /// The pair has an entry in `contracts.toml` with any relation, including
    /// an UNDECIDED one. A reported pair without one is a new, unrecorded pair.
    pub known: bool,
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

/// The set of tagged forms an expression's value is derived from.
type Forms = BTreeSet<Form>;

/// What R2-a knows about a value (REP-3 step 1, after the external review).
///
/// - `known`: the tagged producers the value may come from (a union over
///   arithmetic, branches and fallbacks).
/// - `unknown`: some input could not be traced (an untagged call, a parameter,
///   an unsupported expression). Losing information sets this flag; it never
///   makes a value look fully resolved.
/// - `diff`: the value is difference-shaped (`x - y`, its abs/square/norm, or a
///   sum of such terms), i.e. it measures how far apart two things are. Only a
///   difference-shaped value compared with a tolerance is a proximity claim.
#[derive(Clone, Debug, Default, PartialEq)]
struct Prov {
    known: Forms,
    unknown: bool,
    diff: bool,
}

impl Prov {
    fn unknown() -> Self {
        Prov {
            known: Forms::new(),
            unknown: true,
            diff: false,
        }
    }

    fn of(form: Form) -> Self {
        Prov {
            known: [form].into_iter().collect(),
            unknown: false,
            diff: false,
        }
    }

    /// The join of two possible values (a branch, a fallback, an operand).
    fn join(mut self, other: Prov) -> Self {
        self.known.extend(other.known);
        self.unknown |= other.unknown;
        self.diff |= other.diff;
        self
    }
}

/// Methods whose result is their receiver's value (possibly with a fallback
/// argument): provenance passes through and stays as certain as its inputs.
/// Any other untagged method marks its result `unknown`.
const PASS_THROUGH: &[&str] = &[
    "clone",
    "copied",
    "cloned",
    "unwrap",
    "expect",
    "unwrap_or",
    "unwrap_or_else",
    "unwrap_or_default",
    "as_ref",
    "as_mut",
    "iter",
    "iter_mut",
    "into_iter",
    "enumerate",
    "get",
    "get_mut",
    "first",
    "last",
    "to_vec",
    "to_owned",
    "rev",
    "skip",
    "take",
    "chain",
    "min",
    "max",
    "to_bits",
];

/// Methods that turn a difference into a distance (still difference-shaped).
const DISTANCE_OF: &[&str] = &[
    "abs",
    "sqrt",
    "powi",
    "powf",
    "norm",
    "norm2",
    "magnitude",
    "hypot",
];

/// One (entity, form) per candidate, or `None` when the name is ambiguous.
fn unique_form(candidates: &[Form]) -> Option<Form> {
    let mut distinct: Vec<&Form> = Vec::new();
    for form in candidates {
        if !distinct
            .iter()
            .any(|seen| seen.entity == form.entity && seen.form == form.form)
        {
            distinct.push(form);
        }
    }
    match distinct.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

fn is_const_name(name: &str) -> bool {
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

struct R2a<'a> {
    profile: &'a Profile,
    index: &'a TagIndex,
    contracts: &'a [(String, String, String, String)],
    file: &'a str,
    function: &'a str,
    /// Lexical scopes, innermost last.
    scopes: Vec<HashMap<String, Prov>>,
    /// >0 inside a branch or loop body: an assignment there may not happen,
    /// so it joins with the previous value instead of replacing it.
    conditional: usize,
    findings: Vec<Finding>,
    unresolved: usize,
    inspected: usize,
    pairs: &'a mut PairAudits,
}

impl R2a<'_> {
    fn lookup(&self, name: &str) -> Option<&Prov> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn declare(&mut self, name: String, prov: Prov) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, prov);
        }
    }

    fn assign(&mut self, name: &str, prov: Prov) {
        let conditional = self.conditional > 0;
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                *slot = if conditional {
                    slot.clone().join(prov)
                } else {
                    prov
                };
                return;
            }
        }
    }

    fn tagged_fn(&self, name: &str) -> Option<Form> {
        self.index
            .fn_by_name
            .get(name)
            .and_then(|candidates| unique_form(candidates))
    }

    fn prov(&self, expr: &Expr) -> Prov {
        match expr {
            Expr::Lit(_) => Prov::default(),
            Expr::Path(path) => {
                if path.path.segments.len() != 1 {
                    // `Self::X`, `module::CONST`, an enum variant: no producer.
                    return Prov::default();
                }
                let name = path.path.segments[0].ident.to_string();
                if let Some(prov) = self.lookup(&name) {
                    return prov.clone();
                }
                if let Some(form) = self.tagged_fn(&name) {
                    return Prov::of(form);
                }
                if is_const_name(&name) {
                    return Prov::default();
                }
                // A parameter or an outer binding we never saw: untracked.
                Prov::unknown()
            }
            Expr::Field(field) => {
                let name = field.member.to_token_stream().to_string();
                let base = self.prov(&field.base);
                let Some(candidates) = self.index.field_by_name.get(&name) else {
                    // An untagged field (`.0`, `.x`) of a value keeps its provenance.
                    return base;
                };
                if base.known.is_empty() {
                    // Name-only resolution, allowed only for an untracked base.
                    return match unique_form(candidates) {
                        Some(form) => Prov::of(form),
                        None => Prov::unknown(),
                    };
                }
                let entities: BTreeSet<&str> =
                    base.known.iter().map(|form| form.entity.as_str()).collect();
                let matching: Vec<Form> = candidates
                    .iter()
                    .filter(|form| entities.contains(form.entity.as_str()))
                    .cloned()
                    .collect();
                match unique_form(&matching) {
                    Some(form) => Prov::of(form),
                    // The base's entity is known and the field's tag belongs
                    // to another entity, or is ambiguous: do not invent one.
                    None => Prov::unknown(),
                }
            }
            Expr::MethodCall(call) => {
                let name = call.method.to_string();
                let mut inputs = self.prov(&call.receiver);
                for arg in &call.args {
                    inputs = inputs.join(self.prov(arg));
                }
                if DISTANCE_OF.contains(&name.as_str()) {
                    return inputs;
                }
                if distance_name(&name) {
                    // `a.distance(b)`: a proximity measure between its inputs.
                    return Prov {
                        diff: true,
                        ..inputs
                    };
                }
                if PASS_THROUGH.contains(&name.as_str()) {
                    return inputs;
                }
                // A method is never resolved through a tag by its name alone:
                // without the receiver's type, `x.collect()` and a tagged
                // `Foo::collect()` are indistinguishable (a generated tag on
                // `collect()` captured every `.collect()` in the scan). Call a
                // tagged method as `Type::method(x)` to make it resolvable.
                // An untagged transformation keeps the dependencies, but the
                // result's representation is not established.
                // Influence is not representation (review #10, minimal form):
                // the result of an untagged method is not "its inputs' forms".
                let _ = inputs;
                Prov::unknown()
            }
            Expr::Call(call) => {
                let text = call.func.to_token_stream().to_string();
                let name = text.rsplit("::").next().unwrap_or(&text).trim().to_string();
                if let Some(form) = self.tagged_fn(&name) {
                    // A tagged producer returns its declared form, whatever
                    // its arguments were.
                    return Prov::of(form);
                }
                let mut inputs = Prov::default();
                for arg in &call.args {
                    inputs = inputs.join(self.prov(arg));
                }
                if distance_name(&name) {
                    return Prov {
                        diff: true,
                        ..inputs
                    };
                }
                if matches!(name.as_str(), "Some" | "Ok") {
                    // Wrapping a value does not change what it represents.
                    return Prov {
                        diff: false,
                        ..inputs
                    };
                }
                // An untagged function's result has an unestablished
                // representation, whatever its arguments were.
                Prov::unknown()
            }
            Expr::Binary(binary) => {
                let left = self.prov(&binary.left);
                let right = self.prov(&binary.right);
                let diff = match binary.op {
                    BinOp::Sub(_) => true,
                    BinOp::Add(_) | BinOp::Mul(_) => left.diff && right.diff,
                    BinOp::Div(_) => left.diff,
                    _ => false,
                };
                Prov {
                    diff,
                    ..left.join(right)
                }
            }
            Expr::Index(index) => Prov {
                diff: false,
                ..self.prov(&index.expr)
            },
            Expr::Reference(reference) => self.prov(&reference.expr),
            Expr::Paren(paren) => self.prov(&paren.expr),
            Expr::Group(group) => self.prov(&group.expr),
            Expr::Cast(cast) => self.prov(&cast.expr),
            Expr::Unary(unary) => self.prov(&unary.expr),
            Expr::Try(try_expr) => self.prov(&try_expr.expr),
            Expr::Tuple(tuple) => tuple
                .elems
                .iter()
                .fold(Prov::default(), |acc, elem| acc.join(self.prov(elem))),
            Expr::Array(array) => array
                .elems
                .iter()
                .fold(Prov::default(), |acc, elem| acc.join(self.prov(elem))),
            Expr::Block(block) => self.block_value(&block.block),
            Expr::If(expr_if) => {
                let then = self.block_value(&expr_if.then_branch);
                match &expr_if.else_branch {
                    Some((_, other)) => then.join(self.prov(other)),
                    None => Prov::unknown(),
                }
            }
            Expr::Match(expr_match) => expr_match
                .arms
                .iter()
                .fold(Prov::default(), |acc, arm| acc.join(self.prov(&arm.body))),
            _ => Prov::unknown(),
        }
    }

    /// The provenance of a block's trailing expression (bindings inside the
    /// block are not visible to it here, so it is conservative).
    fn block_value(&self, block: &syn::Block) -> Prov {
        match block.stmts.last() {
            Some(Stmt::Expr(expr, None)) => self.prov(expr),
            _ => Prov::unknown(),
        }
    }

    fn bind_pat(&mut self, pat: &Pat, prov: &Prov, rhs: Option<&Expr>) {
        match pat {
            Pat::Ident(ident) => self.declare(ident.ident.to_string(), prov.clone()),
            Pat::Type(typed) => self.bind_pat(&typed.pat, prov, rhs),
            Pat::Reference(reference) => self.bind_pat(&reference.pat, prov, rhs),
            Pat::Paren(paren) => self.bind_pat(&paren.pat, prov, rhs),
            Pat::Tuple(tuple) => {
                if let Some(Expr::Tuple(rhs_tuple)) = rhs {
                    if rhs_tuple.elems.len() == tuple.elems.len() {
                        for (pat, expr) in tuple.elems.iter().zip(rhs_tuple.elems.iter()) {
                            let prov = self.prov(expr);
                            self.bind_pat(pat, &prov, Some(expr));
                        }
                        return;
                    }
                }
                for elem in &tuple.elems {
                    self.bind_pat(elem, prov, None);
                }
            }
            Pat::TupleStruct(tuple) => {
                for elem in &tuple.elems {
                    self.bind_pat(elem, prov, None);
                }
            }
            Pat::Slice(slice) => {
                for elem in &slice.elems {
                    self.bind_pat(elem, prov, None);
                }
            }
            Pat::Struct(fields) => {
                for field in &fields.fields {
                    self.bind_pat(&field.pat, prov, None);
                }
            }
            _ => {}
        }
    }

    /// Reports every cross-producer pair (same entity, different form) between
    /// `left` and `right`, once per pair per comparison, under `rule`.
    fn check_pairs(
        &mut self,
        left: &Forms,
        right: &Forms,
        line: usize,
        rule: &str,
        mechanism: &str,
    ) {
        let mut seen: BTreeSet<(String, String, String)> = BTreeSet::new();
        for a in left {
            for b in right {
                if a.entity != b.entity || a.form == b.form {
                    continue;
                }
                let key = pair_key(a, b);
                if !seen.insert(key.clone()) {
                    continue;
                }
                let contracted = contract_allows(a, b, self.contracts);
                if rule == "R2-a" {
                    let known = contract_known(a, b, self.contracts);
                    let audit = self.pairs.entry(key.clone()).or_default();
                    audit.inspected += 1;
                    audit.contracted |= contracted;
                    audit.known |= known;
                    if !contracted {
                        audit.reported += 1;
                    }
                }
                if contracted {
                    continue;
                }
                push_finding(
                    &mut self.findings,
                    self.file,
                    line,
                    self.function,
                    rule,
                    &a.entity.clone(),
                    mechanism,
                    vec![
                        format!("{}.{}", key.0, key.1),
                        format!("{}.{}", key.0, key.2),
                    ],
                );
            }
        }
    }

    fn visit_conditional_block(&mut self, block: &syn::Block) {
        self.conditional += 1;
        self.visit_block(block);
        self.conditional -= 1;
    }
}

impl Visit<'_> for R2a<'_> {
    fn visit_block(&mut self, node: &syn::Block) {
        self.scopes.push(HashMap::new());
        visit::visit_block(self, node);
        self.scopes.pop();
    }

    fn visit_local(&mut self, node: &syn::Local) {
        // Evaluate (and visit) the initializer in the OLD scope, then bind.
        let prov = match &node.init {
            Some(init) => {
                self.visit_expr(&init.expr);
                if let Some((_, diverge)) = &init.diverge {
                    self.visit_expr(diverge);
                }
                self.prov(&init.expr)
            }
            None => Prov::unknown(),
        };
        let rhs = node.init.as_ref().map(|init| &*init.expr);
        self.bind_pat(&node.pat, &prov, rhs);
    }

    fn visit_expr_assign(&mut self, node: &syn::ExprAssign) {
        visit::visit_expr_assign(self, node);
        if let Expr::Path(path) = &*node.left {
            if path.path.segments.len() == 1 {
                let name = path.path.segments[0].ident.to_string();
                let prov = self.prov(&node.right);
                self.assign(&name, prov);
            }
        }
    }

    fn visit_expr_if(&mut self, node: &syn::ExprIf) {
        self.visit_expr(&node.cond);
        self.visit_conditional_block(&node.then_branch);
        if let Some((_, other)) = &node.else_branch {
            self.conditional += 1;
            self.visit_expr(other);
            self.conditional -= 1;
        }
    }

    fn visit_expr_match(&mut self, node: &syn::ExprMatch) {
        self.visit_expr(&node.expr);
        self.conditional += 1;
        for arm in &node.arms {
            self.scopes.push(HashMap::new());
            if let Some((_, guard)) = &arm.guard {
                self.visit_expr(guard);
            }
            self.visit_expr(&arm.body);
            self.scopes.pop();
        }
        self.conditional -= 1;
    }

    fn visit_expr_for_loop(&mut self, node: &syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        let prov = self.prov(&node.expr);
        self.scopes.push(HashMap::new());
        self.bind_pat(
            &node.pat,
            &Prov {
                diff: false,
                ..prov
            },
            None,
        );
        self.visit_conditional_block(&node.body);
        self.scopes.pop();
    }

    fn visit_expr_while(&mut self, node: &syn::ExprWhile) {
        self.visit_expr(&node.cond);
        self.visit_conditional_block(&node.body);
    }

    fn visit_expr_loop(&mut self, node: &syn::ExprLoop) {
        self.visit_conditional_block(&node.body);
    }

    fn visit_expr_closure(&mut self, _node: &syn::ExprClosure) {
        // Closure bodies run elsewhere with their own parameters; not analyzed.
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        visit::visit_expr_binary(self, node);
        let equality = matches!(node.op, BinOp::Eq(_) | BinOp::Ne(_));
        let ordering = matches!(
            node.op,
            BinOp::Le(_) | BinOp::Lt(_) | BinOp::Ge(_) | BinOp::Gt(_)
        );
        let line = node.span().start().line;
        let left_tolerance = is_tolerance_expr(&node.left, self.profile);
        let right_tolerance = is_tolerance_expr(&node.right, self.profile);
        if ordering && (left_tolerance != right_tolerance) {
            let side = if left_tolerance {
                &node.right
            } else {
                &node.left
            };
            let prov = self.prov(side);
            self.inspected += 1;
            if prov.unknown {
                self.unresolved += 1;
            }
            if prov.diff {
                // `|x - y| <= TOL`: a proximity claim between x and y.
                self.check_pairs(&prov.known, &prov.known, line, "R2-a", "tolerance_compare");
            } else {
                // Mixed producers in a non-difference against a tolerance is
                // ordinary arithmetic, not an identity claim: advisory only.
                self.check_pairs(
                    &prov.known,
                    &prov.known,
                    line,
                    "R2-a-advisory",
                    "mixed_tolerance_compare",
                );
            }
        } else if equality {
            let left = self.prov(&node.left);
            let right = self.prov(&node.right);
            if !left.known.is_empty() || !right.known.is_empty() {
                self.inspected += 1;
                if left.unknown || right.unknown {
                    self.unresolved += 1;
                }
            }
            self.check_pairs(&left.known, &right.known, line, "R2-a", "form_equality");
        }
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
            scopes: vec![HashMap::new()],
            conditional: 0,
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

/// A distance-like expression: a coordinate difference, a call whose name
/// says distance/norm, or a variable already bound to one.
fn is_distance_expr(expr: &Expr, vars: &HashSet<String>) -> bool {
    match expr {
        Expr::Binary(binary) => {
            matches!(binary.op, BinOp::Sub(_))
                || is_distance_expr(&binary.left, vars)
                || is_distance_expr(&binary.right, vars)
        }
        Expr::Path(path) => {
            path.path.segments.len() == 1 && vars.contains(&path.path.segments[0].ident.to_string())
        }
        Expr::MethodCall(call) => {
            distance_name(&call.method.to_string())
                || is_distance_expr(&call.receiver, vars)
                || call.args.iter().any(|arg| is_distance_expr(arg, vars))
        }
        Expr::Call(call) => {
            let name = call.func.to_token_stream().to_string();
            distance_name(name.rsplit("::").next().unwrap_or(&name).trim())
                || call.args.iter().any(|arg| is_distance_expr(arg, vars))
        }
        Expr::Paren(paren) => is_distance_expr(&paren.expr, vars),
        Expr::Group(group) => is_distance_expr(&group.expr, vars),
        Expr::Unary(unary) => is_distance_expr(&unary.expr, vars),
        Expr::Cast(cast) => is_distance_expr(&cast.expr, vars),
        Expr::Reference(reference) => is_distance_expr(&reference.expr, vars),
        _ => false,
    }
}

fn distance_name(name: &str) -> bool {
    ident_tokens(name).iter().any(|token| {
        matches!(
            token.as_str(),
            "distance" | "distance2" | "dist" | "dist2" | "norm" | "norm2" | "magnitude" | "hypot"
        )
    })
}

/// R2-b's detector on the syntax tree (REP-3 fix 6): a bits key used in a map
/// operation, a nearest search (a loop comparing a distance, or a
/// `min_by`/`position`-style adaptor over one), and a tolerance comparison.
struct RecoveryVisitor<'a> {
    profile: &'a Profile,
    loop_depth: usize,
    distance_vars: HashSet<String>,
    bits_key: bool,
    nearest: bool,
    tolerance: bool,
}

impl Visit<'_> for RecoveryVisitor<'_> {
    fn visit_local(&mut self, node: &syn::Local) {
        if let (Some(init), Pat::Ident(ident)) = (&node.init, &node.pat) {
            if is_distance_expr(&init.expr, &self.distance_vars) {
                self.distance_vars.insert(ident.ident.to_string());
            }
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_for_loop(&mut self, node: &syn::ExprForLoop) {
        self.loop_depth += 1;
        visit::visit_expr_for_loop(self, node);
        self.loop_depth -= 1;
    }

    fn visit_expr_while(&mut self, node: &syn::ExprWhile) {
        self.loop_depth += 1;
        visit::visit_expr_while(self, node);
        self.loop_depth -= 1;
    }

    fn visit_expr_loop(&mut self, node: &syn::ExprLoop) {
        self.loop_depth += 1;
        visit::visit_expr_loop(self, node);
        self.loop_depth -= 1;
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        let ordering = matches!(
            node.op,
            BinOp::Le(_) | BinOp::Lt(_) | BinOp::Ge(_) | BinOp::Gt(_)
        );
        if ordering {
            let left_tolerance = is_tolerance_expr(&node.left, self.profile);
            let right_tolerance = is_tolerance_expr(&node.right, self.profile);
            if left_tolerance != right_tolerance {
                self.tolerance = true;
            }
            if self.loop_depth > 0
                && (is_distance_expr(&node.left, &self.distance_vars)
                    || is_distance_expr(&node.right, &self.distance_vars))
            {
                self.nearest = true;
            }
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if matches!(
            name.as_str(),
            "get" | "get_mut" | "entry" | "insert" | "contains_key" | "remove"
        ) && node.args.first().is_some_and(is_bits_expr)
        {
            self.bits_key = true;
        }
        if matches!(
            name.as_str(),
            "min_by" | "min_by_key" | "max_by" | "max_by_key" | "position" | "find"
        ) && node.args.iter().any(closure_has_distance)
        {
            self.nearest = true;
        }
        visit::visit_expr_method_call(self, node);
    }
}

fn closure_has_distance(expr: &Expr) -> bool {
    let Expr::Closure(closure) = expr else {
        return false;
    };
    struct Finder(bool);
    impl Visit<'_> for Finder {
        fn visit_expr(&mut self, node: &Expr) {
            if is_distance_expr(node, &HashSet::new()) {
                self.0 = true;
            }
            visit::visit_expr(self, node);
        }
    }
    let mut finder = Finder(false);
    finder.visit_expr(&closure.body);
    finder.0
}

fn analyze_r2b(parsed: &Parsed, index: &TagIndex, profile: &Profile, out: &mut Vec<Finding>) {
    for function in functions(parsed) {
        if function.is_test || !identity_return(&function, profile, index) {
            continue;
        }
        let mut visitor = RecoveryVisitor {
            profile,
            loop_depth: 0,
            distance_vars: HashSet::new(),
            bits_key: false,
            nearest: false,
            tolerance: false,
        };
        visitor.visit_block(function.body);
        let mut mechanisms = Vec::new();
        if visitor.bits_key {
            mechanisms.push("to_bits_key");
        }
        if visitor.nearest {
            mechanisms.push("nearest_search");
        }
        if visitor.tolerance {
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

/// The name-based checks REP-2 shipped inside R2-a (a map lookup whose key
/// text says "bits"/"key"/"coordinate", and `to_bits() == to_bits()`) do not
/// track producers, so they live in the census, not the gate (REP-3 fix 2).
struct BitsProxy<'a> {
    file: &'a str,
    function: String,
    out: &'a mut Vec<Finding>,
}

impl BitsProxy<'_> {
    fn mark(&mut self, line: usize, mechanism: &str) {
        let function = self.function.clone();
        push_finding(
            self.out,
            self.file,
            line,
            &function,
            "R2-a-proxy",
            "Other",
            mechanism,
            Vec::new(),
        );
    }
}

impl Visit<'_> for BitsProxy<'_> {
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

    fn visit_item_mod(&mut self, node: &syn::ItemMod) {
        if node.ident.to_string().starts_with("test") || has_cfg_test(&node.attrs) {
            return;
        }
        visit::visit_item_mod(self, node);
    }

    fn visit_expr_binary(&mut self, node: &syn::ExprBinary) {
        if matches!(node.op, BinOp::Eq(_) | BinOp::Ne(_))
            && is_bits_expr(&node.left)
            && is_bits_expr(&node.right)
        {
            self.mark(node.span().start().line, "bits_equality");
        }
        visit::visit_expr_binary(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if name == "get" || name == "entry" {
            if let Some(arg) = node.args.first() {
                let text = expr_text(arg).to_ascii_lowercase();
                let keyish = is_bits_expr(arg)
                    || ident_tokens(&text).iter().any(|token| {
                        matches!(token.as_str(), "bits" | "bit" | "key" | "coordinate")
                    });
                if keyish {
                    self.mark(node.span().start().line, "bits_key_lookup");
                }
            }
        }
        visit::visit_expr_method_call(self, node);
    }
}

fn analyze_r2a_proxy(parsed: &Parsed, out: &mut Vec<Finding>) {
    let mut visitor = BitsProxy {
        file: &parsed.rel,
        function: String::new(),
        out,
    };
    visitor.visit_file(&parsed.file);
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
    loops: Vec<(Vec<String>, String)>,
    out: Vec<Finding>,
}

/// What a pipeline loop iterates, by the words in its iterated expression and its
/// bound names. An index loop over `0..n` names no entity and is not a filter site.
const PIPELINE_ENTITIES: &[&str] = &[
    "arc", "cell", "seed", "fragment", "vert", "edge", "face", "pair", "segment", "trace",
];

/// The identifiers of a loop pattern (`(i, arc)` binds `i` and `arc`).
fn pattern_idents(pat: &syn::Pat) -> Vec<String> {
    #[derive(Default)]
    struct Idents(Vec<String>);
    impl<'ast> Visit<'ast> for Idents {
        fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
            self.0.push(node.ident.to_string());
            visit::visit_pat_ident(self, node);
        }
    }
    let mut idents = Idents::default();
    idents.visit_pat(pat);
    idents.0
}

/// True when the block is exactly `continue;`.
fn is_bare_continue(block: &syn::Block) -> bool {
    match block.stmts.as_slice() {
        [syn::Stmt::Expr(Expr::Continue(_), _)] => true,
        _ => false,
    }
}

/// Whether a call in `cond` receives one of `bound` as an argument: the loop's
/// element is handed to a predicate that decides it is dropped. A method on the
/// element with no element argument (`arc.points.len()`) is not one.
fn call_takes_bound(cond: &Expr, bound: &[String]) -> bool {
    struct Calls<'a> {
        bound: &'a [String],
        found: bool,
    }
    impl Calls<'_> {
        fn check(&mut self, args: &syn::punctuated::Punctuated<Expr, syn::Token![,]>) {
            for arg in args {
                let text = expr_text(arg);
                if text
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|word| self.bound.iter().any(|name| name == word))
                {
                    self.found = true;
                }
            }
        }
    }
    impl<'ast> Visit<'ast> for Calls<'_> {
        fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
            self.check(&node.args);
            visit::visit_expr_call(self, node);
        }
        fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
            self.check(&node.args);
            visit::visit_expr_method_call(self, node);
        }
    }
    let mut calls = Calls {
        bound,
        found: false,
    };
    calls.visit_expr(cond);
    calls.found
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

    fn visit_expr_for_loop(&mut self, node: &syn::ExprForLoop) {
        self.loops.push((
            pattern_idents(&node.pat),
            expr_text(&node.expr).to_ascii_lowercase(),
        ));
        visit::visit_expr_for_loop(self, node);
        self.loops.pop();
    }

    /// RIMBEAD-1 (2e2075c3): `if retraces(arc, &anchors) { continue; }` dropped a
    /// trace arc, and the let-else rule below could not see it. A loop over pipeline
    /// entities that hands its element to a predicate and skips it loses that entity
    /// silently unless something records the drop.
    fn visit_expr_if(&mut self, node: &syn::ExprIf) {
        if node.else_branch.is_none() && is_bare_continue(&node.then_branch) {
            if let Some((bound, over)) = self.loops.last() {
                let entity = PIPELINE_ENTITIES.iter().any(|word| {
                    over.contains(word)
                        || bound
                            .iter()
                            .any(|name| name.to_ascii_lowercase().contains(word))
                });
                if entity && call_takes_bound(&node.cond, bound) {
                    let line = node.span().start().line;
                    self.flag(line, "R2-silent-loss", "filter_continue");
                }
            }
        }
        visit::visit_expr_if(self, node);
    }

    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            if let Some((_, diverge)) = &init.diverge {
                let body = expr_text(diverge).to_ascii_lowercase();
                let lost = body.contains("continue") || body.contains("return");
                if lost && in_pipeline_loop(&self.loops) {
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

struct PathfixVisitor<'a> {
    file: &'a str,
    profile: &'a Profile,
    function: String,
    loops: Vec<(Vec<String>, String)>,
    tolerance_bools: HashSet<String>,
    locals: HashMap<String, String>,
    out: Vec<Finding>,
}

fn in_pipeline_loop(loops: &[(Vec<String>, String)]) -> bool {
    loops.last().is_some_and(|(bound, over)| {
        PIPELINE_ENTITIES
            .iter()
            .any(|word| over.contains(word) || bound.iter().any(|name| name.contains(word)))
    })
}

/// A local is a verifier's output only when its initializer calls one of the
/// exact verifier functions recorded in `loop/registry/profile.toml`. Substring
/// heuristics are not evidence of verification.
fn verifier_text(text: &str, profile: &Profile) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    profile
        .verifiers
        .iter()
        .any(|name| compact.contains(&format!("{name}(")))
}

fn certifying_constructor(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("UniquenessWitness::certified")
        || compact.ends_with("::certified")
        || compact.contains("certified_with_cell")
        || (compact.contains("RegularChart") && compact.contains("from_parts"))
}

fn identity_minting(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("identity") || compact.contains("canonical") || compact.contains("id_fallback")
}

/// Whether a match arm actually refuses or records a witness. A word such as
/// `witness` in a name is not enough; the arm must call `witness::something`
/// or return `Err(..)`.
fn arm_refuses_or_witnesses(body: &Expr) -> bool {
    struct Detector {
        found: bool,
    }
    impl Visit<'_> for Detector {
        fn visit_expr_call(&mut self, node: &syn::ExprCall) {
            let text = expr_text(&Expr::Call(node.clone()));
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.contains("witness::") || compact.starts_with("Err(") {
                self.found = true;
            }
            visit::visit_expr_call(self, node);
        }
        fn visit_expr_return(&mut self, node: &syn::ExprReturn) {
            if let Some(expr) = &node.expr {
                let text = expr_text(expr);
                let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                if compact.starts_with("Err(") {
                    self.found = true;
                }
            }
            visit::visit_expr_return(self, node);
        }
    }
    let mut detector = Detector { found: false };
    detector.visit_expr(body);
    detector.found
}

impl PathfixVisitor<'_> {
    fn flag(&mut self, line: usize, rule: &str, mechanism: &str) {
        push_finding(
            &mut self.out,
            self.file,
            line,
            &self.function,
            rule,
            "Other",
            mechanism,
            Vec::new(),
        );
    }
}

impl Visit<'_> for PathfixVisitor<'_> {
    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        self.tolerance_bools.clear();
        self.locals.clear();
        visit::visit_item_fn(self, node);
        self.function = old;
    }

    fn visit_impl_item_fn(&mut self, node: &syn::ImplItemFn) {
        let old = std::mem::replace(&mut self.function, node.sig.ident.to_string());
        self.tolerance_bools.clear();
        self.locals.clear();
        visit::visit_impl_item_fn(self, node);
        self.function = old;
    }

    fn visit_expr_for_loop(&mut self, node: &syn::ExprForLoop) {
        self.loops.push((
            pattern_idents(&node.pat),
            expr_text(&node.expr).to_ascii_lowercase(),
        ));
        visit::visit_expr_for_loop(self, node);
        self.loops.pop();
    }

    /// A bool computed from a tolerance comparison is a drop when a pipeline
    /// loop then skips the element on it.
    fn visit_local(&mut self, node: &syn::Local) {
        if let Some(init) = &node.init {
            if let Pat::Ident(ident) = &node.pat {
                let text = expr_text(&init.expr);
                self.locals.insert(ident.ident.to_string(), text.clone());
                let comparison = ["<", ">", "==", "!="].iter().any(|op| text.contains(op));
                if comparison && is_tolerance_expr(&init.expr, self.profile) {
                    self.tolerance_bools.insert(ident.ident.to_string());
                }
            }
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_if(&mut self, node: &syn::ExprIf) {
        if node.else_branch.is_none() {
            if let Expr::Let(binding) = &*node.cond {
                if matches!(&*binding.pat, Pat::TupleStruct(_)) && in_pipeline_loop(&self.loops) {
                    let names = pattern_idents(&binding.pat);
                    let body = node.then_branch.to_token_stream().to_string();
                    let records = ["insert", "push", "entry"]
                        .iter()
                        .any(|token| body.contains(token));
                    let used = names.iter().any(|name| {
                        body.split(|c: char| !c.is_alphanumeric() && c != '_')
                            .any(|word| word == name)
                    });
                    if used && records {
                        self.flag(node.span().start().line, "R2-if-let-drop", "if_let_drop");
                    }
                }
            }
            if is_bare_continue(&node.then_branch) && !self.loops.is_empty() {
                if let Expr::Path(path) = &*node.cond {
                    let name = path
                        .path
                        .segments
                        .last()
                        .map(|segment| segment.ident.to_string())
                        .unwrap_or_default();
                    if self.tolerance_bools.contains(&name) {
                        self.flag(
                            node.span().start().line,
                            "R2-computed-drop",
                            "computed_drop",
                        );
                    }
                }
            }
        }
        visit::visit_expr_if(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        if node.method == "contains" {
            let literal = node
                .args
                .first()
                .is_some_and(|arg| matches!(arg, Expr::Lit(lit) if matches!(lit.lit, Lit::Str(_))));
            let receiver = expr_text(&node.receiver).to_ascii_lowercase();
            let prose = ["detail", "failure", "cause", "message", "error", "reason"]
                .iter()
                .any(|token| receiver.contains(token));
            if literal && prose {
                self.flag(
                    node.span().start().line,
                    "R2-prose-classify",
                    "prose_classify",
                );
            }
        }
        visit::visit_expr_method_call(self, node);
    }

    /// A `None`/wildcard arm that mints an identity without a refusal or a
    /// witness is an unnamed fallback.
    fn visit_expr_match(&mut self, node: &syn::ExprMatch) {
        for arm in &node.arms {
            let pat_text: String = arm.pat.to_token_stream().to_string();
            let none_arm = matches!(&arm.pat, Pat::Wild(_))
                || pat_text.replace(' ', "") == "None"
                || pat_text.replace(' ', "").ends_with("::None");
            if !none_arm {
                continue;
            }
            let body = arm.body.to_token_stream().to_string();
            if arm_refuses_or_witnesses(&arm.body) {
                continue;
            }
            if identity_minting(&body) {
                self.flag(
                    arm.body.span().start().line,
                    "R2-identity-fallback",
                    "identity_fallback",
                );
            }
        }
        visit::visit_expr_match(self, node);
    }

    fn visit_expr_call(&mut self, node: &syn::ExprCall) {
        let call_text = expr_text(&Expr::Call(node.clone()));
        if certifying_constructor(&call_text) {
            let compact: String = call_text.chars().filter(|c| !c.is_whitespace()).collect();
            let from_parts = compact.contains("RegularChart") && compact.contains("from_parts");
            for (index, arg) in node.args.iter().enumerate() {
                // The first `RegularChart::from_parts` argument is the chart
                // index, not a certificate value.
                if from_parts && index == 0 {
                    continue;
                }
                let literal = matches!(arg, Expr::Lit(_));
                let unverified = match arg {
                    Expr::Path(path) => {
                        let name = path
                            .path
                            .segments
                            .last()
                            .map(|segment| segment.ident.to_string())
                            .unwrap_or_default();
                        self.locals
                            .get(&name)
                            .is_some_and(|init| !verifier_text(init, self.profile))
                    }
                    _ => false,
                };
                if literal || unverified {
                    self.flag(
                        arg.span().start().line,
                        "R2-certificate-literal",
                        "certificate_literal",
                    );
                    break;
                }
            }
        }
        visit::visit_expr_call(self, node);
    }
}

fn analyze_pathfix_rules(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    let mut visitor = PathfixVisitor {
        file: &parsed.rel,
        profile,
        function: String::new(),
        loops: Vec::new(),
        tolerance_bools: HashSet::new(),
        locals: HashMap::new(),
        out: Vec::new(),
    };
    visitor.visit_file(&parsed.file);
    let test_ranges = test_line_ranges(parsed);
    for finding in visitor.out {
        if test_ranges
            .iter()
            .any(|(start, end)| finding.line as usize >= *start && finding.line as usize <= *end)
        {
            continue;
        }
        out.push(finding);
    }
}

fn analyze_tag_free(parsed: &Parsed, profile: &Profile, out: &mut Vec<Finding>) {
    let mut visitor = CensusVisitor {
        file: &parsed.rel,
        profile,
        function: String::new(),
        loops: Vec::new(),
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
        let bare_h3 = line
            .find("// H-3")
            .is_some_and(|at| line[at + "// H-3".len()..].trim().is_empty());
        let bare_allow = line.find("// @allow").is_some_and(|at| {
            let rest = line[at + "// @allow".len()..].trim();
            rest.is_empty() || rest == ":"
        });
        if bare_h3 || bare_allow {
            push_finding(
                out,
                &parsed.rel,
                line_no,
                "<top>",
                "R2-empty-justification",
                "Other",
                "empty_justification",
                Vec::new(),
            );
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

/// A site carrying an inline `@allow(<rule>)` justification is dispositioned
/// `JUSTIFIED` and does not report. The marker must carry the invariant after
/// the rule name; a bare `@allow` is itself a site (R2-empty-justification).
fn line_allows(source: &str, line: u32, rule: &str) -> bool {
    source
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .is_some_and(|text| {
            text.contains(&format!("@allow({rule}")) || text.contains(&format!("@allow({rule}):"))
        })
}

fn drop_justified(parsed: &[Parsed], findings: &mut Vec<Finding>) {
    findings.retain(|finding| {
        !parsed
            .iter()
            .find(|file| file.rel == finding.file)
            .is_some_and(|file| line_allows(&file.source, finding.line, &finding.rule))
    });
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

/// Deny-by-default scopes: every `.rs` under one of these directories is
/// scanned unless a `[[boolean_exclude]]` entry with a reason names it.
const DENY_SCOPES: &[&str] = &[
    "vendor/truck/truck-shapeops/src/boolean/",
    "truck123d/src/realize/",
];

fn boolean_files(root: &Path, profile: &Profile) -> Result<Vec<String>, String> {
    for (pattern, reason) in &profile.boolean_excludes {
        if reason.trim().is_empty() {
            return Err(format!(
                "boolean_exclude {pattern} has an empty reason; every exclusion must say why"
            ));
        }
    }
    let mut all = Vec::new();
    walk_rs(root, "", &mut all);
    let excluded = |rel: &str| {
        profile
            .boolean_excludes
            .iter()
            .any(|(pattern, _reason)| glob_match(pattern, rel) || rel == pattern)
    };
    let in_glob = |rel: &str| {
        profile
            .boolean_globs
            .iter()
            .any(|pattern| glob_match(pattern, rel) || rel == pattern)
    };
    let mut out: Vec<String> = all
        .into_iter()
        .filter(|rel| {
            let in_deny = DENY_SCOPES.iter().any(|scope| rel.starts_with(scope));
            (in_glob(rel) || in_deny) && !excluded(rel)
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
    drop_justified(&parsed, &mut findings);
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
        analyze_pathfix_rules(file, profile, &mut findings);
        analyze_r2b_proxy(file, profile, &mut findings);
        analyze_r2c_type(file, profile, &mut findings);
        analyze_r2e_proxy(file, profile, &mut findings);
        scan_text_rules(file, &mut findings);
        analyze_r2a_proxy(file, &mut findings);
    }
    dedup_sort(&mut findings);
    drop_justified(&parsed, &mut findings);
    Ok(Census { findings })
}

fn rule_is_warn(rule: &str) -> bool {
    rule == "R2-f" || rule == "R2-a-advisory"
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

/// A reported cross-producer pair with no entry in `contracts.toml` at all is
/// a new, unrecorded pair, and fails (REP-3 fix 4). UNDECIDED entries pass
/// this check; their sites still count against the R2-a ratchet.
pub fn uncontracted_pairs(pairs: &PairAudits) -> Vec<String> {
    pairs
        .iter()
        .filter(|(_, audit)| audit.reported > 0 && !audit.known)
        .map(|((entity, a, b), _)| {
            format!(
                "R2-a reports {entity} {a} / {b}, which has no entry in contracts.toml \
                 (record it; UNDECIDED is allowed)"
            )
        })
        .collect()
}

/// A site's identity for the ratchet: rule, file, function, mechanism. Line
/// numbers are left out so unrelated edits do not churn the baseline.
fn site_key(finding: &Finding) -> String {
    // The producer pair is part of the key (review #7): replacing one
    // comparison with another inside the same function is a new site.
    format!(
        "{}|{}|{}|{}|{}",
        finding.rule,
        finding.file,
        finding.function,
        finding.mechanism,
        finding.forms.join("+")
    )
}

fn site_counts<'a>(findings: impl Iterator<Item = &'a Finding>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for finding in findings {
        *out.entry(site_key(finding)).or_insert(0) += 1;
    }
    out
}

/// Every site whose count exceeds its baseline, including a site that is not
/// in the baseline at all. Swapping one bad site for another fails even when
/// the total is unchanged (REP-3 fix 5).
pub fn site_regressions(
    baseline: &BTreeMap<String, usize>,
    current: &BTreeMap<String, usize>,
) -> Vec<String> {
    current
        .iter()
        .filter_map(|(key, &count)| {
            let allowed = baseline.get(key).copied().unwrap_or(0);
            (count > allowed).then(|| format!("new site {key}: {count} > baseline {allowed}"))
        })
        .collect()
}

fn rule_site_regressions(
    root: &Path,
    findings: &[Finding],
    rule: &str,
) -> Result<Vec<String>, String> {
    let Some(baseline) = read_sites(&sites_path(root))? else {
        return Ok(vec![format!(
            "missing site baseline {}",
            sites_path(root).display()
        )]);
    };
    let prefix = format!("{rule}|");
    let baseline: BTreeMap<String, usize> = baseline
        .into_iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .collect();
    let current = site_counts(findings.iter().filter(|finding| finding.rule == rule));
    Ok(site_regressions(&baseline, &current))
}

fn sites_path(root: &Path) -> PathBuf {
    root.join("loop/registry/sites.json")
}

fn read_sites(path: &Path) -> Result<Option<BTreeMap<String, usize>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("bad site baseline {}: {e}", path.display()))
}

fn write_sites(path: &Path, sites: &BTreeMap<String, usize>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(sites)
        .map(|text| text + "\n")
        .map_err(|e| format!("cannot serialize sites: {e}"))?;
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Counts every inline `@allow(<rule>)` marker by rule and by file. An
/// `@allow` removes a finding, so the counts are ratcheted like any other
/// silent drop.
fn allow_entries(
    parsed: &[Parsed],
) -> (BTreeMap<String, usize>, BTreeMap<(String, String), usize>) {
    let mut per_rule: BTreeMap<String, usize> = BTreeMap::new();
    let mut per_file: BTreeMap<(String, String), usize> = BTreeMap::new();
    for file in parsed {
        for line in file.source.lines() {
            let mut search = line;
            while let Some(at) = search.find("@allow(") {
                let rest = &search[at + "@allow(".len()..];
                let Some(end) = rest.find(')') else {
                    break;
                };
                let rule = rest[..end].trim().to_string();
                if !rule.is_empty() {
                    *per_rule.entry(rule.clone()).or_insert(0) += 1;
                    *per_file.entry((file.rel.clone(), rule)).or_insert(0) += 1;
                }
                search = &rest[end + 1..];
            }
        }
    }
    (per_rule, per_file)
}

fn scanned_parsed(root: &Path, profile: &Profile) -> Result<Vec<Parsed>, String> {
    let mut rels = tag_files(root, profile)?;
    rels.extend(boolean_files(root, profile)?);
    rels.sort();
    rels.dedup();
    load_paths(root, &rels)
}

fn allow_slug(rule: &str) -> String {
    rule.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

fn allow_rule_path(root: &Path, rule: &str) -> PathBuf {
    root.join("loop/registry/allows")
        .join(format!("rule__{}.count", allow_slug(rule)))
}

fn allow_file_path(root: &Path, file: &str, rule: &str) -> PathBuf {
    root.join("loop/registry/allows").join(format!(
        "file__{}__{}.count",
        census_slug(file),
        allow_slug(rule)
    ))
}

fn allow_regressions(root: &Path, parsed: &[Parsed]) -> Result<Vec<String>, String> {
    let (per_rule, per_file) = allow_entries(parsed);
    let mut errors = Vec::new();
    let mut check = |path: PathBuf, count: usize, label: String| -> Result<(), String> {
        let ceiling = if path.exists() { read_count(&path)? } else { 0 };
        if count > ceiling {
            errors.push(format!(
                "allow ratchet exceeded: {label} {count} > {ceiling}"
            ));
        }
        Ok(())
    };
    for (rule, count) in per_rule {
        check(
            allow_rule_path(root, &rule),
            count,
            format!("@allow({rule})"),
        )?;
    }
    for ((file, rule), count) in per_file {
        check(
            allow_file_path(root, &file, &rule),
            count,
            format!("{file} @allow({rule})"),
        )?;
    }
    Ok(errors)
}

fn write_allow_counts(root: &Path, parsed: &[Parsed]) -> Result<(), String> {
    let dir = root.join("loop/registry/allows");
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("cannot clear {}: {e}", dir.display()))?;
    }
    let (per_rule, per_file) = allow_entries(parsed);
    for (rule, count) in per_rule {
        write_count(&allow_rule_path(root, &rule), count)?;
    }
    for ((file, rule), count) in per_file {
        write_count(&allow_file_path(root, &file, &rule), count)?;
    }
    Ok(())
}

pub fn render_allows(root: &Path, profile: &Profile) -> Result<String, String> {
    let parsed = scanned_parsed(root, profile)?;
    let (per_rule, per_file) = allow_entries(&parsed);
    let mut out = String::new();
    out.push_str("allow by rule:\n");
    for (rule, count) in per_rule {
        out.push_str(&format!("@allow({rule}): {count}\n"));
    }
    out.push_str("allow by file:\n");
    for ((file, rule), count) in per_file {
        out.push_str(&format!("{file} @allow({rule}): {count}\n"));
    }
    Ok(out)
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
    errors.extend(uncontracted_pairs(&run.pairs));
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
    let current = site_counts(
        run.findings
            .iter()
            .filter(|finding| !rule_is_warn(&finding.rule))
            .chain(census.findings.iter()),
    );
    match read_sites(&sites_path(root))? {
        Some(baseline) => errors.extend(site_regressions(&baseline, &current)),
        None => errors.push(format!(
            "missing site baseline {}",
            sites_path(root).display()
        )),
    }
    let allow_parsed = scanned_parsed(root, profile)?;
    errors.extend(allow_regressions(root, &allow_parsed)?);
    Ok(errors)
}

pub fn check_rule(root: &Path, profile: &Profile, rule: &str) -> Result<Vec<String>, String> {
    if rule.starts_with("R2-address")
        || rule == "R2-a-proxy"
        || rule == "R2-b-proxy"
        || rule == "R2-c-type"
        || rule == "R2-semantic-default"
        || rule == "R2-silent-loss"
        || rule == "R2-defaulted"
        || rule == "R2-literal-verdict"
        || rule == "R2-certificate-literal"
        || rule == "R2-identity-fallback"
        || rule == "R2-if-let-drop"
        || rule == "R2-computed-drop"
        || rule == "R2-prose-classify"
        || rule == "R2-empty-justification"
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
        errors.extend(rule_site_regressions(root, &census.findings, rule)?);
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
        errors.extend(uncontracted_pairs(&run.pairs));
    }
    errors.extend(rule_site_regressions(root, &run.findings, rule)?);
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
    let sites = site_counts(
        run.findings
            .iter()
            .filter(|finding| !rule_is_warn(&finding.rule))
            .chain(census.findings.iter()),
    );
    write_sites(&sites_path(root), &sites)?;
    let allow_parsed = scanned_parsed(root, profile)?;
    write_allow_counts(root, &allow_parsed)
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
            "R2-a" | "R2-a-advisory" => analyze_r2a(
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
            | "R2-a-proxy"
            | "R2-b-proxy"
            | "R2-c-type"
            | "R2-semantic-default"
            | "R2-silent-loss"
            | "R2-defaulted"
            | "R2-literal-verdict"
            | "R2-certificate-literal"
            | "R2-identity-fallback"
            | "R2-if-let-drop"
            | "R2-computed-drop"
            | "R2-prose-classify"
            | "R2-empty-justification" => {
                analyze_tag_free(file, profile, &mut findings);
                analyze_pathfix_rules(file, profile, &mut findings);
                analyze_r2b_proxy(file, profile, &mut findings);
                analyze_r2c_type(file, profile, &mut findings);
                analyze_r2e_proxy(file, profile, &mut findings);
                scan_text_rules(file, &mut findings);
                analyze_r2a_proxy(file, &mut findings);
                findings.retain(|finding| finding.rule == rule);
            }
            _ => return Err(format!("unknown rule {rule}")),
        }
    }
    if rule == "R2-a" || rule == "R2-a-advisory" {
        findings.retain(|finding| finding.rule == rule);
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
    out.push_str(&render_allows(root, profile)?);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn filter_sites(source: &str) -> usize {
        let parsed = parse_file("fixture.rs", source.to_string()).expect("fixture parses");
        let mut findings = Vec::new();
        analyze_tag_free(&parsed, &Profile::default(), &mut findings);
        findings
            .iter()
            .filter(|finding| finding.mechanism == "filter_continue")
            .count()
    }

    #[test]
    fn the_rimbead_drop_is_a_silent_loss_site() {
        // The literal shape of 2e2075c3's float_cover.rs change.
        let source = "fn trace_face_arcs(trace: T) {
            let anchors = super::sliver_cell::seeded_anchors(&trace.arcs);
            for (ordinal, arc) in trace.arcs.iter().enumerate() {
                if arc.left_points.len() != arc.right_points.len() {
                    continue;
                }
                if super::sliver_cell::retraces_an_anchored_arc(arc, &anchors) {
                    continue;
                }
                use_arc(ordinal, arc);
            }
        }";
        assert_eq!(
            filter_sites(source),
            1,
            "the predicate drop, not the length check"
        );
    }

    #[test]
    fn method_predicates_and_set_membership_count_too() {
        let source = "fn f(cells: V, seen: S) {
            for cell in cells.iter() {
                if seen.contains(&cell.id) { continue; }
                keep(cell);
            }
        }";
        assert_eq!(filter_sites(source), 1);
    }

    #[test]
    fn non_drops_are_not_filter_sites() {
        // No entity in the loop.
        assert_eq!(
            filter_sites("fn f(n: N) { for i in 0..n { if skip(i) { continue; } g(i); } }"),
            0
        );
        // The branch does more than skip, so something can record the drop.
        assert_eq!(
            filter_sites(
                "fn f(a: A) { for arc in a { if bad(arc) { count += 1; continue; } g(arc); } }"
            ),
            0
        );
        // An else means the element is handled either way.
        assert_eq!(
            filter_sites(
                "fn f(a: A) { for arc in a { if bad(arc) { continue; } else { g(arc); } } }"
            ),
            0
        );
        // The element isn't an argument of the condition's call.
        assert_eq!(
            filter_sites("fn f(a: A) { for arc in a { if off() { continue; } g(arc); } }"),
            0
        );
    }

    #[test]
    fn swapping_one_site_for_another_fails_the_site_ratchet() {
        let baseline: BTreeMap<String, usize> = [("R2-a|f.rs|old_fn|form_equality".to_string(), 1)]
            .into_iter()
            .collect();
        let swapped: BTreeMap<String, usize> = [("R2-a|f.rs|new_fn|form_equality".to_string(), 1)]
            .into_iter()
            .collect();
        let regressions = site_regressions(&baseline, &swapped);
        assert_eq!(
            regressions.len(),
            1,
            "a new site fails even at an equal total"
        );
        assert!(regressions[0].contains("new_fn"));
        assert!(site_regressions(&baseline, &baseline).is_empty());
        let fixed: BTreeMap<String, usize> = BTreeMap::new();
        assert!(
            site_regressions(&baseline, &fixed).is_empty(),
            "removing a site passes"
        );
    }

    #[test]
    fn an_unrecorded_reported_pair_fails_and_a_recorded_one_passes() {
        let mut pairs = PairAudits::new();
        let key = ("V".to_string(), "a".to_string(), "b".to_string());
        pairs.insert(
            key.clone(),
            PairAudit {
                inspected: 1,
                reported: 1,
                contracted: false,
                known: false,
            },
        );
        assert_eq!(uncontracted_pairs(&pairs).len(), 1, "the check can fail");
        pairs.get_mut(&key).map(|audit| audit.known = true);
        assert!(
            uncontracted_pairs(&pairs).is_empty(),
            "an UNDECIDED entry records the pair"
        );
    }

    /// Runs R2-a on one in-memory source (no repo tags, no contracts unless
    /// given) and returns (R2-a findings, advisory findings, unresolved).
    fn r2a_on(
        source: &str,
        contracts: &[(String, String, String, String)],
    ) -> (Vec<Finding>, Vec<Finding>, usize, PairAudits) {
        let parsed = vec![parse_file("fixture.rs", source.to_string()).expect("fixture parses")];
        let index = load_tag_index(Path::new("::no-root::"), &parsed).expect("tags load");
        let profile = Profile {
            tolerance_patterns: vec!["tol".into(), "TOL".into()],
            ..Profile::default()
        };
        let mut findings = Vec::new();
        let (mut unresolved, mut inspected) = (0usize, 0usize);
        let mut pairs = PairAudits::new();
        analyze_r2a(
            &parsed[0],
            &index,
            &profile,
            contracts,
            &mut findings,
            &mut unresolved,
            &mut inspected,
            &mut pairs,
        );
        let (gate, advisory): (Vec<_>, Vec<_>) = findings
            .into_iter()
            .partition(|finding| finding.rule == "R2-a");
        (gate, advisory, unresolved, pairs)
    }

    fn adversarial(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/adversarial")
            .join(name);
        std::fs::read_to_string(path).expect("fixture exists")
    }

    fn pair_of(finding: &Finding) -> Vec<String> {
        finding.forms.clone()
    }

    #[test]
    fn a01_known_plus_unknown_stays_unresolved() {
        let (gate, _, unresolved, _) = r2a_on(&adversarial("a01_unknown_mix.rs"), &[]);
        assert!(gate.is_empty());
        assert_eq!(
            unresolved, 1,
            "an untagged call must leave the comparison unresolved"
        );
    }

    #[test]
    fn a02_known_base_does_not_borrow_another_entitys_field_tag() {
        let (gate, _, unresolved, _) = r2a_on(&adversarial("a02_field_other_entity.rs"), &[]);
        assert!(gate.is_empty(), "invented provenance: {gate:?}");
        assert!(unresolved >= 1);
    }

    #[test]
    fn a03_conditional_reassignment_keeps_both_origins() {
        let (gate, _, _, _) = r2a_on(&adversarial("a03_conditional_reassign.rs"), &[]);
        assert_eq!(gate.len(), 1);
        let (gate, _, _, _) = r2a_on(&adversarial("a03b_branch_join.rs"), &[]);
        assert_eq!(
            gate.len(),
            1,
            "x may still be the stored image after the branch"
        );
        assert_eq!(pair_of(&gate[0]), vec!["V.stored_image", "V.traced_image"]);
    }

    #[test]
    fn a04_inner_shadow_does_not_leak() {
        let (gate, _, _, _) = r2a_on(&adversarial("a04_shadowing.rs"), &[]);
        assert!(gate.is_empty(), "the inner x leaked: {gate:?}");
    }

    #[test]
    fn a05_tagged_producer_returns_its_declared_form() {
        let (gate, _, _, _) = r2a_on(&adversarial("a05_tagged_fn_unrelated_args.rs"), &[]);
        assert!(gate.is_empty(), "{gate:?}");
    }

    #[test]
    fn a06_unwrap_or_keeps_the_fallback_origin() {
        let (gate, _, _, _) = r2a_on(&adversarial("a06_unwrap_or_fallback.rs"), &[]);
        assert_eq!(gate.len(), 1);
    }

    #[test]
    fn a07_a_sum_against_a_tolerance_is_advisory_not_a_proximity_claim() {
        let (gate, advisory, _, _) = r2a_on(&adversarial("a07_sum_not_identity.rs"), &[]);
        assert!(gate.is_empty(), "{gate:?}");
        assert_eq!(advisory.len(), 1, "still visible as advisory");
    }

    #[test]
    fn a08_replacing_a_comparison_inside_one_function_is_a_new_site() {
        let (base, _, _, _) = r2a_on(&adversarial("a08_same_fn_swap_base.rs"), &[]);
        let (swapped, _, _, _) = r2a_on(&adversarial("a08_same_fn_swap_new.rs"), &[]);
        let base = site_counts(base.iter());
        let swapped = site_counts(swapped.iter());
        assert_eq!(
            base.values().sum::<usize>(),
            swapped.values().sum::<usize>()
        );
        assert_eq!(site_regressions(&base, &swapped).len(), 1);
    }

    #[test]
    fn a09_a_new_use_of_an_undecided_pair_is_a_new_obligation() {
        let undecided = vec![(
            "V".to_string(),
            "stored_image".to_string(),
            "traced_image".to_string(),
            "not_comparable".to_string(),
        )];
        let (gate, _, _, pairs) = r2a_on(&adversarial("a08_same_fn_swap_base.rs"), &undecided);
        assert_eq!(gate.len(), 1, "UNDECIDED is reported, not approved");
        assert!(
            uncontracted_pairs(&pairs).is_empty(),
            "the pair is recorded"
        );
        let baseline = BTreeMap::new();
        assert_eq!(
            site_regressions(&baseline, &site_counts(gate.iter())).len(),
            1,
            "a use not in the baseline fails even though the pair is recorded"
        );
    }

    #[test]
    fn a10_renaming_locals_changes_nothing() {
        let (a, _, _, _) = r2a_on(&adversarial("a03_conditional_reassign.rs"), &[]);
        let (b, _, _, _) = r2a_on(&adversarial("a10_renamed.rs"), &[]);
        let keys = |f: &[Finding]| {
            f.iter()
                .map(|x| (x.mechanism.clone(), x.forms.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&a), keys(&b));
    }

    #[test]
    fn an_ambiguous_name_resolves_to_no_form() {
        let a = Form {
            entity: "V".into(),
            form: "uv".into(),
            from: None,
        };
        let b = Form {
            entity: "E".into(),
            form: "uv".into(),
            from: None,
        };
        assert_eq!(unique_form(&[a.clone(), a.clone()]), Some(a.clone()));
        assert_eq!(unique_form(&[a, b]), None);
    }

    fn pathfix_profile() -> Profile {
        Profile {
            tolerance_patterns: vec!["tau_in".into(), "tau".into(), "tol".into()],
            verifiers: vec!["contraction_norm".into(), "distance".into()],
            ..Profile::default()
        }
    }

    fn pathfix_sites(rule: &str, source: &str) -> usize {
        let parsed = parse_file("fixture.rs", source.to_string()).expect("fixture parses");
        let mut findings = Vec::new();
        analyze_pathfix_rules(&parsed, &pathfix_profile(), &mut findings);
        findings
            .iter()
            .filter(|finding| finding.rule == rule)
            .count()
    }

    fn text_sites(rule: &str, source: &str) -> usize {
        let parsed = parse_file("fixture.rs", source.to_string()).expect("fixture parses");
        let mut findings = Vec::new();
        scan_text_rules(&parsed, &mut findings);
        findings
            .iter()
            .filter(|finding| finding.rule == rule)
            .count()
    }

    #[test]
    fn certificate_literals_fire_and_a_measured_value_stays_quiet() {
        let fixture = "fn f(center: C, radius: R) -> bool {
            let _w = UniquenessWitness::certified(center, radius, 0.0);
            true
        }";
        assert_eq!(pathfix_sites("R2-certificate-literal", fixture), 1);
        let control = "fn f(center: C, radius: R, contraction: f64) -> bool {
            let _w = UniquenessWitness::certified(center, radius, contraction);
            true
        }";
        assert_eq!(pathfix_sites("R2-certificate-literal", control), 0);
    }

    #[test]
    fn an_unwitnessed_identity_fallback_fires_and_a_refusal_stays_quiet() {
        let fixture = "fn f(leaf: usize, face: u32, vertex: usize) -> u64 {
            match lookup(vertex) {
                Some(id) => id,
                None => local_vertex_identity(leaf, face, vertex),
            }
        }";
        assert_eq!(pathfix_sites("R2-identity-fallback", fixture), 1);
        let control = "fn f(leaf: usize, face: u32, vertex: usize) -> u64 {
            match lookup(vertex) {
                Some(id) => id,
                None => { refusal(leaf, face, vertex); 0 }
            }
        }";
        assert_eq!(pathfix_sites("R2-identity-fallback", control), 0);
    }

    #[test]
    fn an_if_let_drop_in_a_pipeline_loop_fires_and_an_else_stays_quiet() {
        let fixture = "fn f(arcs: Vec<A>, out: O) {
            for arc in arcs {
                if let Some(vertex) = find_dcel_vertex(arc) {
                    out.insert(vertex);
                }
            }
        }";
        assert_eq!(pathfix_sites("R2-if-let-drop", fixture), 1);
        let control = "fn f(arcs: Vec<A>, out: O) {
            for arc in arcs {
                if let Some(vertex) = find_dcel_vertex(arc) {
                    out.insert(vertex);
                } else {
                    out.insert(0);
                }
            }
        }";
        assert_eq!(pathfix_sites("R2-if-let-drop", control), 0);
    }

    #[test]
    fn a_computed_tolerance_drop_fires_and_a_plain_comparison_stays_quiet() {
        let fixture = "fn f(arcs: Vec<A>) {
            for arc in arcs {
                let close = distance(arc) <= tau_in;
                if close { continue; }
                keep(arc);
            }
        }";
        assert_eq!(pathfix_sites("R2-computed-drop", fixture), 1);
        let control = "fn f(arcs: Vec<A>) {
            for arc in arcs {
                let close = distance(arc) <= 1.0;
                if close { continue; }
                keep(arc);
            }
        }";
        assert_eq!(pathfix_sites("R2-computed-drop", control), 0);
    }

    #[test]
    fn prose_classification_on_a_failure_detail_fires_and_a_name_stays_quiet() {
        let fixture = "fn f(failure: F) -> u8 {
            if failure.detail.contains(\"FarEnd\") { 1 } else { 0 }
        }";
        assert_eq!(pathfix_sites("R2-prose-classify", fixture), 1);
        let control = "fn f(name: N) -> u8 {
            if name.contains(\"FarEnd\") { 1 } else { 0 }
        }";
        assert_eq!(pathfix_sites("R2-prose-classify", control), 0);
    }

    #[test]
    fn an_empty_justification_fires_and_a_reasoned_one_stays_quiet() {
        let fixture = "fn f() {\n    let x = 1.0; // H-3\n    let _ = x;\n}\n";
        assert_eq!(text_sites("R2-empty-justification", fixture), 1);
        let control =
            "fn f() {\n    let x = 1.0; // H-3: from the recorded sample\n    let _ = x;\n    let y = 0.0; // @allow(clippy::unwrap_used)\n}\n";
        assert_eq!(text_sites("R2-empty-justification", control), 0);
    }

    #[test]
    fn a_verifier_is_an_exact_function_call_not_a_name_fragment() {
        let fixture = "fn f(size: f64, c: C, r: R) -> bool {
            let q = 0.5 * size;
            let _w = UniquenessWitness::certified(c, r, q);
            true
        }";
        assert_eq!(pathfix_sites("R2-certificate-literal", fixture), 1);
        let control = "fn f(m: M, c: C, r: R) -> bool {
            let q = contraction_norm(m);
            let _w = UniquenessWitness::certified(c, r, q);
            true
        }";
        assert_eq!(pathfix_sites("R2-certificate-literal", control), 0);
    }

    #[test]
    fn a_witness_word_in_an_arm_name_does_not_suppress_the_fallback() {
        let fixture =
            "fn f(leaf: usize, face: u32, vertex: usize, name_with_witness: bool) -> u64 {
            match lookup(vertex) {
                Some(id) => id,
                None => {
                    if name_with_witness {
                        local_vertex_identity(leaf, face, vertex)
                    } else {
                        local_vertex_identity(leaf, face, vertex)
                    }
                }
            }
        }";
        assert_eq!(pathfix_sites("R2-identity-fallback", fixture), 1);
        let control = "fn f(leaf: usize, face: u32, vertex: usize) -> u64 {
            match lookup(vertex) {
                Some(id) => id,
                None => {
                    witness::event(\"identity\", \"fallback\");
                    local_vertex_identity(leaf, face, vertex)
                }
            }
        }";
        assert_eq!(pathfix_sites("R2-identity-fallback", control), 0);
    }

    #[test]
    fn a_computed_tolerance_drop_fires_in_any_loop_not_only_a_pipeline_name() {
        let fixture = "fn f(ordered: V) {
            for start in ordered {
                let close = distance(start.model, p) <= tau_in;
                if close { continue; }
                keep(start);
            }
        }";
        assert_eq!(pathfix_sites("R2-computed-drop", fixture), 1);
    }

    fn unique_temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("repscan_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("temp root");
        root
    }

    #[test]
    fn the_boolean_scope_keeps_globs_and_an_exclude_must_say_why() {
        let root = unique_temp_root("scope");
        fs::create_dir_all(root.join("truck123d/src/csg")).expect("csg dir");
        fs::write(root.join("truck123d/src/csg/kept.rs"), "fn f() {}\n").expect("kept file");
        fs::create_dir_all(root.join("truck123d/src/other")).expect("other dir");
        fs::write(root.join("truck123d/src/other/skipped.rs"), "fn f() {}\n")
            .expect("skipped file");
        let profile = Profile {
            boolean_globs: vec!["truck123d/src/csg/**".into()],
            ..Profile::default()
        };
        let files = boolean_files(&root, &profile).expect("scope loads");
        assert!(files.contains(&"truck123d/src/csg/kept.rs".to_string()));
        assert!(!files.contains(&"truck123d/src/other/skipped.rs".to_string()));
        let bad = Profile {
            boolean_excludes: vec![("truck123d/src/csg/**".into(), String::new())],
            ..profile
        };
        assert!(
            boolean_files(&root, &bad).is_err(),
            "an empty reason is an error"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn allow_markers_are_counted_and_ratcheted() {
        let parsed = vec![parse_file(
            "fixture.rs",
            "fn f() {\n    let x = 1.0; // @allow(R2-silent-loss): why\n    let y = 2.0; // @allow(R2-silent-loss): why\n}\n"
                .to_string(),
        )
        .expect("fixture parses")];
        let (per_rule, per_file) = allow_entries(&parsed);
        assert_eq!(per_rule.get("R2-silent-loss"), Some(&2));
        assert_eq!(
            per_file.get(&("fixture.rs".to_string(), "R2-silent-loss".to_string())),
            Some(&2)
        );

        let root = unique_temp_root("allow");
        fs::create_dir_all(root.join("loop/registry/allows")).expect("allow dir");
        let rule_path = allow_rule_path(&root, "R2-silent-loss");
        let file_path = allow_file_path(&root, "fixture.rs", "R2-silent-loss");
        write_count(&rule_path, 1).expect("rule baseline");
        write_count(&file_path, 1).expect("file baseline");
        assert_eq!(allow_regressions(&root, &parsed).expect("check").len(), 2);
        write_count(&rule_path, 2).expect("rule baseline raised");
        write_count(&file_path, 2).expect("file baseline raised");
        assert!(allow_regressions(&root, &parsed).expect("check").is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
