//! Conservative intent routing. Only explicit paths and identifiers can
//! trigger structural operations. No code execution, writes or Git commands.
use crate::{code, find, scope};
use std::{collections::BTreeSet, path::Path};
#[derive(Debug, PartialEq, Eq)]
pub enum Intent {
    Impact(Vec<String>),
    Audit(Option<String>),
    Symbols(Vec<String>),
    Files(Vec<String>),
}
fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '\u{60}' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';'
            )
    })
    .map(|s| s.trim_end_matches(['.', '?', ':', '!']))
    .filter(|s| !s.is_empty())
}
fn path_tokens(text: &str) -> Result<Vec<String>, String> {
    let mut paths = BTreeSet::new();
    for raw in tokens(text) {
        let raw = raw.replace('\\', "/");
        if raw.contains("://") {
            continue;
        }
        let p = Path::new(&raw);
        if !code::supported(p) && !scope::markdown(p) {
            continue;
        }
        let p = scope::relative(p)?;
        if scope::in_archive(&p) {
            return Err("archive paths are not context targets".into());
        }
        paths.insert(scope::display(&p));
        if paths.len() > 8 {
            return Err("at most 8 explicit paths in one request".into());
        }
    }
    Ok(paths.into_iter().collect())
}
pub fn infer(text: &str) -> Result<Option<Intent>, String> {
    if text.trim().is_empty() || text.chars().count() > 1000 {
        return Err("request must contain 1 to 1000 characters".into());
    }
    let normalized = find::normalize(text);
    let words: BTreeSet<_> = normalized.split_whitespace().collect();
    let has = |terms: &[&str]| terms.iter().any(|s| words.contains(s));
    let docs = has(&[
        "docs",
        "doc",
        "document",
        "documents",
        "documentation",
        "documento",
        "documentos",
        "documentacao",
        "markdown",
    ]);
    let impact = has(&[
        "impact",
        "impacts",
        "impacto",
        "impactos",
        "affected",
        "afeta",
        "afetado",
        "afetada",
        "afetados",
        "afetadas",
        "rename",
        "renamed",
        "renomear",
        "renomeado",
        "renomeada",
        "renomeacao",
        "refactor",
        "refactoring",
        "refatorar",
        "refatoracao",
        "delete",
        "remove",
        "remover",
        "excluir",
        "dependem",
        "depends",
        "depending",
        "referencing",
        "references",
        "referenciam",
        "referencia",
        "referencias",
        "revisados",
        "revisar",
    ]);
    let audit = has(&[
        "audit",
        "audite",
        "auditar",
        "auditoria",
        "orphans",
        "orphan",
        "orfaos",
        "orfa",
        "orfas",
        "orfao",
    ]) || normalized.contains("broken links")
        || normalized.contains("links quebrados");
    let code_intent = has(&[
        "class",
        "classe",
        "classes",
        "function",
        "functions",
        "funcao",
        "funcoes",
        "method",
        "methods",
        "metodo",
        "metodos",
        "definition",
        "definitions",
        "declaracao",
        "declaracoes",
        "declaration",
        "declarations",
        "symbol",
        "symbols",
        "simbolo",
        "simbolos",
        "defined",
        "definida",
        "definido",
        "implementation",
        "implementacao",
    ]);
    if !(docs && impact || audit || code_intent) {
        return Ok(None);
    }
    let paths = path_tokens(text)?;
    if docs && impact && !paths.is_empty() {
        return Ok(Some(Intent::Impact(paths)));
    }
    if audit
        && (docs || normalized.contains("broken links") || normalized.contains("links quebrados"))
    {
        let md: Vec<_> = paths
            .into_iter()
            .filter(|p| scope::markdown(Path::new(p)))
            .collect();
        if md.len() > 1 {
            return Err("specify one audit index".into());
        }
        return Ok(Some(Intent::Audit(md.into_iter().next())));
    }
    if code_intent {
        let source: Vec<_> = paths
            .into_iter()
            .filter(|p| code::supported(Path::new(p)))
            .collect();
        let map = has(&[
            "map",
            "mapa",
            "declaracoes",
            "declarations",
            "classes",
            "funcoes",
            "functions",
            "symbols",
            "simbolos",
            "methods",
            "metodos",
        ]);
        if map && !source.is_empty() {
            return Ok(Some(Intent::Files(source)));
        }
        let mut names = BTreeSet::new();
        let mut after_marker = false;
        for raw in tokens(text) {
            let lower = find::normalize(raw);
            let marker = matches!(
                lower.as_str(),
                "classe"
                    | "class"
                    | "funcao"
                    | "function"
                    | "metodo"
                    | "method"
                    | "symbol"
                    | "simbolo"
            );
            let valid = raw
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
                && raw
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':'))
                && raw.chars().count() >= 2
                && raw.chars().count() <= 160;
            let likely = raw.chars().skip(1).any(char::is_uppercase)
                || raw.contains('_')
                || raw.contains("::");
            if valid
                && !marker
                && !scope::markdown(Path::new(raw))
                && !code::supported(Path::new(raw))
                && (likely || (after_marker && raw.chars().next().is_some_and(char::is_uppercase)))
            {
                names.insert(raw.to_owned());
            }
            after_marker = marker;
            if names.len() > 8 {
                return Err("at most 8 source identifiers".into());
            }
        }
        if !names.is_empty() {
            return Ok(Some(Intent::Symbols(names.into_iter().collect())));
        }
    }
    Ok(None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_only_grounded_intents() {
        assert_eq!(
            infer("Quais documentos sao afetados se eu renomear src/Auth.cs?").unwrap(),
            Some(Intent::Impact(vec!["src/Auth.cs".into()]))
        );
        assert_eq!(
            infer("documents referencing src/Auth.cs explicitly").unwrap(),
            Some(Intent::Impact(vec!["src/Auth.cs".into()]))
        );
        assert_eq!(
            infer("Audite os links quebrados da documentacao.").unwrap(),
            Some(Intent::Audit(None))
        );
        assert_eq!(
            infer("Onde esta definida a classe AuthService?").unwrap(),
            Some(Intent::Symbols(vec!["AuthService".into()]))
        );
        assert_eq!(
            infer("Liste classes e metodos de src/Auth.cs").unwrap(),
            Some(Intent::Files(vec!["src/Auth.cs".into()]))
        );
        assert!(infer("Quais documentos sao afetados por ../outside.cs?").is_err());
        assert_eq!(infer("contrato de sessao").unwrap(), None);
    }
}
