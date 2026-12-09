//! Bounded PT/EN technical query expansion. Alternatives count as one
//! concept, not extra query words. Original evidence is never translated.
use crate::find;
use std::collections::BTreeSet;

const GROUPS: &[&[&str]] = &[
    &[
        "authentication",
        "authenticate",
        "auth",
        "autenticacao",
        "autenticar",
        "login",
    ],
    &["authorization", "autorizacao"],
    &["permission", "permissions", "permissao", "permissoes"],
    &["limit", "limits", "limite", "limites"],
    &[
        "retry",
        "retries",
        "tentativa",
        "tentativas",
        "retentativa",
        "retentativas",
    ],
    &["timeout", "timeouts", "expiracao", "expiracoes"],
    &["session", "sessions", "sessao", "sessoes"],
    &["credential", "credentials", "credencial", "credenciais"],
    &[
        "revocation",
        "revoke",
        "invalidate",
        "invalidation",
        "revogacao",
        "invalidacao",
        "revogar",
        "invalidar",
    ],
    &["emergency", "emergencial", "emergencia"],
    &[
        "compromised",
        "comprometida",
        "comprometido",
        "comprometidas",
        "comprometidos",
    ],
    &["storage", "armazenamento", "armazenar"],
    &["inventory", "stock", "estoque", "inventario"],
    &[
        "shipping",
        "shipment",
        "shipments",
        "envio",
        "envios",
        "expedicao",
    ],
    &["migration", "migrations", "migracao", "migracoes", "migrar"],
    &["payment", "payments", "pagamento", "pagamentos"],
    &["reconciliation", "conciliacao", "reconciliacao"],
    &[
        "asynchronous",
        "async",
        "assincrono",
        "assincrona",
        "assincronos",
        "assincronas",
    ],
    &[
        "synchronous",
        "sync",
        "sincrono",
        "sincrona",
        "sincronos",
        "sincronas",
    ],
    &["queue", "queues", "fila", "filas"],
    &["connection", "connections", "conexao", "conexoes"],
    &["validation", "validate", "validacao", "validar"],
    &["configuration", "config", "configuracao", "configuracoes"],
    &["error", "errors", "erro", "erros"],
    &["event", "events", "evento", "eventos"],
    &["monitoring", "monitoramento", "monitoracao"],
    &["routing", "roteamento", "encaminhamento"],
    &["backup", "backups"],
    &["restore", "restoration", "restauracao", "restaurar"],
    &["deployment", "deploy", "implantacao"],
    &["integration", "integrations", "integracao", "integracoes"],
    &["security", "seguranca"],
    &["audit", "auditing", "auditoria", "auditar"],
    &["logging", "logs", "registro", "registros"],
    &["escalation", "escalonamento"],
    &["night", "nightly", "noturno", "noturna"],
    &["current", "active", "vigente", "atual", "ativo", "ativa"],
    &[
        "history",
        "historical",
        "historic",
        "historico",
        "historica",
        "historicos",
        "historicas",
    ],
    &["user", "users", "usuario", "usuarios"],
    &["identity", "identidade"],
    &["request", "requests", "requisicao", "requisicoes"],
    &["response", "responses", "resposta", "respostas"],
    &["client", "clients", "cliente", "clientes"],
    &["server", "servers", "servidor", "servidores"],
    &["default", "defaults", "padrao", "padroes"],
    &["maximum", "max", "maximo", "maxima"],
    &["minimum", "min", "minimo", "minima"],
    &["duration", "duracao"],
    &["second", "seconds", "segundo", "segundos"],
    &["minute", "minutes", "minuto", "minutos"],
    &["file", "files", "arquivo", "arquivos"],
    &["dependency", "dependencies", "dependencia", "dependencias"],
    &["password", "passwords", "senha", "senhas"],
    &[
        "notification",
        "notifications",
        "notificacao",
        "notificacoes",
    ],
    &["cache", "caching"],
];
const NOISE: &[&str] = &[
    "identificadores",
    "identifiers",
    "contratos",
    "contracts",
    "politicas",
    "policies",
    "informe",
    "diga",
    "mostre",
    "liste",
    "tell",
    "show",
    "give",
    "please",
    "sao",
    "seria",
    "seriam",
    "are",
    "does",
    "how",
    "como",
    "when",
    "where",
    "consta",
    "estabelece",
    "documentacao",
    "documentation",
    "documento",
    "documentos",
    "document",
    "documents",
    "conforme",
    "explain",
    "explique",
    "funciona",
    "compare",
    "comparar",
    "comparacao",
    "code",
    "codigo",
    "source",
    "fonte",
    "implementation",
    "implementacao",
    "class",
    "classe",
];
// Explicit legacy spellings of technical PT terms, not general accent removal.
// In particular, year/ano/año and cote/côte/côté remain distinct evidence.
const ORTHOGRAPHY: &[(&str, &str)] = &[
    ("apos", "após"),
    ("revisao", "revisão"),
    ("revisoes", "revisões"),
    ("renderizacao", "renderização"),
    ("renderizacoes", "renderizações"),
    ("autenticacao", "autenticação"),
    ("autorizacao", "autorização"),
    ("permissao", "permissão"),
    ("permissoes", "permissões"),
    ("expiracao", "expiração"),
    ("expiracoes", "expirações"),
    ("sessao", "sessão"),
    ("sessoes", "sessões"),
    ("revogacao", "revogação"),
    ("invalidacao", "invalidação"),
    ("emergencia", "emergência"),
    ("expedicao", "expedição"),
    ("migracao", "migração"),
    ("migracoes", "migrações"),
    ("conciliacao", "conciliação"),
    ("reconciliacao", "reconciliação"),
    ("assincrono", "assíncrono"),
    ("assincrona", "assíncrona"),
    ("assincronos", "assíncronos"),
    ("assincronas", "assíncronas"),
    ("sincrono", "síncrono"),
    ("sincrona", "síncrona"),
    ("sincronos", "síncronos"),
    ("sincronas", "síncronas"),
    ("conexao", "conexão"),
    ("conexoes", "conexões"),
    ("validacao", "validação"),
    ("configuracao", "configuração"),
    ("configuracoes", "configurações"),
    ("monitoracao", "monitoração"),
    ("restauracao", "restauração"),
    ("implantacao", "implantação"),
    ("integracao", "integração"),
    ("integracoes", "integrações"),
    ("seguranca", "segurança"),
    ("historico", "histórico"),
    ("historica", "histórica"),
    ("historicos", "históricos"),
    ("historicas", "históricas"),
    ("usuario", "usuário"),
    ("usuarios", "usuários"),
    ("requisicao", "requisição"),
    ("requisicoes", "requisições"),
    ("padrao", "padrão"),
    ("padroes", "padrões"),
    ("maximo", "máximo"),
    ("maxima", "máxima"),
    ("minimo", "mínimo"),
    ("minima", "mínima"),
    ("duracao", "duração"),
    ("dependencia", "dependência"),
    ("dependencias", "dependências"),
    ("notificacao", "notificação"),
    ("notificacoes", "notificações"),
];

pub(crate) fn orthographic_variants(word: &str) -> Vec<&str> {
    ORTHOGRAPHY
        .iter()
        .find(|(plain, accented)| word == *plain || word == *accented)
        .map(|(plain, accented)| vec![*plain, *accented])
        .unwrap_or_else(|| vec![word])
}

pub(crate) fn orthographic_match(word: &str, tokens: &BTreeSet<&str>) -> bool {
    orthographic_variants(word)
        .iter()
        .any(|variant| tokens.contains(variant))
}

#[derive(Clone, Debug)]
pub struct Concept {
    pub originals: Vec<String>,
    pub alternatives: Vec<String>,
}
impl Concept {
    pub fn matches(&self, tokens: &BTreeSet<&str>) -> bool {
        self.alternatives
            .iter()
            .any(|s| tokens.contains(s.as_str()))
    }
    pub fn literal(&self, tokens: &BTreeSet<&str>) -> bool {
        self.originals.iter().any(|s| tokens.contains(s.as_str()))
    }
}
pub fn concepts(query: &str) -> Vec<Concept> {
    let normalized = find::canonical(query);
    let tokens = find::terms(&normalized, false);
    let mut words: Vec<_> = tokens
        .iter()
        .copied()
        .filter(|s| {
            let control = find::normalize(s);
            !find::STOP.contains(&control.as_str()) && !NOISE.contains(&control.as_str())
        })
        .collect();
    if words.is_empty() {
        words = tokens;
    }
    let mut groups: Vec<Concept> = Vec::new();
    for word in words {
        let variants = orthographic_variants(word);
        let alternatives = GROUPS
            .iter()
            .find(|g| variants.iter().any(|variant| g.contains(variant)))
            .map(|g| {
                g.iter()
                    .flat_map(|term| orthographic_variants(term))
                    .collect()
            })
            .unwrap_or(variants);
        if let Some(old) = groups
            .iter_mut()
            .find(|g| g.alternatives.iter().any(|s| s == word))
        {
            if !old.originals.iter().any(|s| s == word) {
                old.originals.push(word.to_owned())
            }
        } else {
            groups.push(Concept {
                originals: vec![word.to_owned()],
                alternatives: alternatives.into_iter().map(str::to_owned).collect(),
            });
        }
    }
    groups
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alternatives_count_once_and_identifiers_stay_literal() {
        let q = concepts(
            "Quais identificadores dos contratos de armazenamento storage de estoque AUTH731?",
        );
        assert_eq!(q.len(), 3);
        assert_eq!(q[0].originals.len(), 2);
        assert!(q[0].alternatives.iter().any(|s| s == "storage"));
        assert_eq!(q[2].alternatives, ["auth731"]);
    }
}
