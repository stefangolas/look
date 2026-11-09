//! REP-1 representation registry scanner and checker.
//!
//! Scans the packet's `write_allow` Rust sources with `syn` (never regex),
//! computes the geometric type closure, reads representation tags from inline
//! doc comments or `loop/registry/tags.toml`, checks the fail-open patterns and
//! their ratchets, and emits `loop/registry/registry.json` deterministically.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Fields, ImplItem, Lit, Pat, TraitItem, Type};

mod dataflow;

const FILES: &[&str] = &[
    "truck123d/src/realize/mod.rs",
    "truck123d/src/realize/leaf/mod.rs",
    "truck123d/src/realize/leaf/loft.rs",
    "truck123d/src/realize/leaf/loft_nets.rs",
    "truck123d/src/realize/leaf/prism.rs",
    "vendor/truck/truck-shapeops/src/boolean/nary.rs",
    "vendor/truck/truck-shapeops/src/boolean/float_cover.rs",
    "vendor/truck/truck-shapeops/src/boolean/float_trace.rs",
    "vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs",
    "vendor/truck/truck-shapeops/src/boolean/nclassify.rs",
    "vendor/truck/truck-shapeops/src/boolean/seed_float.rs",
    "vendor/truck/truck-epistemics/src/realize.rs",
];

const ENTITIES: &[&str] = &[
    "V", "E", "F", "Seed", "Arc", "DcelV", "DcelE", "Fragment", "Leaf", "Contact", "Other",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn rel_key(rel: &str, name: &str) -> String {
    // `src/`-relative item path, e.g. `boolean/nary.rs::LeafBoundary::vertices`.
    let tail = rel.replace('\\', "/");
    let tail = match tail.find("/src/") {
        Some(index) => &tail[index + 5..],
        None => tail.as_str(),
    };
    format!("{tail}::{name}")
}

struct Parsed {
    rel: String,
    source: String,
    file: syn::File,
}

#[derive(Clone)]
struct StructInfo {
    key: String,
    name: String,
    fields: Vec<(String, Type)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Field,
    Function,
}

struct Item {
    key: String,
    kind: ItemKind,
    ty: String,
    geometric: bool,
    inline_rep: Option<String>,
    line: usize,
}

#[derive(Default)]
struct Analysis {
    structs: Vec<StructInfo>,
    items: Vec<Item>,
}

fn load(root: &Path) -> Result<Vec<Parsed>, String> {
    let mut out = Vec::new();
    for rel in FILES {
        let path = root.join(rel);
        let source = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let file = syn::parse_file(&source)
            .map_err(|e| format!("cannot parse {}: {e}", path.display()))?;
        out.push(Parsed {
            rel: (*rel).to_string(),
            source,
            file,
        });
    }
    Ok(out)
}

fn load_one(rel: &str, source: &str) -> Result<Vec<Parsed>, String> {
    let file = syn::parse_file(source).map_err(|e| format!("cannot parse {rel}: {e}"))?;
    Ok(vec![Parsed {
        rel: rel.to_string(),
        source: source.to_string(),
        file,
    }])
}

struct StructCollector<'a> {
    rel: &'a str,
    out: &'a mut Vec<StructInfo>,
    modules: Vec<String>,
}

fn module_prefix(modules: &[String]) -> String {
    if modules.is_empty() {
        String::new()
    } else {
        format!("{}::", modules.join("::"))
    }
}

impl Visit<'_> for StructCollector<'_> {
    fn visit_item_mod(&mut self, node: &syn::ItemMod) {
        self.modules.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.modules.pop();
    }

    fn visit_item_struct(&mut self, node: &syn::ItemStruct) {
        let name = node.ident.to_string();
        let mut fields = Vec::new();
        match &node.fields {
            Fields::Named(named) => {
                for field in &named.named {
                    if let Some(ident) = &field.ident {
                        fields.push((ident.to_string(), field.ty.clone()));
                    }
                }
            }
            Fields::Unnamed(unnamed) => {
                for (index, field) in unnamed.unnamed.iter().enumerate() {
                    fields.push((index.to_string(), field.ty.clone()));
                }
            }
            Fields::Unit => {}
        }
        let prefix = module_prefix(&self.modules);
        self.out.push(StructInfo {
            key: rel_key(self.rel, &format!("{prefix}{name}")),
            name,
            fields,
        });
        visit::visit_item_struct(self, node);
    }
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
                    if let syn::GenericArgument::Type(inner) = arg {
                        out.push(inner);
                    }
                }
            }
        }
    }
    out
}

fn is_geo_type(ty: &Type, geo: &HashSet<String>) -> bool {
    match ty {
        Type::Path(_) => {
            let Some(name) = type_last(ty) else {
                return false;
            };
            if geo.contains(&name) || name == "f64" {
                return true;
            }
            if name.starts_with("Point")
                || name.starts_with("Vector")
                || name.starts_with("Matrix")
                || name.contains("BSpline")
                || name.contains("Nurbs")
                || name.contains("NURBS")
                || matches!(
                    name.as_str(),
                    "RationalNet" | "CurveNet" | "SegmentNet" | "Point3" | "Vector3" | "P3" | "P2"
                )
            {
                return true;
            }
            let args = generic_types(ty);
            match name.as_str() {
                "Option" | "Vec" | "Box" | "Rc" | "Arc" | "Cow" | "Result" | "ClaimVerdict"
                | "VecDeque" | "HashSet" | "BTreeSet" => {
                    args.first().is_some_and(|inner| is_geo_type(inner, geo))
                }
                _ => args.iter().any(|inner| is_geo_type(inner, geo)),
            }
        }
        Type::Array(array) => is_geo_type(&array.elem, geo),
        Type::Slice(slice) => is_geo_type(&slice.elem, geo),
        Type::Reference(reference) => is_geo_type(&reference.elem, geo),
        Type::Paren(paren) => is_geo_type(&paren.elem, geo),
        Type::Group(group) => is_geo_type(&group.elem, geo),
        Type::Tuple(tuple) => tuple.elems.iter().any(|inner| is_geo_type(inner, geo)),
        Type::Ptr(pointer) => is_geo_type(&pointer.elem, geo),
        _ => false,
    }
}

fn name_is_identity(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == "id" || lower.ends_with("_id") || lower.starts_with("id_") {
        return true;
    }
    for token in lower.split('_') {
        if matches!(token, "id" | "ids" | "key" | "digest" | "identity") {
            return true;
        }
    }
    lower.contains("identity") || lower.contains("digest")
}

fn contains_u64(ty: &Type) -> bool {
    if type_last(ty).as_deref() == Some("u64") {
        return true;
    }
    generic_types(ty).iter().any(|inner| contains_u64(inner))
        || match ty {
            Type::Array(array) => contains_u64(&array.elem),
            Type::Slice(slice) => contains_u64(&slice.elem),
            Type::Reference(reference) => contains_u64(&reference.elem),
            Type::Paren(paren) => contains_u64(&paren.elem),
            Type::Group(group) => contains_u64(&group.elem),
            Type::Tuple(tuple) => tuple.elems.iter().any(contains_u64),
            _ => false,
        }
}

fn field_is_geo(name: &str, ty: &Type, geo: &HashSet<String>) -> bool {
    if is_geo_type(ty, geo) {
        return true;
    }
    contains_u64(ty) && name_is_identity(name)
}

fn compute_geo(structs: &[StructInfo]) -> HashSet<String> {
    let mut geo = HashSet::new();
    loop {
        let mut changed = false;
        for info in structs {
            if geo.contains(&info.name) {
                continue;
            }
            let hit = info
                .fields
                .iter()
                .any(|(name, ty)| field_is_geo(name, ty, &geo));
            if hit {
                geo.insert(info.name.clone());
                changed = true;
            }
        }
        if !changed {
            return geo;
        }
    }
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

struct ItemCollector<'a> {
    rel: &'a str,
    geo: &'a HashSet<String>,
    out: &'a mut Vec<Item>,
    impl_types: Vec<String>,
    trait_types: Vec<String>,
    modules: Vec<String>,
}

impl ItemCollector<'_> {
    fn push_fn(&mut self, name: &str, output: &syn::ReturnType, attrs: &[Attribute], line: usize) {
        if matches!(output, syn::ReturnType::Default) {
            return;
        }
        let ty = match output {
            syn::ReturnType::Type(_, ty) => (**ty).clone(),
            syn::ReturnType::Default => return,
        };
        let prefix = self
            .impl_types
            .last()
            .or_else(|| self.trait_types.last())
            .cloned();
        let modules = module_prefix(&self.modules);
        let key = match &prefix {
            Some(owner) => rel_key(self.rel, &format!("{modules}{owner}::{name}()")),
            None => rel_key(self.rel, &format!("{modules}{name}()")),
        };
        self.out.push(Item {
            key,
            kind: ItemKind::Function,
            ty: ty.to_token_stream().to_string(),
            geometric: is_geo_type(&ty, self.geo),
            inline_rep: extract_rep(&doc_text(attrs)),
            line,
        });
    }
}

impl Visit<'_> for ItemCollector<'_> {
    fn visit_item_mod(&mut self, node: &syn::ItemMod) {
        self.modules.push(node.ident.to_string());
        visit::visit_item_mod(self, node);
        self.modules.pop();
    }

    fn visit_item_struct(&mut self, node: &syn::ItemStruct) {
        let name = node.ident.to_string();
        match &node.fields {
            Fields::Named(named) => {
                for field in &named.named {
                    if let Some(ident) = &field.ident {
                        let field_name = ident.to_string();
                        let prefix = module_prefix(&self.modules);
                        let key = rel_key(self.rel, &format!("{prefix}{name}::{field_name}"));
                        self.out.push(Item {
                            key,
                            kind: ItemKind::Field,
                            ty: field.ty.to_token_stream().to_string(),
                            geometric: field_is_geo(&field_name, &field.ty, self.geo),
                            inline_rep: extract_rep(&doc_text(&field.attrs)),
                            line: field.span().start().line,
                        });
                    }
                }
            }
            Fields::Unnamed(unnamed) => {
                for (index, field) in unnamed.unnamed.iter().enumerate() {
                    let field_name = index.to_string();
                    let prefix = module_prefix(&self.modules);
                    let key = rel_key(self.rel, &format!("{prefix}{name}::{field_name}"));
                    self.out.push(Item {
                        key,
                        kind: ItemKind::Field,
                        ty: field.ty.to_token_stream().to_string(),
                        geometric: field_is_geo(&field_name, &field.ty, self.geo),
                        inline_rep: extract_rep(&doc_text(&field.attrs)),
                        line: field.span().start().line,
                    });
                }
            }
            Fields::Unit => {}
        }
    }

    fn visit_item_fn(&mut self, node: &syn::ItemFn) {
        self.push_fn(
            &node.sig.ident.to_string(),
            &node.sig.output,
            &node.attrs,
            node.sig.ident.span().start().line,
        );
    }

    fn visit_item_impl(&mut self, node: &syn::ItemImpl) {
        let owner = type_last(&node.self_ty);
        if let Some(owner) = owner {
            self.impl_types.push(owner);
            for item in &node.items {
                if let ImplItem::Fn(func) = item {
                    self.push_fn(
                        &func.sig.ident.to_string(),
                        &func.sig.output,
                        &func.attrs,
                        func.sig.ident.span().start().line,
                    );
                }
            }
            self.impl_types.pop();
        }
    }

    fn visit_item_trait(&mut self, node: &syn::ItemTrait) {
        let owner = node.ident.to_string();
        self.trait_types.push(owner);
        for item in &node.items {
            if let TraitItem::Fn(func) = item {
                self.push_fn(
                    &func.sig.ident.to_string(),
                    &func.sig.output,
                    &func.attrs,
                    func.sig.ident.span().start().line,
                );
            }
        }
        self.trait_types.pop();
    }
}

fn analyze(parsed: &[Parsed]) -> Analysis {
    let mut structs = Vec::new();
    for file in parsed {
        let mut collector = StructCollector {
            rel: &file.rel,
            out: &mut structs,
            modules: Vec::new(),
        };
        collector.visit_file(&file.file);
    }
    let geo = compute_geo(&structs);
    let mut items = Vec::new();
    for file in parsed {
        let mut collector = ItemCollector {
            rel: &file.rel,
            geo: &geo,
            out: &mut items,
            impl_types: Vec::new(),
            trait_types: Vec::new(),
            modules: Vec::new(),
        };
        collector.visit_file(&file.file);
    }
    Analysis { structs, items }
}

#[derive(Debug, Clone)]
struct RepTag {
    none: bool,
    entity: Option<String>,
    form: Option<String>,
    role: Option<String>,
    from: Option<String>,
}

fn parse_rep(text: &str) -> Result<RepTag, String> {
    let start = text
        .find("@rep(")
        .ok_or_else(|| "missing @rep(".to_string())?;
    let rest = &text[start + 5..];
    let end = rest
        .find(')')
        .ok_or_else(|| "unterminated @rep(".to_string())?;
    let body = rest[..end].trim();
    if let Some(after) = body.strip_prefix("none") {
        let after = after.trim_start();
        let _reason = after
            .strip_prefix(',')
            .map(str::trim)
            .map(|text| text.trim_matches('"').to_string())
            .unwrap_or_default();
        return Ok(RepTag {
            none: true,
            entity: None,
            form: None,
            role: None,
            from: None,
        });
    }
    let mut tag = RepTag {
        none: false,
        entity: None,
        form: None,
        role: None,
        from: None,
    };
    for field in body.split(',') {
        let Some((name, value)) = field.split_once('=') else {
            return Err(format!("tag field has no '=': {field:?}"));
        };
        let value = value.trim().trim_matches('"').to_string();
        match name.trim() {
            "entity" => tag.entity = Some(value),
            "form" => tag.form = Some(value),
            "role" => tag.role = Some(value),
            "from" => tag.from = Some(value),
            other => return Err(format!("unknown tag field {other:?}")),
        }
    }
    if !ENTITIES.contains(&tag.entity.as_deref().unwrap_or("")) {
        return Err(format!("unknown entity {:?}", tag.entity));
    }
    if tag.form.as_deref().unwrap_or("").is_empty() {
        return Err("missing form".to_string());
    }
    if !matches!(tag.role.as_deref(), Some("authoritative" | "derived")) {
        return Err(format!("bad role {:?}", tag.role));
    }
    if tag.role.as_deref() == Some("derived") && tag.from.is_none() {
        return Err("derived tag without from".to_string());
    }
    Ok(tag)
}

#[derive(Default)]
struct TagTables {
    tags: HashMap<String, String>,
    failopen: HashMap<(String, u32), String>,
}

fn parse_toml_sections(text: &str) -> Vec<(String, HashMap<String, String>)> {
    let mut sections = Vec::new();
    let mut current: Option<(String, HashMap<String, String>)> = None;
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
                sections.push(section);
            }
            current = Some((name.trim().to_string(), HashMap::new()));
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Some((_, map)) = current.as_mut() else {
            continue;
        };
        let value = value.trim();
        let value = if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
            value[1..value.len() - 1]
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else {
            value.to_string()
        };
        map.insert(name.trim().to_string(), value);
    }
    if let Some(section) = current {
        sections.push(section);
    }
    sections
}

fn load_tags(root: &Path) -> Result<TagTables, String> {
    let mut tables = TagTables::default();
    let tags_path = root.join("loop/registry/tags.toml");
    if tags_path.exists() {
        let text = fs::read_to_string(&tags_path)
            .map_err(|e| format!("cannot read {}: {e}", tags_path.display()))?;
        for (name, map) in parse_toml_sections(&text) {
            if name != "tag" {
                continue;
            }
            let item = map.get("item").cloned().unwrap_or_default();
            let rep = map.get("rep").cloned().unwrap_or_default();
            if item.is_empty() {
                return Err("tags.toml has a tag without item".to_string());
            }
            tables.tags.insert(item, rep);
        }
    }
    let failopen_path = root.join("loop/registry/failopen.toml");
    if failopen_path.exists() {
        let text = fs::read_to_string(&failopen_path)
            .map_err(|e| format!("cannot read {}: {e}", failopen_path.display()))?;
        for (name, map) in parse_toml_sections(&text) {
            if name != "failopen" {
                continue;
            }
            let file = map.get("file").cloned().unwrap_or_default();
            let line = map
                .get("line")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0);
            let reason = map.get("reason").cloned().unwrap_or_default();
            tables.failopen.insert((file, line), reason);
        }
    }
    Ok(tables)
}

fn read_count(path: &Path) -> Result<usize, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    text.trim()
        .parse::<usize>()
        .map_err(|e| format!("bad count in {}: {e}", path.display()))
}

fn untagged_geometric(analysis: &Analysis, tags: &HashMap<String, String>) -> Vec<String> {
    let mut errors = Vec::new();
    for item in &analysis.items {
        if !item.geometric {
            continue;
        }
        match (&item.inline_rep, tags.get(&item.key)) {
            (Some(_), Some(_)) => errors.push(format!(
                "item {} is tagged both inline and in the sidecar",
                item.key
            )),
            (None, None) => errors.push(format!("untagged geometric item {}", item.key)),
            _ => {}
        }
    }
    errors
}

fn dangling_sidecar(analysis: &Analysis, tags: &HashMap<String, String>) -> Vec<String> {
    let known: HashSet<&str> = analysis
        .items
        .iter()
        .map(|item| item.key.as_str())
        .collect();
    tags.keys()
        .filter(|key| !known.contains(key.as_str()))
        .map(|key| format!("sidecar entry names a missing item: {key}"))
        .collect()
}

fn all_tags(analysis: &Analysis, tags: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in &analysis.items {
        if let Some(rep) = &item.inline_rep {
            out.push((item.key.clone(), rep.clone()));
        } else if let Some(rep) = tags.get(&item.key) {
            out.push((item.key.clone(), rep.clone()));
        }
    }
    for (key, rep) in tags {
        if !analysis.items.iter().any(|item| &item.key == key) {
            out.push((key.clone(), rep.clone()));
        }
    }
    out
}

fn check_tags(
    analysis: &Analysis,
    tags: &HashMap<String, String>,
) -> (Vec<String>, BTreeMap<String, BTreeSet<String>>, usize) {
    let mut errors = untagged_geometric(analysis, tags);
    errors.extend(dangling_sidecar(analysis, tags));
    let raw = all_tags(analysis, tags);
    let mut parsed = Vec::new();
    let mut forms: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut optouts = 0usize;
    for (key, rep) in raw {
        match parse_rep(&rep) {
            Ok(tag) => {
                if tag.none {
                    optouts += 1;
                } else if let (Some(entity), Some(form)) = (&tag.entity, &tag.form) {
                    forms
                        .entry(entity.clone())
                        .or_default()
                        .insert(form.clone());
                }
                parsed.push((key, tag));
            }
            Err(error) => errors.push(format!("bad tag on {key}: {error}")),
        }
    }
    for (key, tag) in &parsed {
        let Some(from) = &tag.from else {
            continue;
        };
        let Some((entity, form)) = from.split_once('.') else {
            errors.push(format!("tag on {key} has malformed from {from:?}"));
            continue;
        };
        if !forms.get(entity).is_some_and(|set| set.contains(form)) {
            errors.push(format!(
                "tag on {key} has from {from:?}, which names no registered (entity, form)"
            ));
        }
    }
    (errors, forms, optouts)
}

fn expr_text(expr: &Expr) -> String {
    expr.to_token_stream().to_string()
}

fn receiver_risky(expr: &Expr) -> bool {
    let text = expr_text(expr).to_ascii_lowercase();
    [
        "provenance",
        "identity",
        "segment",
        "kind",
        "grade",
        "role",
        "form",
        "class",
        "source",
        "side",
        "sign",
        "seed",
        "label",
        "lookup",
        "vertex",
    ]
    .iter()
    .any(|token| text.contains(token))
}

fn is_enum_variant(expr: &Expr) -> bool {
    match expr {
        Expr::Path(path) => {
            if path.path.segments.len() > 1 {
                return true;
            }
            path.path.segments.last().is_some_and(|segment| {
                let name = segment.ident.to_string();
                name.chars().next().is_some_and(char::is_uppercase)
                    && !matches!(name.as_str(), "None" | "Some" | "True" | "False")
            })
        }
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct Flag {
    file: String,
    line: u32,
    pattern: &'static str,
}

struct FailOpenVisitor<'a> {
    file: &'a str,
    flags: &'a mut Vec<Flag>,
}

impl FailOpenVisitor<'_> {
    fn mark(&mut self, span: proc_macro2::Span, pattern: &'static str) {
        self.flags.push(Flag {
            file: self.file.to_string(),
            line: span.start().line as u32,
            pattern,
        });
    }
}

impl Visit<'_> for FailOpenVisitor<'_> {
    fn visit_expr_method_call(&mut self, node: &syn::ExprMethodCall) {
        let name = node.method.to_string();
        if matches!(
            name.as_str(),
            "unwrap_or" | "unwrap_or_else" | "unwrap_or_default"
        ) {
            let semantic = node.args.first().is_some_and(|arg| match arg {
                Expr::Lit(lit) => matches!(lit.lit, Lit::Bool(_)),
                other => is_enum_variant(other),
            });
            if semantic && receiver_risky(&node.receiver) {
                self.mark(node.method.span(), "semantic_default");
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
                let identity = [
                    "find", "get", "index", "vertex", "id", "dcel", "lookup", "first", "position",
                ]
                .iter()
                .any(|token| text.contains(token));
                if lost && identity {
                    self.mark(node.span(), "silent_loss");
                }
            }
        }
        visit::visit_local(self, node);
    }

    fn visit_expr_if(&mut self, node: &syn::ExprIf) {
        if node.else_branch.is_none() {
            if let Expr::Let(binding) = &*node.cond {
                if matches!(&*binding.pat, Pat::TupleStruct(_)) {
                    let text = expr_text(&binding.expr).to_ascii_lowercase();
                    let body = node
                        .then_branch
                        .to_token_stream()
                        .to_string()
                        .to_ascii_lowercase();
                    let identity = ["find", "get", "index", "vertex", "id", "dcel", "lookup"]
                        .iter()
                        .any(|token| text.contains(token));
                    if identity && (body.contains("insert") || body.contains("push")) {
                        self.mark(node.span(), "silent_loss");
                    }
                }
            }
        }
        visit::visit_expr_if(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &syn::TraitItemFn) {
        if let Some(default) = &node.default {
            let empty = match default.stmts.last() {
                Some(syn::Stmt::Expr(expr, _)) => match expr {
                    Expr::Path(path) => path
                        .path
                        .segments
                        .last()
                        .is_some_and(|segment| segment.ident == "None"),
                    Expr::Call(call) => {
                        let text = expr_text(&Expr::Call(call.clone()));
                        text.contains("Vec :: new")
                            || text.contains("BTreeMap :: new")
                            || text.contains("HashMap :: new")
                            || text.contains("Default :: default")
                            || text.contains("VecDeque :: new")
                    }
                    Expr::Array(array) => array.elems.is_empty(),
                    _ => false,
                },
                _ => false,
            };
            if empty {
                self.mark(node.sig.ident.span(), "defaulted_empty");
            }
        }
        visit::visit_trait_item_fn(self, node);
    }
}

fn text_flags(file: &str, source: &str) -> Vec<Flag> {
    let mut flags = Vec::new();
    let normalized: String = source.chars().filter(|c| !c.is_whitespace()).collect();
    if normalized.contains("as_ptr()asusize")
        || normalized.contains("as*const_*asusize")
        || normalized.contains("as*const_asusize")
        || (normalized.contains("addr_of!")
            && (normalized.contains("asusize") || normalized.contains("asu64")))
    {
        for (index, line) in source.lines().enumerate() {
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.contains("as_ptr()asusize")
                || compact.contains("as*const_*asusize")
                || compact.contains("as*const_asusize")
                || (compact.contains("addr_of!")
                    && (compact.contains("asusize") || compact.contains("asu64")))
            {
                flags.push(Flag {
                    file: file.to_string(),
                    line: index as u32 + 1,
                    pattern: "address_key",
                });
            }
        }
    }
    let names = ["relation", "verdict", "conflicts", "cause"];
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        for name in names {
            let mut search = line;
            while let Some(at) = search.find(name) {
                let after = &search[at + name.len()..];
                let after = after.trim_start();
                let Some(rest) = after.strip_prefix(['=', ':']) else {
                    search = &search[at + name.len()..];
                    continue;
                };
                let rest = rest.trim_start();
                if rest.starts_with('"')
                    || rest.starts_with(|c: char| c.is_ascii_digit())
                    || rest.starts_with('-')
                    || rest.starts_with("true")
                    || rest.starts_with("false")
                {
                    flags.push(Flag {
                        file: file.to_string(),
                        line: index as u32 + 1,
                        pattern: "literal_verdict",
                    });
                    break;
                }
                search = &search[at + name.len()..];
            }
        }
    }
    flags
}

fn failopen_flags(parsed: &[Parsed]) -> Vec<Flag> {
    let mut flags = Vec::new();
    for file in parsed {
        let mut visitor = FailOpenVisitor {
            file: &file.rel,
            flags: &mut flags,
        };
        visitor.visit_file(&file.file);
        flags.extend(text_flags(&file.rel, &file.source));
    }
    let mut seen = HashSet::new();
    flags.retain(|flag| seen.insert((flag.file.clone(), flag.line, flag.pattern)));
    flags
}

fn check_failopen(
    parsed: &[Parsed],
    sidecar: &HashMap<(String, u32), String>,
    ceiling: usize,
) -> (Vec<String>, usize) {
    let mut errors = Vec::new();
    let flags = failopen_flags(parsed);
    let mut tagged = 0usize;
    for flag in &flags {
        let inline = parsed
            .iter()
            .find(|file| file.rel == flag.file)
            .map(|file| {
                file.source
                    .lines()
                    .nth(flag.line as usize - 1)
                    .unwrap_or("")
                    .contains("@failopen(")
            })
            .unwrap_or(false);
        if inline || sidecar.contains_key(&(flag.file.clone(), flag.line)) {
            tagged += 1;
        } else {
            errors.push(format!(
                "untagged fail-open site {}:{} ({})",
                flag.file, flag.line, flag.pattern
            ));
        }
    }
    if tagged > ceiling {
        errors.push(format!(
            "fail-open ratchet exceeded: {tagged} tagged sites > ceiling {ceiling}"
        ));
    }
    (errors, tagged)
}

#[derive(Clone)]
struct Contract {
    entity: String,
    a: String,
    b: String,
    relation: String,
    bound: Option<String>,
    grade: Option<String>,
    function: Option<String>,
    reason: Option<String>,
}

fn load_contracts(root: &Path) -> Result<Vec<Contract>, String> {
    let path = root.join("loop/registry/contracts.toml");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (name, map) in parse_toml_sections(&text) {
        if name != "contract" {
            continue;
        }
        out.push(Contract {
            entity: map.get("entity").cloned().unwrap_or_default(),
            a: map.get("a").cloned().unwrap_or_default(),
            b: map.get("b").cloned().unwrap_or_default(),
            relation: map.get("relation").cloned().unwrap_or_default(),
            bound: map.get("bound").cloned(),
            grade: map.get("grade").cloned(),
            function: map.get("function").cloned(),
            reason: map.get("reason").cloned(),
        });
    }
    Ok(out)
}

fn check_contracts(
    forms: &BTreeMap<String, BTreeSet<String>>,
    contracts: &[Contract],
) -> Vec<String> {
    let mut errors = Vec::new();
    for contract in contracts {
        let registered = forms
            .get(&contract.entity)
            .is_some_and(|set| set.contains(&contract.a) && set.contains(&contract.b));
        if !registered {
            errors.push(format!(
                "contract names missing form(s): {}.{} / {}",
                contract.entity, contract.a, contract.b
            ));
        }
        match contract.relation.as_str() {
            "identical" | "not_comparable" => {}
            "bounded" => {
                if contract.bound.is_none() || contract.grade.is_none() {
                    errors.push(format!(
                        "bounded contract {}.{}/{} lacks bound or grade",
                        contract.entity, contract.a, contract.b
                    ));
                }
            }
            "derived" => {
                if contract.function.is_none() {
                    errors.push(format!(
                        "derived contract {}.{}/{} lacks function",
                        contract.entity, contract.a, contract.b
                    ));
                }
            }
            other => errors.push(format!(
                "contract {}.{}/{} has unknown relation {other:?}",
                contract.entity, contract.a, contract.b
            )),
        }
    }
    errors
}

fn check_bundle(
    parsed: &[Parsed],
    analysis: &Analysis,
    tags: &HashMap<String, String>,
    failopen_sidecar: &HashMap<(String, u32), String>,
    optout_ceiling: usize,
    failopen_ceiling: usize,
    contracts: &[Contract],
    check_contract_list: bool,
) -> Vec<String> {
    let (mut errors, forms, optouts) = check_tags(analysis, tags);
    if optouts > optout_ceiling {
        errors.push(format!(
            "opt-out ratchet exceeded: {optouts} @rep(none) tags > ceiling {optout_ceiling}"
        ));
    }
    let (fail_errors, _) = check_failopen(parsed, failopen_sidecar, failopen_ceiling);
    errors.extend(fail_errors);
    if check_contract_list {
        errors.extend(check_contracts(&forms, contracts));
    }
    errors
}

fn default_tag(item: &Item) -> String {
    let key = item.key.to_ascii_lowercase();
    let entity = if key.contains("rationalnet")
        || key.contains("::net")
        || key.contains("knot")
        || key.contains("weight")
        || key.contains("loop_uv")
    {
        "F"
    } else if key.contains("side_on_face") {
        "E"
    } else if key.contains("chord") {
        "E"
    } else if key.contains("vertices") || key.contains("vertex") || key.contains("points") {
        "V"
    } else if key.contains("seed") {
        "Seed"
    } else if key.contains("arc") {
        "Arc"
    } else if key.contains("dcelv") || key.contains("dcel_vertex") {
        "DcelV"
    } else if key.contains("dcele") || key.contains("dcel_edge") {
        "DcelE"
    } else if key.contains("fragment") {
        "Fragment"
    } else if key.contains("leaf") {
        "Leaf"
    } else if key.contains("contact") {
        "Contact"
    } else {
        "Other"
    };
    let form = if key.contains("side_on_face") {
        "side_on_face"
    } else if key.contains("chord") {
        "chord"
    } else if key.contains("rationalnet") || key.contains("knot") || key.contains("weight") {
        "net"
    } else if key.contains("loop_uv") {
        "trim"
    } else if key.contains("vertices") || key.contains("vertex") || key.contains("points") {
        "stored"
    } else if item.kind == ItemKind::Field {
        "stored"
    } else if name_is_identity(&item.key) {
        "identity"
    } else {
        "value"
    };
    format!("@rep(entity={entity}, form={form}, role=authoritative)")
}

fn emit(
    analysis: &Analysis,
    tags: &HashMap<String, String>,
    failopen_sidecar: &HashMap<(String, u32), String>,
    contracts: &[Contract],
) -> Result<String, String> {
    let (_, forms, optouts) = check_tags(analysis, tags);
    let mut structs = Vec::new();
    let by_key: HashMap<&str, &Item> = analysis
        .items
        .iter()
        .map(|item| (item.key.as_str(), item))
        .collect();
    for info in &analysis.structs {
        let mut fields = Vec::new();
        for (name, _) in &info.fields {
            let key = rel_key_from_key(&info.key, name);
            if let Some(item) = by_key.get(key.as_str()) {
                fields.push(serde_json::json!({
                    "name": name,
                    "path": item.key,
                    "type": item.ty,
                    "geometric": item.geometric,
                    "tag": item.inline_rep.clone().or_else(|| tags.get(&item.key).cloned()),
                }));
            }
        }
        structs.push(serde_json::json!({
            "path": info.key,
            "name": info.name,
            "fields": fields,
        }));
    }
    let functions: Vec<serde_json::Value> = analysis
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::Function)
        .map(|item| {
            serde_json::json!({
                "path": item.key,
                "type": item.ty,
                "geometric": item.geometric,
                "tag": item.inline_rep.clone().or_else(|| tags.get(&item.key).cloned()),
            })
        })
        .collect();
    let entities: BTreeMap<String, BTreeMap<String, Vec<String>>> = forms
        .iter()
        .map(|(entity, set)| {
            let mut by_form: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for form in set {
                let sites = all_tags(analysis, tags)
                    .into_iter()
                    .filter_map(|(key, rep)| {
                        parse_rep(&rep)
                            .ok()
                            .filter(|tag| {
                                tag.entity.as_deref() == Some(entity.as_str())
                                    && tag.form.as_deref() == Some(form.as_str())
                            })
                            .map(|_| key)
                    })
                    .collect();
                by_form.insert(form.clone(), sites);
            }
            (entity.clone(), by_form)
        })
        .collect();
    let contract_json: Vec<serde_json::Value> = contracts
        .iter()
        .map(|contract| {
            serde_json::json!({
                "entity": contract.entity,
                "a": contract.a,
                "b": contract.b,
                "relation": contract.relation,
                "bound": contract.bound,
                "grade": contract.grade,
                "function": contract.function,
                "reason": contract.reason,
            })
        })
        .collect();
    let mut failopen_keys: Vec<_> = failopen_sidecar.keys().cloned().collect();
    failopen_keys.sort();
    let document = serde_json::json!({
        "tool": "repscan",
        "files": FILES,
        "structs": structs,
        "functions": functions,
        "entities": entities,
        "contracts": contract_json,
        "optouts": optouts,
        "failopen": failopen_keys.iter().map(|(file, line)| serde_json::json!({
            "file": file,
            "line": line,
        })).collect::<Vec<_>>(),
    });
    serde_json::to_string_pretty(&document)
        .map(|text| text + "\n")
        .map_err(|e| format!("cannot serialize registry: {e}"))
}

fn rel_key_from_key(struct_key: &str, field: &str) -> String {
    format!("{struct_key}::{field}")
}

fn main() {
    if let Err(error) = run() {
        eprintln!("repscan: {error}");
        std::process::exit(2);
    }
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root();
    let profile_arg = arg_value(&args, "--profile");
    if args.is_empty() || args[0] == "--help" {
        println!(
            "repscan --check [--rule R2-x] [--profile PATH] | --emit PATH | --emit-dataflow [PATH] | --emit-boolean-census [PATH] | --write-counts | --counts | --recovered | --rule R2-x --scan FILE | --suggest-tags | --suggest-failopen | --list-geometric | --control NAME"
        );
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--scan") {
        let rule = arg_value(&args, "--rule").ok_or("--scan needs --rule")?;
        let rel = arg_value(&args, "--scan").ok_or("--scan needs a file")?;
        let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
        let findings = dataflow::scan_one(&root, &profile, &rule, &rel)?;
        print!("{}", dataflow::render_findings(&findings));
        if findings.is_empty() {
            return Ok(());
        }
        std::process::exit(1);
    }
    match args[0].as_str() {
        "--check" => {
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            if let Some(rule) = arg_value(&args, "--rule") {
                let errors = dataflow::check_rule(&root, &profile, &rule)?;
                if errors.is_empty() {
                    println!("repscan: {rule} ratchet holds");
                    Ok(())
                } else {
                    for error in &errors {
                        println!("repscan: FAIL {error}");
                    }
                    std::process::exit(1);
                }
            } else {
                let parsed = load(&root)?;
                let analysis = analyze(&parsed);
                let tags = load_tags(&root)?;
                let contracts = load_contracts(&root)?;
                let optout_ceiling = read_count(&root.join("loop/registry/optouts.count"))?;
                let failopen_ceiling = read_count(&root.join("loop/registry/failopen.count"))?;
                let mut errors = check_bundle(
                    &parsed,
                    &analysis,
                    &tags.tags,
                    &tags.failopen,
                    optout_ceiling,
                    failopen_ceiling,
                    &contracts,
                    true,
                );
                errors.extend(dataflow::check_all(&root, &profile)?);
                if errors.is_empty() {
                    println!(
                        "repscan: {} items, {} geometric, all tagged; contracts and ratchets hold",
                        analysis.items.len(),
                        analysis.items.iter().filter(|item| item.geometric).count()
                    );
                    Ok(())
                } else {
                    for error in &errors {
                        println!("repscan: FAIL {error}");
                    }
                    std::process::exit(1);
                }
            }
        }
        "--emit-dataflow" => {
            let path = args.get(1).map(String::as_str);
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            dataflow::emit_dataflow(&root, &profile, path)?;
            Ok(())
        }
        "--emit-boolean-census" => {
            let path = args.get(1).map(String::as_str);
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            dataflow::emit_boolean_census(&root, &profile, path)?;
            Ok(())
        }
        "--write-counts" => {
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            dataflow::write_counts(&root, &profile)?;
            dataflow::read_recovered(&root, &profile)?;
            Ok(())
        }
        "--counts" => {
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            print!("{}", dataflow::render_counts(&root, &profile)?);
            Ok(())
        }
        "--allows" => {
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            print!("{}", dataflow::render_allows(&root, &profile)?);
            Ok(())
        }
        "--recovered" => {
            let profile = dataflow::load_profile(&root, profile_arg.as_deref())?;
            print!("{}", dataflow::read_recovered(&root, &profile)?);
            Ok(())
        }
        "--emit" => {
            let path = args.get(1).ok_or("--emit needs a path")?;
            let parsed = load(&root)?;
            let analysis = analyze(&parsed);
            let tags = load_tags(&root)?;
            let contracts = load_contracts(&root)?;
            let text = emit(&analysis, &tags.tags, &tags.failopen, &contracts)?;
            let path = root.join(path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            Ok(())
        }
        "--list-geometric" => {
            let parsed = load(&root)?;
            let analysis = analyze(&parsed);
            let tags = load_tags(&root)?;
            for item in &analysis.items {
                if item.geometric {
                    let tagged = item
                        .inline_rep
                        .clone()
                        .or_else(|| tags.tags.get(&item.key).cloned());
                    println!(
                        "{}:{} {} {} tagged={}",
                        item.key,
                        item.line,
                        if item.kind == ItemKind::Field {
                            "field"
                        } else {
                            "fn"
                        },
                        item.ty,
                        tagged.is_some()
                    );
                }
            }
            Ok(())
        }
        "--suggest-tags" => {
            let parsed = load(&root)?;
            let analysis = analyze(&parsed);
            let tags = load_tags(&root)?;
            for item in &analysis.items {
                if !item.geometric {
                    continue;
                }
                if item.inline_rep.is_none() && !tags.tags.contains_key(&item.key) {
                    println!("[[tag]]");
                    println!("item = \"{}\"", item.key);
                    println!("rep = \"{}\"", default_tag(item));
                    println!();
                }
            }
            Ok(())
        }
        "--suggest-failopen" => {
            let parsed = load(&root)?;
            let tags = load_tags(&root)?;
            for flag in failopen_flags(&parsed) {
                if tags.failopen.contains_key(&(flag.file.clone(), flag.line)) {
                    continue;
                }
                println!("[[failopen]]");
                println!("file = \"{}\"", flag.file);
                println!("line = {}", flag.line);
                println!("reason = \"{}\"", flag.pattern);
                println!();
            }
            Ok(())
        }
        "--control" => {
            let name = args.get(1).ok_or("--control needs a name")?;
            let (source, tags, optouts, failopen) = control_bundle(name)?;
            let parsed = load_one("control.rs", &source)?;
            let analysis = analyze(&parsed);
            let errors = check_bundle(
                &parsed,
                &analysis,
                &tags,
                &failopen,
                optouts,
                usize::MAX,
                &[],
                false,
            );
            if errors.is_empty() {
                println!("repscan: control {name} was NOT detected");
                std::process::exit(1);
            } else {
                for error in &errors {
                    println!("repscan: control {name} detected: {error}");
                }
                Ok(())
            }
        }
        other => Err(format!("unknown argument {other:?}")),
    }
}

fn control_bundle(
    name: &str,
) -> Result<
    (
        String,
        HashMap<String, String>,
        usize,
        HashMap<(String, u32), String>,
    ),
    String,
> {
    let mut tags = HashMap::new();
    let mut failopen = HashMap::new();
    let source = match name {
        "tagless" => "pub struct S { pub x: f64 }\n".to_string(),
        "bad-tag" => {
            tags.insert("control.rs::S::x".to_string(), "@rep(nope)".to_string());
            "pub struct S { pub x: f64 }\n".to_string()
        }
        "dangling-from" => {
            tags.insert(
                "control.rs::S::x".to_string(),
                "@rep(entity=V, form=stored, role=derived, from=E.chord)".to_string(),
            );
            "pub struct S { pub x: f64 }\n".to_string()
        }
        "address-key" => {
            "pub fn key(x: &u8) -> usize { let k = std::ptr::addr_of!(*x) as usize; k }\n"
                .to_string()
        }
        "ratchet" => {
            tags.insert(
                "control.rs::S::x".to_string(),
                "@rep(none, \"control\")".to_string(),
            );
            "pub struct S { pub x: bool }\n".to_string()
        }
        "failopen-default" => {
            "pub fn f(provenance: Option<bool>) -> bool { provenance.unwrap_or(false) }\n"
                .to_string()
        }
        "failopen-loss" => {
            "pub fn f(lookup: &[u32]) -> u32 { let mut r = 0; for x in lookup { let Some(id) = lookup.first() else { continue; }; r = *id; } r }\n".to_string()
        }
        "failopen-trait" => {
            "pub trait T { fn seeds(&self) -> Vec<u32> { Vec::new() } }\n".to_string()
        }
        "failopen-verdict" => {
            "pub struct S { pub relation: &'static str }\npub fn f() -> S { S { relation: \"same\" } }\n".to_string()
        }
        other => return Err(format!("unknown control {other:?}")),
    };
    let optouts = if name == "ratchet" { 0 } else { usize::MAX };
    let _ = &mut failopen;
    Ok((source, tags, optouts, failopen))
}
