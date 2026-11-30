[English](CONFIGURATION.md) · **Português**

# Referência de configuração

Toda configuração do quark é uma variável de ambiente lida uma vez no startup.
Não há arquivo de config nem feature flag de build: quais backends rodam é
decidido só por quais variáveis `QUARK_*` estão setadas. Esta página documenta
cada variável que o binário lê, o default e o que faz. A superfície core de
self-host está abaixo; as variáveis de multi-tenant (cloud), cifragem de segredos
e privacidade têm uma seção própria mais adiante, com ponteiros para os runbooks
que as cobrem por completo. A fonte da verdade é `src/main.rs`, mais
`src/cluster.rs` (o preflight de cluster), `src/store/mod.rs` (escolha de
backend), `src/secretbox.rs` (cifragem) e `src/api/router.rs` (CORS).

Só `QUARK_KEY` importa para um deploy real. Deixe o resto sem setar e o quark
roda como um binário único sem dependências em `0.0.0.0:8080` com store LMDB.

## Núcleo

| Variável | Default | Função |
|---|---|---|
| `QUARK_KEY` | fallback de dev `11400714819323198485` (aviso alto) | A chave da permutação, lida como `u64` **decimal**. É o que torna o espaço de códigos imprevisível por instância. Use um valor aleatório em produção e mantenha fora do controle de versão. Uma string hex não parseia e cai silenciosamente na chave de dev. |
| `QUARK_SIGNING_KEY` | aleatória por processo (aviso alto) | Segredo base64 (>= 32 bytes) que assina os cookies de unlock de senha, separado do `QUARK_KEY`. Sem setar, gera uma chave aleatória a cada start, então os cookies de unlock não sobrevivem a um restart nem são compartilhados entre nós. Set (e compartilhe entre réplicas) para deploys multi-nó ou persistentes. Só importa se você usa links com senha. |
| `QUARK_HEALTH_CHECK_SECS` | sem setar (desligado) | Liga o monitoramento de link quebrado: segundos entre varreduras de saúde do destino (elevado pra 60 no mínimo). Coordenado por lease (Postgres); seguro habilitar em todas as réplicas. Veja [LINK-HEALTH](LINK-HEALTH.PT_BR.md). |
| `QUARK_ADDR` | `0.0.0.0:8080` | Endereço de bind HTTP. |
| `QUARK_DATA` | `./data` (imagem: `/data`) | Diretório de dados do LMDB, criado se faltar. Só usado quando o store é LMDB (sem `QUARK_DATABASE_URL`). |

Gere uma chave com `od -An -N8 -tu8 /dev/urandom | tr -d ' '`. Trocar
`QUARK_KEY` remapeia todo o espaço de códigos, então todo código já emitido para
de resolver. Mantenha estável depois que houver links.

## Backends

Cada backend é opt-in e escolhido de forma independente. O store segue
`QUARK_DATABASE_URL`; o sink de analytics segue `QUARK_CLICKHOUSE_URL` se
setado, senão é o sink embutido do próprio store; o cache L2 e a conexão de
controle compartilhada seguem `QUARK_VALKEY_URL`.

| Variável | Default | Função |
|---|---|---|
| `QUARK_DATABASE_URL` | sem setar (LMDB) | Usa Postgres como store, ex. `postgres://user:pass@host:5432/db`. É o store compartilhado, seguro para multi-nó, e também implementa o sink de analytics. Sem setar, cai no LMDB embutido. |
| `QUARK_REPLICA_DATABASE_URL` | sem setar (leituras usam o primário) | Réplica de leitura local do Postgres, opcional, ex. `postgres://user:pass@replica:5432/db`. Setada, as leituras vão para a réplica e as escritas ficam no primário (`QUARK_DATABASE_URL`); as leituras de auth continuam no primário por frescor. Só faz sentido com `QUARK_DATABASE_URL` setada. Sem setar, as leituras usam o primário, idêntico a hoje. Veja [SCALING](SCALING.md). |
| `QUARK_VALKEY_URL` | sem setar (só L1 + store) | Liga o cache L2 no Valkey, ex. `redis://host:6379`. A mesma conexão sustenta o rate limit global e o pub/sub de invalidação cross-node. |
| `QUARK_CLICKHOUSE_URL` | sem setar (sink embutido do store) | Usa ClickHouse como sink de analytics, ex. `http://user:pass@host:8123/db`. É só analytics; nunca vira o store de links. |
| `QUARK_NODE_ID` | sem setar (espaço de id de 40 bits cheio) | Particionamento de espaço de id, só no LMDB, `0`-`255`. Os 8 bits do topo viram o id do nó e os 32 de baixo um contador local. Ignorado no backend Postgres (a sequência compartilhada aloca) e o quark loga que foi ignorado. Um valor fora da faixa aborta o processo no startup. Veja [SCALING](SCALING.PT_BR.md). |

`QUARK_NODE_ID` particiona o espaço de id para códigos nunca colidirem entre nós
LMDB; não faz arquivos LMDB separados compartilharem links. Multi-nó de verdade
precisa de Postgres. O id tem que ser único por réplica e o quark não detecta
duplicata.

## Preflight de cluster

| Variável | Default | Função |
|---|---|---|
| `QUARK_STRICT_CLUSTER` | sem setar (off) | Setada com qualquer valor não vazio, o quark se recusa a subir a menos que `QUARK_DATABASE_URL` e `QUARK_VALKEY_URL` estejam presentes, e nomeia a que faltou. Transforma uma configuração multi-nó silenciosamente errada (arquivos LMDB por nó, rate limit N vezes, caches velhos) em erro de startup. Deixe sem setar para single-node. |

A checagem é `cluster_preflight` em `src/cluster.rs`. Com strict off, sempre
passa e o comportamento single-node fica intacto.

## Admin e acesso

| Variável | Default | Função |
|---|---|---|
| `QUARK_ADMIN_TOKEN` | sem setar | O token do operador, enviado no header `x-admin-token`. Sempre se comporta como escopo `full`. Sem setar, `POST /` fica um encurtador público aberto e todo endpoint `/admin/*` mais `GET /:code/stats` responde `404` (desligado). Setado, esses endpoints exigem ele ou um token de API com escopo, e `POST /` exige um token que cubra `links_write`. Veja [API-TOKENS](API-TOKENS.PT_BR.md). |
| `QUARK_CORS_ORIGINS` | sem setar (só mesma origem) | Lista de origens separadas por vírgula liberadas a chamar a API, para o painel web hospedado à parte. Vazio significa sem camada de CORS. CORS com credenciais (pro cookie de sessão OIDC) é ligado quando setado. |
| `QUARK_OIDC_ISSUER` (+ `QUARK_OIDC_CLIENT_ID`/`_SECRET`/`_REDIRECT_URL`/`_SCOPES`/`_ADMIN_CLAIM`/`_ADMIN_VALUE`/`_READONLY_VALUE`) | sem setar (OIDC off) | Liga o "entrar com seu provedor de identidade" (OIDC Authorization Code + PKCE). Off a menos que `QUARK_OIDC_ISSUER` esteja setado; o token de admin segue como break-glass. Detalhes completos e setup por provedor em [OIDC-LOGIN](OIDC-LOGIN.PT_BR.md). |
| `QUARK_SHEETS_CLIENT_ID` (+ `QUARK_SHEETS_CLIENT_SECRET`/`_REDIRECT_URL`/`_SYNC_SECS`) | sem setar (conector off) | Liga o conector do Google Sheets, que espelha o catálogo de links numa planilha que é sua (OAuth, escopo `drive.file`). Off a menos que o client id, o secret e a redirect URL estejam todos setados; `_SYNC_SECS` (piso de 60) liga a sincronização agendada. Setup completo em [SHEETS](SHEETS.PT_BR.md). |
| `QUARK_SLACK_CLIENT_ID` (+ `QUARK_SLACK_CLIENT_SECRET`/`_REDIRECT_URL`) | sem setar (conector off) | Liga o conector "Add to Slack": uma instalação OAuth v2 que devolve uma incoming webhook URL, guardada como assinatura de webhook `kind: slack`. Off a menos que os três estejam setados. O único escopo pedido é `incoming-webhook`. Veja [WEBHOOKS](WEBHOOKS.PT_BR.md). |
| `QUARK_LOG_FORMAT` | sem setar (legível por humano) | Setar como `json` para um objeto JSON por evento de log, que é o que um pipeline de log espera. Qualquer outro valor mantém o formato legível. O nível vem de `RUST_LOG`, não de uma variável `QUARK_`, porque é o que o `tracing-subscriber` lê e porque assim os eventos emitidos por tokio, sqlx e reqwest também ficam alcançáveis. O log de acesso por requisição vive em nível debug: `RUST_LOG=tower_http=debug`. No `info` padrão o caminho quente do redirect paga só uma checagem de nível. |

## Cloud, cifragem e privacidade

Estas dirigem o modo multi-tenant (cloud), a cifragem de segredos at rest e os
controles de privacidade. Todas ficam off a menos que setadas, então um deploy
self-host single-tenant nunca precisa delas. Cada uma tem uma página dedicada
com o detalhe completo.

| Variável | Default | Propósito |
|---|---|---|
| `QUARK_MULTI_TENANT` | sem setar / `0` (off) | Qualquer valor diferente de `0` liga o modo multi-tenant: FORCE row-level security, transações por tenant e resolução de tenant por `Host` no caminho do redirect. Precisa do store Postgres. Off é single-tenant, o default OSS. **Só Enterprise.** Um build Community ignora; ver [LICENSING.PT_BR.md](LICENSING.PT_BR.md). |
| `QUARK_LICENSE_KEY` | não definida | Chave de assinatura Enterprise para um build Enterprise self-hosted. Lida uma vez no boot, verificada offline, nunca enviada para lugar nenhum. Ausente num build Enterprise significa `unlicensed`: leitura continua funcionando, criação nas features Enterprise é recusada, e o caminho de redirect nunca é afetado. **Só Enterprise.** Um build Community ignora; ver [LICENSING.PT_BR.md](LICENSING.PT_BR.md). |
| `QUARK_TENANT_DOMAIN_SUFFIX` | sem setar (feature off) | Sufixo base do subdomínio automático por tenant, ex. `quarkus.com.br` dá ao tenant `acme` o host `acme.quarkus.com.br`. Sem setar desliga toda a feature de subdomínio-auto (sem seed no create do tenant, sem backfill de boot, `/admin/me` reporta `null`). Só cloud. **Só Enterprise.** Um build Community ignora; ver [LICENSING.PT_BR.md](LICENSING.PT_BR.md). |
| `QUARK_ENCRYPTION_KEY` (+ `QUARK_ENCRYPTION_KEY_OLD`) | sem setar (segredos gravados como estão) | Chave base64 que cifra os segredos gravados at rest (o `client_secret` do OIDC e o refresh token do Sheets). Setar dispara um backfill de boot que re-cifra qualquer plaintext legado. `_OLD` é uma lista separada por vírgula de chaves aposentadas ainda aceitas para decifrar durante rotação. Procedimento completo em [RUNBOOK-secret-encryption](RUNBOOK-secret-encryption.md). |
| `QUARK_PIXEL_ANONYMIZE_IP` | sem setar / `0` (off) | Qualquer valor diferente de `0` anonimiza o IP do cliente antes de encaminhar para os provedores de pixel de conversão. Ver [PRIVACY](PRIVACY.PT_BR.md) e [CONVERSION-FORWARDING](CONVERSION-FORWARDING.PT_BR.md). |
| `QUARK_ANALYTICS_RETENTION_DAYS` | sem setar (mantém indefinidamente) | Janela de retenção em dias para os analytics de clique gravados; linhas mais antigas são podadas. Ver [PRIVACY](PRIVACY.PT_BR.md). |
| `QUARK_KEYCLOAK_BASE_URL` (+ a família `QUARK_KEYCLOAK_*`) | sem setar (provisionamento off) | Liga o provisionamento de realm Keycloak por tenant: o admin client (`_ADMIN_CLIENT_ID`/`_ADMIN_CLIENT_SECRET`), SMTP do realm (`_SMTP_HOST`/`_PORT`/`_USER`/`_PASSWORD`/`_FROM`/`_STARTTLS`), `_LOGIN_THEME` e `_PANEL_URL`. `_PANEL_URL` é a URL pública base do painel admin (por exemplo `https://app.example.com`): quando setada, entra como redirect URI válida (`{panel}/*`) e o e-mail de definição de senha devolve o usuário para `{panel}/login` em vez do account console do Keycloak. Só cloud; a lista completa e o setup estão em [RUNBOOK-keycloak-p2e](RUNBOOK-keycloak-p2e.md). **Só Enterprise.** Um build Community ignora; ver [LICENSING.PT_BR.md](LICENSING.PT_BR.md). |

## Comportamento do redirect

As duas ficam desligadas por padrão: o redirect continua respondendo com
exatamente o destino gravado, e um código desconhecido continua em `404`.

| Variável | Padrão | Para que serve |
|---|---|---|
| `QUARK_FORWARD_QUERY` | não definida (desligado) | Com `1`/`true`/`yes`/`on`, a query string do visitante é anexada ao destino: `/promo?utm_source=mail` leva para `https://example.com/page?utm_source=mail`. Se o destino já tem query, entra `&`, e um `#fragmento` continua no fim. Vale para o destino final, depois de app links, regras e variantes. Útil ao migrar de encurtadores que repassam a query (o Shlink faz isso por padrão). |
| `QUARK_NOT_FOUND_URL` | não definida (`404`) | URL absoluta `http(s)` para onde um código desconhecido redireciona, com `302` e `Cache-Control: no-store`, em vez de um `404` seco. Qualquer coisa que não seja URL absoluta `http(s)` é ignorada com um aviso no boot. Links expirados ou com visitas esgotadas continuam usando o próprio `fallback_url`. |

## Proteção contra abuso

Valem só para `POST /`. O caminho do redirect nunca é tocado por elas.

| Variável | Default | Função |
|---|---|---|
| `QUARK_RATELIMIT_PER_MIN` | sem setar / `0` (off) | Criações por minuto por IP no `POST /`, janela fixa de 60s. Com `QUARK_VALKEY_URL` setado é um limite global entre réplicas (Valkey `INCR`/`EXPIRE`); senão é em memória por réplica. Fail-open: um erro do Valkey deixa a requisição passar. |
| `QUARK_REAL_IP_HEADER` | `cf-connecting-ip` | Header de onde ler o IP do cliente, com fallback no endereço do socket. Como o header é confiado, só ligue o rate limit atrás de um proxy que o sobrescreva, ou um cliente pode forjá-lo. |
| `QUARK_BLOCK_PRIVATE` | ligado (setar `0` desliga) | O guard de rede interna/loop. Rejeita destino cujo host seja um IP literal privado, loopback ou link-local (v4 e v6, incluindo IPv4-mapeado como `::ffff:127.0.0.1`), `localhost`, ou o próprio host da instância. Nunca resolve DNS. |
| `QUARK_PUBLIC_HOST` | sem setar (usa o header `Host`) | O host da própria instância, usado pela checagem anti-loop para um link não apontar de volta ao quark. |

## Defaults compilados no binário

São constantes de compilação, não variáveis de ambiente, mas limitam o
comportamento e ajudam a dimensionar um deploy. Todas em `src/main.rs` salvo
indicado.

| Constante | Valor | O que limita |
|---|---|---|
| Capacidade do cache L1 | 100.000 registros | Máx. de entradas `id -> Record` no cache L1 (moka) por processo. |
| TTL do cache L1 | 60s (`src/cache/mod.rs`) | Quanto uma entrada L1 vive antes de recarregar. Também o backstop de defasagem entre nós. |
| TTL do cache L2 | 3600s (`src/cache/mod.rs`) | TTL da entrada L2 no Valkey, reduzido para um link perto de expirar. |
| Timeout de op L2 | 100ms (`src/cache/mod.rs`) | Limite por chamada ao Valkey; um timeout conta como falha do breaker. |
| Capacidade do canal de analytics | 10.000 eventos | `ClickEvent`s bufferizados antes do `try_send` do redirect descartar (ingestão at-most-once). |
| Capacidade do canal de webhook | 1.024 eventos (`src/webhooks/delivery.rs`) | Profundidade da fila best-effort em memória de webhooks. |
| Largura do espaço de id | 40 bits (`src/permute.rs`) | `MAX_ID = 2^40 - 1`, cerca de 1,1 trilhão de links. |
| Teto de linhas de import | 10.000 linhas (`src/import.rs`) | Máx. de linhas por requisição `POST /admin/import`. |

## Páginas relacionadas

- [Deploy no Coolify](DEPLOY.PT_BR.md) mostra essas variáveis num deploy real.
- [Desenvolvimento](DEVELOPMENT.PT_BR.md) cobre a stack Docker local e os testes
  de integração gated nas variáveis `QUARK_TEST_*`.
- [Escala](SCALING.PT_BR.md) explica `QUARK_STRICT_CLUSTER`, `QUARK_NODE_ID` e a
  matriz single-node versus multi-nó.
