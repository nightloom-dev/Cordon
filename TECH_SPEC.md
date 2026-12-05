# Cordon — Детальное техническое задание (TECH SPEC)

**Продукт:** **Cordon** — протокольные PLL-native мандаты на траты AI-агентов (и многошаговых флотов) в PLT-стейблкоинах с автономными ZK-доказательствами атрибутов (Agent-Assisted Verify & Pay) и миграцией 1-в-1 на Protocol-Level Locks (`release/p11`).  
**Дедлайн сдачи:** Среда, 9 декабря 2026, 23:59 UTC.  
**Команда:** 2 разработчика:
- **Dev 1 (Rust / Protocol / Backend):** смарт-контракты (`cordon_mandate`, `credential_registry`), Lock Account tooling, Guardian Co-Signer + Art. 12 Audit Engine, ZK Delegation/Prover, Custom x402 V1 Sponsored Facilitator, CLI `cordon`.
- **Dev 2 (TypeScript / Frontend / Integrations):** Next.js Principal Dashboard, `@cordon/sdk`, `cordon-mcp`, Demo Merchants + Rogue Attack Suite, Agent Cards (byte-exact), E2E-скрипт, запись 3-мин демо и документация сабмита.

---

## 1. Константы сети, сервисы и стек

### 1.1 Concordium Testnet (зафиксировано)
| Параметр | Значение |
|---|---|
| CAIP-2 Network | `ccd:4221332d34e1694168c2a0c0b3fd0f27` |
| gRPC Node | `https://grpc.testnet.concordium.com:20000` |
| CIS-8004 Agent Registry | `<12802,0>` |
| CIS-8 External Key Registry | `<12801,0>` |
| Hosted Agent Registry MCP | `https://agent-registry-mcp.concordium.com/mcp` |
| Agent Registry REST | `https://agent-registry-mcp.concordium.com/v1/check-badge/{id}` |
| Explorer | `https://testnet.ccdscan.io` / `https://ccdexplorer.io` |
| Тестовый PLT | `EUDemo` (decimals = `6`, `1 EUDemo = 1_000_000`) или `EURR` (decimals = `6`) |
| CCD Testnet Faucet | `PUT https://wallet-proxy.testnet.concordium.com/v0/testnetGTUDrop/{account}` |

### 1.2 Карта процессов и портов
| Сервис | Язык / Стек | Порт | Владелец | Назначение |
|---|---|---|---|---|
| `cordon-guardian` | Rust (Axum, `concordium-rust-sdk`, `concordium-base`, SQLite) | `:4001` | **Dev 1** | Co-signer (`k3`), валидатор payload type 27, симуляция `check_draw`, V&A + CIS-4 issuer/prover, журнал EU AI Act Art. 12 + `register_data`, SSE для UI, PLL exporter |
| `cordon-facilitator` | Rust (Axum, `concordium-rust-sdk`) | `:4002` | **Dev 1** | Кастомный x402 v2 V1 Sponsored Facilitator (`/verify`, `/settle`, `/supported`) с поддержкой multi-sig sender (`numSignatures: 2`) |
| `cordon-merchants` | TypeScript (Hono / Node 22) | `:4010` | **Dev 2** | Merchant A (Data API), Merchant B (18+ EU Wine Shop), 3 rogue-эндпоинта, статика byte-exact Agent Cards |
| `cordon-dashboard` | TypeScript (Next.js 15 App Router, Tailwind, `@concordium/web-sdk >= 12`, `@concordium/wdk-wallet-concordium@beta`) | `:3000` | **Dev 2** | Principal UI (V&A QR, создание мандата, QR утёкшего ключа `k2` + кнопка атаки, граф суб-мандатов, попап Human Consent, Emergency Kill, Art. 12 Merkle verifier, P11 preview) |
| `cordon-mcp` | TypeScript (`@modelcontextprotocol/sdk`, `@ccd-agent-kit/ccd-chain-client`) | stdio / `:4020` | **Dev 2** | MCP-сервер для Claude Code / Cursor / LangGraph |
| `cordon-cli` | Rust (`clap`) | CLI | **Dev 1** | `lock-setup`, `register-agents`, `attack-leaked-key`, `migrate --pll` |

---

## 2. Структура монорепозитория и владение файлами

```text
cordon/
├── Cargo.toml                           # [Dev 1] Rust workspace (contracts excluded from host workspace or separate)
├── package.json                         # [Dev 2] pnpm workspace
├── .env.example                         # [Общее] Единый шаблон env
├── contracts/                           # [Dev 1] Concordium Wasm32 смарт-контракты
│   ├── cordon-mandate/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # Основной контракт политики + MandateMesh + P11 export
│   └── credential-registry/             # Официальный CIS-4 из concordium-rust-smart-contracts
├── backend/                             # [Dev 1] Rust backend workspace
│   ├── crates/
│   │   ├── cordon-core/                 # Типы, CBOR memo codec, P11 LockConfigV0, Merkle, 5-check badge verifier
│   │   ├── cordon-zk/                   # V&A verifier adapter (VRA/VAR/VAA), CIS-4 issuer, non-interactive ZK prover/verifier
│   │   ├── cordon-guardian/             # Axum HTTP+SSE сервер (:4001) + SQLite + Art. 12 register_data anchorer
│   │   ├── cordon-facilitator/          # Axum x402 v2 V1 Sponsored сервер (:4002)
│   │   └── cordon-cli/                  # CLI `cordon` (lock-setup, register-agents, attack-leaked-key, migrate)
├── packages/                            # [Dev 2] TypeScript packages
│   ├── cordon-sdk/                      # Типизированный клиент :4001/:4002, V1 Sponsored PLT builder, WDK/Wallet helpers
│   └── cordon-mcp/                      # MCP-сервер (6 инструментов для LLM-агентов)
├── apps/                                # [Dev 2] TypeScript apps
│   ├── dashboard/                       # Next.js Principal App (:3000)
│   └── merchants/                       # Hono Merchants + Rogue Suite + Agent Cards (:4010)
├── scripts/
│   ├── deploy-contracts.sh              # [Dev 1] Сборка + деплой Wasm на testnet
│   ├── bootstrap-testnet.sh             # [Dev 1] Создание Lock Account, регистрация CIS-8/CIS-8004, минт EUDemo
│   └── e2e-demo.ts                      # [Dev 2] Полный E2E прогон: happy path + 7 fail-closed отказов
└── docs/
    ├── PATH_TO_PRODUCTION.md            # [Dev 2 + ревью Dev 1] 3 вопроса W5 + Roadmap P11 + 75M CCD Grant
    └── DEMO_SCRIPT.md                   # [Dev 2] Посекундный сценарий видео <= 3:00 + ссылки CCDExplorer
```

---

## 3. Протокольная спецификация (On-Chain и Wire-форматы)

### 3.1 Lock Account (Protocol Custody)
- Обычный аккаунт Concordium под верифицированной identity принципала, с **`credential 0`**, **4 Ed25519-ключами** и **`keyThreshold = 2`** (`credentialThreshold = 1`):
  - `index 0` (`k0`): `principal` (WDK / Browser Wallet) — управление, отзыв, Human Consent;
  - `index 1` (`k1`): `principal_recovery` (холодный ключ) — независимый аварийный вывод `k0 + k1`;
  - `index 2` (`k2`): `agent` — подпись агента; **публикуется в демо как QR-код**;
  - `index 3` (`k3`): `guardian` — backend co-signer.
- **Порядок настройки на testnet (обход возможных ограничений faucet):**
  1. Создать аккаунт принципала (1 ключ `k0`) → получить `EUDemo` (или перевести `EUDemo`/`EURR` с донорского аккаунта) → оставить **`0 CCD`** после шага 2;
  2. Выполнить `UpdateCredentialKeys` (добавить `k1, k2, k3`, установить `threshold = 2`);
  3. Вывести остаток CCD обратно на аккаунт спонсора, чтобы на Lock Account в CCDExplorer отображалось **`0 CCD` + `50 EUDemo`**.
- **Инвариант Guardian для `k3`:** ко-подписывается **исключительно** V1 транзакция с payload type **`27` (`TokenUpdate`)** и ровно **1 операцией `Transfer`**. Любые `UpdateCredentialKeys`, `UpdateCredentials`, `SimpleTransfer`, `Update` или батчи отклоняются до проверки политики.

### 3.2 Rust-контракт `cordon_mandate` (Dev 1)

#### Типы данных и ошибки
```rust
#[derive(Serialize, SchemaType, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MandateStatus { Active, Paused, Revoked }

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub enum P11LockRecipients { Any, Limited(Vec<AccountAddress>) }

/// Коды отказов, выровненные с concordium-node@release/p11
#[derive(Serialize, SchemaType, Reject, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CordonError {
    Unauthorized,
    MandateNotFound,
    LockSendNotAuthorized,        // P11 exact name
    LockTokenNotPermitted,        // P11 exact name
    LockReleaseNotAuthorized,     // P11 exact name
    LockCancelNotAuthorized,      // P11 exact name
    LockExpired,
    PerTxLimitExceeded,
    DailyLimitExceeded,
    TotalCapExceeded,
    RecipientNotEligible,
    RecipientCategoryDenied,
    MandateOrAncestorRevoked,
    AttenuationViolation,
    MaxDepthExceeded,
    HumanConsentRequired,
    ConsentNotFoundOrExpired,
    DuplicateDecisionId,
    Cis8004CallFailed,
}
```

#### Состояние узла `MandateNode`
```rust
#[derive(Serialize, SchemaType, Clone)]
pub struct MandateNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub ancestor_ids: Vec<u64>,          // len <= 8; O(1) каскадный отзыв
    pub root_principal: AccountAddress,
    pub lock_account: AccountAddress,
    pub agent_account: AccountAddress,   // owner/agent Concordium account
    pub agent_token_id: u64,             // CIS-8004 token_id агента
    pub cis4_holder_key: [u8; 32],       // Ed25519 pubkey держателя в CIS-4
    pub allowed_token_id: String,        // "EUDemo" | "EURR"
    pub total_cap: u64,                  // atomic units (decimals=6)
    pub spent: u64,
    pub reserved_to_children: u64,
    pub max_per_tx: u64,
    pub daily_limit: u64,
    pub daily_spent: u64,
    pub daily_window_start: Timestamp,   // 86_400_000 ms rolling reset
    pub human_consent_threshold: u64,    // > threshold => требуется approve_consent
    pub expiry: Timestamp,
    pub max_depth_remaining: u8,         // 0..=7
    pub allowed_scope_mask: u64,         // bit0=Data(1), bit1=RegulatedGoods(2), bit2=Compute(4)
    pub recipients: P11LockRecipients,
    pub require_verified_merchant: bool,
    pub consent_anchor_hash: [u8; 32],   // SHA-256 / txHash register_data согласия
    pub vaa_anchor_hash: [u8; 32],       // txHash VAA от Verify & Access
    pub status: MandateStatus,
}
```

#### Entrypoints контракта `cordon_mandate`
| Entrypoint | Тип | Caller | Параметры (основные) | Поведение / Событие |
|---|---|---|---|---|
| `init` | init | Deployer | `{ cis8004_registry: ContractAddress, cis4_registry: ContractAddress, guardian_account: AccountAddress }` | Инициализация `State`. |
| `create_mandate` | update | `root_principal` | `CreateMandateParams` (все поля корневого `MandateNode`) | Создаёт `id = next_id++`, `parent_id = None`, `ancestor_ids = []`. Event: `MandateCreated`. |
| `sub_delegate` | update | `parent.agent_account` или `root_principal` | `SubDelegateParams { parent_id, child_agent_account, child_agent_token_id, child_cis4_holder_key, total_cap, max_per_tx, daily_limit, human_consent_threshold, expiry, allowed_scope_mask, recipients }` | Проверяет: предок/узел не отозваны (`revoked_nodes`), `max_depth_remaining > 0`, `total_cap <= parent.available()`, `max_per_tx <= parent.max_per_tx`, `daily_limit <= parent.daily_limit`, `expiry <= parent.expiry`, `(allowed_scope_mask & !parent.allowed_scope_mask) == 0`. Инкрементирует `parent.reserved_to_children += total_cap`. Создаёт child с `ancestor_ids = [..parent.ancestor_ids, parent.id]`. Event: `SubMandateCreated`. |
| `check_draw` | **view** | Guardian / любой | `CheckDrawParams { mandate_id, caller_agent_account, merchant_token_id: Option<u64>, pay_to: AccountAddress, token_id: String, amount: u64, scope_bit: u64, intent_hash: [u8; 32] }` | Возвращает `Result<CheckDrawOk, CordonError>`. Последовательность проверок: (1) `mandate_id` и все `ancestor_ids` отсутствуют в `revoked_nodes` → иначе `MandateOrAncestorRevoked`; (2) `caller_agent_account == node.agent_account` → `LockSendNotAuthorized`; (3) `token_id == node.allowed_token_id` → `LockTokenNotPermitted`; (4) `now <= node.expiry` → `LockExpired`; (5) `(scope_bit & node.allowed_scope_mask) != 0` → `RecipientCategoryDenied`; (6) `recipients` allowlist → `RecipientNotEligible`; (7) если `require_verified_merchant`: cross-contract read-only вызов `CIS-8004 <12802,0>` (`is_active` + `get_agent_wallet == pay_to`; при ограничении схемы `<12802,0>` — План Б из Спайка `S5`); (8) `amount <= max_per_tx`, дневной лимит (с автосбросом если `now - daily_window_start >= 86400s`), `amount <= total_cap - spent - reserved_to_children`; (9) если `amount > human_consent_threshold`: `pending_consents[intent_hash].approved == true && now <= expires_at`, иначе `HumanConsentRequired`. |
| `request_consent` | update | `agent_account` или `guardian_account` | `{ intent_hash, mandate_id, pay_to, merchant_token_id, token_id, amount, ttl_ms }` | Сохраняет `PendingConsent { approved: false, ... }`. Event: `ConsentRequested`. |
| `approve_consent` | update | `root_principal` | `{ intent_hash }` | Проставляет `approved = true`. Event: `ConsentApproved`. |
| `record_draw` | update | `guardian_account` | `{ mandate_id, decision_id: [u8; 32], amount, tx_hash: [u8; 32], pay_to }` | Проверяет уникальность `decision_id`, обновляет `spent`, `daily_spent` (и рекурсивно или при reclaim синхронизирует бюджет). Event: `DrawRecorded`. |
| `revoke_branch` | update | `root_principal` или `parent.agent_account` | `{ mandate_id }` | **O(1):** пишет `revoked_nodes[mandate_id] = now`, `node.status = Revoked`. Event: `BranchRevoked`. |
| `reclaim_revoked_child` | update | `root_principal` или `parent.agent_account` | `{ child_id }` | Если child в `revoked_nodes` и не reclaimed: возвращает `child.total_cap - child.spent - child.reserved_to_children` в `parent.reserved_to_children`. Event: `BudgetReclaimed`. |
| `anchor_audit_root` | update | `guardian_account` | `{ epoch: u64, merkle_root: [u8; 32], entry_count: u64 }` | Сохраняет корень в `audit_roots`. Event: `AuditRootAnchored`. |
| `get_mandate` | view | любой | `{ mandate_id: u64 }` | Возвращает `MandateNode` + `effective_revoked: bool` + `available: u64`. |
| `export_p11_lock_config` | view | любой / CLI | `{ mandate_id: u64 }` | Возвращает структуру, 1-в-1 соответствующую `LockConfigV0` из `concordium-node@release/p11`. |

### 3.3 CIS-4 Credential Registry (Dev 1)
Используем официальный контракт `Concordium/concordium-rust-smart-contracts/examples/credential-registry` без модификации стандарта:
- **Используемые entrypoints:** `registerCredential`, `registerRevocationKeys`, `revokeCredentialOther`, `credentialStatus`, `credentialEntry`.
- **Роли:** `issuer` = ключ `cordon-guardian` (в проде — Concordium Agent IDP); `holderId` = Ed25519 pubkey агента (`k2`); `revocationKeys` = Ed25519 pubkey принципала (`k0`) + Guardian emergency key.
- **Схема атрибутов (`cordon-delegation-v1`):**
  `principalAgeOver18: bool`, `principalEuResident: bool`, `principalNotSanctioned: bool`, `mandateId: string`, `maxPerTxMicro: string`, `consentAnchorTx: string`, `vaaAnchorTx: string`.
- **Привязка презентации к платежу (anti-replay):**
  ```text
  challenge = SHA-256("cordon:zkp:v1|" + merchantOrigin + "|" + payTo + "|" + amount + "|" + asset + "|" + challengeNonce)
  ```

### 3.4 Зафиксированные Wire-форматы

#### CBOR `memo` внутри PLT `TokenUpdate` (макс. 256 байт)
CBOR-мапа с короткими integer-ключами (компактно и детерминированно):
```text
{
  0: 1,                  // version: u8
  1: <mandateId: u64>,   // id узла в cordon_mandate
  2: <reqHash: bstr(32)>,// SHA-256 канонического PaymentRequirements
  3: <decisionId: bstr(32)> // ID записи в журнале Guardian Art. 12
}
```

#### x402 v2 `PaymentRequirements` (ответ `402 Payment Required` мерчантов)
```json
{
  "x402Version": 2,
  "accepts": [
    {
      "scheme": "exact",
      "network": "ccd:4221332d34e1694168c2a0c0b3fd0f27",
      "amount": "12000000",
      "asset": "EUDemo",
      "payTo": "4MerchantWalletBase58...",
      "maxTimeoutSeconds": 60,
      "extra": {
        "feePayer": "3CordonSponsorBase58...",
        "cordonMandate": {
          "merchantBadge": "Base58CheckTokenAddress...",
          "merchantTokenId": 1822,
          "scopeBit": 2,
          "challengeNonce": "32-hex-chars",
          "requiredStatements": [
            { "attribute": "principalAgeOver18", "eq": true },
            { "attribute": "principalEuResident", "eq": true }
          ]
        }
      }
    }
  ]
}
```

#### x402 v2 `PaymentPayload` (заголовок `X-PAYMENT`, base64-encoded JSON)
```json
{
  "x402Version": 2,
  "accepted": { "...": "exact object from accepts[0]" },
  "payload": {
    "signedTransaction": {
      "version": 1,
      "header": {
        "sender": "3LockAccountBase58...",
        "nonce": 7,
        "expiry": 1796574120,
        "numSignatures": 2,
        "sponsor": {
          "address": "3CordonSponsorBase58...",
          "numSignatures": 1
        }
      },
      "payload": {
        "type": "TokenUpdate",
        "tokenId": "EUDemo",
        "operations": [
          {
            "transfer": {
              "amount": { "value": "12000000", "decimals": 6 },
              "recipient": "4MerchantWalletBase58...",
              "memoHex": "<CBOR hex>"
            }
          }
        ]
      },
      "signatures": {
        "sender": {
          "0": {
            "2": "<AGENT_K2_ED25519_SIG_HEX>",
            "3": "<GUARDIAN_K3_ED25519_SIG_HEX>"
          }
        },
        "sponsor": {}
      }
    },
    "cordonProof": {
      "mandateId": 1,
      "decisionId": "64-hex-chars",
      "cis4HolderKey": "64-hex-chars",
      "zkPresentation": { "...": "nullable; required if merchant demands requiredStatements" }
    }
  }
}
```

#### P11 `LockConfigV0` (выход `cordon migrate --pll` — exact match `concordium-node@release/p11`)
```json
{
  "version": 0,
  "variant": "simpleV0",
  "holders": ["3PrincipalAccountBase58..."],
  "roles": [
    { "account": "3AgentAccountBase58...", "roles": ["Send"] },
    { "account": "3PrincipalAccountBase58...", "roles": ["Release", "Cancel"] }
  ],
  "tokens": ["EUDemo"],
  "recipients": "Any",
  "expiry": "2026-12-12T23:59:59Z",
  "metadata": {
    "mandateId": 1,
    "consentAnchorTx": "64-hex-chars",
    "enhancedPredicateContract": "<cordon_mandate_index,0>"
  }
}
```

---

## 4. Замороженные API-контракты между Dev 1 (Rust) и Dev 2 (TS)

> **Правило интеграции:** Dev 2 разрабатывает Dashboard, `cordon-mcp` и Merchants строго против этих JSON-схем с первого часа (на локальном mock-адаптере до готовности живых ручек Dev 1). Любое изменение поля согласуется обновлением этого раздела.

### 4.1 `cordon-guardian` (`http://localhost:4001`) — владеет Dev 1

| Метод и путь | Request JSON | Response JSON (`200` / ошибки) |
|---|---|---|
| `GET /health` | — | `{ ok: true, network, contracts: { cordonMandate, cis4, cis8004, cis8 }, sponsorAddress, guardianPubKey }` |
| `POST /api/va/session` | `{ principalAccount, statements: ["age18", "eu", "notSanctioned"] }` | `{ sessionId, qrPayload, deeplink, vraTxHash }` |
| `GET /api/va/session/:id` | — | `{ status: "pending" \| "verified" \| "failed", vaaTxHash?, verifiedAttributes? }` |
| `POST /api/mandates/register-local` | `{ createTxHash, mandateId, lockAccount, agentPubKey, agentPrivKeyDemo? }` | `{ mandate, cis4CredentialTxHash, consentAnchorTxHash }` — индексирует мандат, выпускает CIS-4 кред на `agentPubKey`, якорит consent через `register_data` |
| `GET /api/mandates` | query `?principal=...` | `{ mandates: MandateView[] }` (включая `available`, `effectiveRevoked`, `pltBalance`, `ccdBalance`, `children[]`) |
| `GET /api/mandates/:id` | — | `{ mandate: MandateView, pendingConsents: PendingConsentView[], leakedKeyDemo?: { pubKeyHex, privKeyHex, lockAccount } }` |
| `POST /api/cosign` | `{ mandateId, paymentRequirements, partialSignedTx, scopeBit, zkPresentation? }` | **`200`**: `{ approved: true, decisionId, guardianSigHex, fullSenderSignatures, auditSeq }`<br>**`403`**: `{ approved: false, decisionId, rejectCode: CordonError, reason, auditSeq, pendingConsent?: { intentHash } }` |
| `POST /api/zk/prove` | `{ cis4HolderKey, merchantOrigin, payTo, amount, asset, challengeNonce, requiredStatements }` | `{ challengeHex, zkPresentation }` (выполняется Rust-провером `cordon-zk`, вызывается из `cordon-mcp`) |
| `POST /api/zk/verify` | `{ cis4HolderKey, challengeHex, requiredStatements, zkPresentation }` | `{ valid: bool, credentialStatus: "Active" \| "Revoked" \| "Expired", reason? }` |
| `POST /api/consents/request` | `{ mandateId, payTo, merchantTokenId?, tokenId, amount, reqHash }` | `{ intentHash, txHash, expiresAt }` (вызывает `request_consent`, пушит SSE `consent_requested`) |
| `POST /api/consents/:intentHash/approve` | `{ approveTxHash }` | `{ ok: true, intentHash, approved: true }` (пушит SSE `consent_approved`) |
| `POST /api/mandates/:id/revoke` | `{ revokeTxHash, cis4RevokeTxHash? }` | `{ ok: true, mandateId, revokedAt, cis4RevokeTxHash }` (пушит SSE `branch_revoked`) |
| `POST /api/attack/leaked-key` | `{ mandateId, attackerAddress, amount, attackType: "single_sig_transfer" \| "update_credential_keys" }` | `{ blocked: true, layer: "L1_NODE" \| "GUARDIAN_POLICY", errorCode, rawNodeError, auditSeq, lockAccountBalanceAfter }` — **реальная попытка сабмита на testnet ноду с опубликованным `k2`!** |
| `GET /api/audit` | query `?mandateId=&limit=50` | `{ entries: AuditEntry[], latestAnchor: { epoch, merkleRoot, registerDataTxHash, entryCount } \| null }` |
| `GET /api/audit/:seq/proof` | — | `{ entry: AuditEntry, merkleRoot, proof: [{ position: "left" \| "right", hash }], registerDataTxHash, verifiedOnChain: true }` |
| `POST /api/audit/anchor` | `{}` | `{ epoch, merkleRoot, entryCount, registerDataTxHash, contractTxHash }` |
| `GET /api/mandates/:id/pll-export` | — | `{ lockConfigV0: P11LockConfigJson, cborHex: string, p11DevnetEligible: bool }` |
| `GET /api/events` | — | **SSE stream** (`text/event-stream`): события `mandate_updated`, `cosign_allow`, `cosign_deny`, `payment_settled`, `consent_requested`, `consent_approved`, `branch_revoked`, `audit_anchored`, `attack_blocked`. |

### 4.2 `cordon-facilitator` (`http://localhost:4002`) — владеет Dev 1

| Метод и путь | Request JSON | Response JSON |
|---|---|---|
| `GET /health` | — | `{ ok: true, sponsorAddress, sponsorCcdBalance }` |
| `GET /supported` | — | `{ kinds: [{ x402Version: 2, scheme: "exact", network: "ccd:4221332d34e1694168c2a0c0b3fd0f27", extra: { feePayer, extensions: ["cordonMandate"] } }] }` |
| `POST /verify` | `{ paymentPayload, paymentRequirements }` | `{ isValid: bool, invalidReason?: string, payer?: string }` — проверяет все **9 MUST-правил**, threshold-подписи `sender` по `getAccountInfo`, баланс PLT, nonce, и `cordonProof.zkPresentation` через `cordon-zk`. |
| `POST /settle` | `{ paymentPayload, paymentRequirements }` | `{ success: bool, transaction?: txHash, network, payer, errorReason?, explorerUrl? }` — прогоняет `/verify`, добавляет `sponsor` signature, сабмитит в gRPC, ждёт финализации (~10с), асинхронно уведомляет `cordon-guardian` для `record_draw`. |

### 4.3 `cordon-merchants` (`http://localhost:4010`) — владеет Dev 2

| Маршрут | Описание | Оплата / Требования |
|---|---|---|
| `GET /.well-known/cards/:slug.json` | Byte-exact Agent Cards (`orchestrator`, `subagent-sol`, `merchant-a`, `merchant-b`, `rogue-tampered`, `rogue-sybil`) с `Cache-Control: no-transform` | Публично |
| `GET /merchant-a/dataset` | **Merchant A (Verified Data Desk)** — возвращает JSON аналитики | `2 EUDemo` (`2000000`), `scopeBit: 1`, Active badge |
| `POST /merchant-b/wine` | **Merchant B (VinoVeritas EU)** — регулируемая покупка | `12 EUDemo` (`12000000`), `scopeBit: 2`, Active badge + `requiredStatements: [principalAgeOver18, principalEuResident]` |
| `GET /merchant-b/premium-case` | Крупный заказ для демо `HumanConsentGate` | `18 EUDemo` (`18000000`), `scopeBit: 2` (> авто-порога `15 EUDemo`) |
| `GET /rogue/unverified` | Атака #1: адрес получателя не зарегистрирован в `<12802,0>` | `15 EUDemo` → ожидаем `RecipientNotEligible` |
| `GET /rogue/tampered-card` | Атака #2: зарегистрирован в `<12802,0>`, но JSON карточки изменён на 1 байт | `2 EUDemo` → ожидаем `CARD_HASH_MISMATCH` |
| `GET /rogue/sybil-clone` | Атака #3: имя Merchant A, но `payTo` != `agentWallet` в `<12802,0>` | `2 EUDemo` → ожидаем `PAYTO_WALLET_MISMATCH` |

### 4.4 `cordon-mcp` (6 инструментов MCP) — владеет Dev 2
1. `cordon_get_mandate({ mandateId })` → лимиты, баланс PLT/CCD, статус, дерево детей.
2. `cordon_verify_merchant({ badgeOrUrl })` → результат 5 проверок CIS-8004 + `agentWallet`.
3. `cordon_pay_x402({ url, method?, body?, mandateId })` → полный цикл `402` → (опц. `/api/zk/prove`) → сборка V1 `TokenUpdate` с CBOR `memo` → подпись `k2` → `POST /api/cosign` → повторный запрос с `X-PAYMENT` → возврат `{ status, data, txHash, explorerUrl, decisionId }` либо структурированного отказа (если `HumanConsentRequired` — возвращает `intentHash`).
4. `cordon_sub_delegate({ parentMandateId, childAgentTokenId, childAgentAccount, totalCap, maxPerTx, scopeMask, expiryIso })` → строит/отправляет `sub_delegate`.
5. `cordon_request_consent({ mandateId, url, amount, reason })` → паркует `PendingConsent` и возвращает `intentHash`.
6. `cordon_get_audit_proof({ seq })` → возвращает запись Art. 12 и проверяемый Merkle inclusion proof.

### 4.5 SQLite-схема `cordon-guardian` (Dev 1)
- `va_sessions (id TEXT PK, principal_account TEXT, status TEXT, vra_tx_hash TEXT, vaa_tx_hash TEXT, attributes_json TEXT, created_at INTEGER)`
- `mandates_meta (mandate_id INTEGER PK, lock_account TEXT, agent_pubkey TEXT, cis4_holder_key TEXT, cis4_tx_hash TEXT, consent_tx_hash TEXT, demo_privkey_k2 TEXT)` *(поле `demo_privkey_k2` строго для testnet-демо утёкшего ключа!)*
- `spend_reservations (decision_id TEXT PK, mandate_id INTEGER, lock_account TEXT, amount INTEGER, nonce INTEGER, status TEXT, tx_hash TEXT, created_at INTEGER)`
- `audit_entries (seq INTEGER PK AUTOINCREMENT, decision_id TEXT UNIQUE, mandate_id INTEGER, lock_account TEXT, merchant_token_id INTEGER, pay_to TEXT, asset TEXT, amount INTEGER, decision TEXT, reason TEXT, tx_digest TEXT, prev_hash TEXT, entry_hash TEXT, created_at INTEGER)`
- `audit_anchors (epoch INTEGER PK, merkle_root TEXT, from_seq INTEGER, to_seq INTEGER, register_data_tx_hash TEXT, contract_tx_hash TEXT, created_at INTEGER)`

### 4.6 Единый `.env.example`
```env
# Network
CCD_NETWORK=ccd:4221332d34e1694168c2a0c0b3fd0f27
CCD_GRPC_ENDPOINT=https://grpc.testnet.concordium.com:20000
CCD_CIS8004_INDEX=12802
CCD_CIS8_INDEX=12801
CCD_REGISTRY_MCP_URL=https://agent-registry-mcp.concordium.com
CCD_PLT_TOKEN_ID=EUDemo
CCD_PLT_DECIMALS=6

# Deployed Cordon Contracts (заполняет Dev 1 после deploy-contracts.sh)
CORDON_MANDATE_INDEX=
CORDON_CIS4_INDEX=

# Backend Keys (testnet wallets, НЕ коммитить реальные файлы!)
GUARDIAN_ACCOUNT=
GUARDIAN_KEY_PATH=./secrets/guardian.export
SPONSOR_ACCOUNT=
SPONSOR_KEY_PATH=./secrets/sponsor.export
CIS4_ISSUER_KEY_PATH=./secrets/issuer.export

# Demo Actors (заполняет bootstrap-testnet.sh)
DEMO_PRINCIPAL_ACCOUNT=
DEMO_LOCK_ACCOUNT=
DEMO_AGENT_K2_PRIVKEY_HEX=
DEMO_AGENT_TOKEN_ID=
DEMO_SUBAGENT_SOL_TOKEN_ID=
MERCHANT_A_BADGE=
MERCHANT_B_BADGE=

# URLs & Ports
GUARDIAN_URL=http://localhost:4001
FACILITATOR_URL=http://localhost:4002
MERCHANTS_URL=http://localhost:4010
NEXT_PUBLIC_GUARDIAN_URL=http://localhost:4001
NEXT_PUBLIC_MERCHANTS_URL=http://localhost:4010
NEXT_PUBLIC_EXPLORER_BASE=https://testnet.ccdscan.io
```

---

## 5. Распределение задач между 2 разработчиками и график

### Фаза 0 — Обязательные спайки (первые 2–3 часа, параллельно)

| Спайк | Кто делает | Проверка | План Б при блокере |
|---|---|---|---|
| **S1** | **Dev 1** | Создать testnet-аккаунт → получить `EUDemo` → `UpdateCredentialKeys` (4 ключа, `threshold = 2`) → вывести CCD до `0` → убедиться, что перевод с 1 подписью `k2` нода отклоняет. | Если faucet не льёт на 4-key, льём **до** `UpdateCredentialKeys` (уже заложено в шаге 1). |
| **S2** | **Dev 1** | Отправить на testnet 1 тестовую V1 Sponsored `TokenUpdate` (`EUDemo`) с **2 подписями отправителя** (`k2 + k3`) + подписью спонсора + CBOR `memo`. | Если `concordium-rust-sdk` требует ручной сборки `AccountTransactionSignature` map `{0: {2: s2, 3: s3}}`, собрать напрямую через `concordium_base::transactions::v1`. |
| **S3** | **Dev 1** | Проверить точные view-entrypoints `<12802,0>` (`is_active`, `get_agent_wallet`, `agent_of`) для cross-contract `invoke_contract_read_only` из Rust-контракта. | Если `<12802,0>` несовместим с прямым Wasm-вызовом нужной сигнатуры, проверять статус в Guardian + передавать подписанный attest-снимок в `check_draw`. |
| **S4** | **Dev 1** | Проверить программное построение & верификацию CIS-4 Web3 ID presentation через крейты `concordium-base` / `web3id` без UI. | Подписанный CIS-4 credential + компактный Ed25519 challenge-bound selective disclosure proof поверх зарегистрированного в CIS-4 `commitment` (только как fallback, если `web3id` prover потребует недоступного приватного формата). |
| **S5** | **Dev 2** | Проверить подключение Browser Wallet / `@concordium/wdk-wallet-concordium@beta` в Next.js + вызов `https://agent-registry-mcp.concordium.com/v1/check-badge/{id}` + генерацию V&A QR (`@concordium/id-app-sdk`). | Для V&A в локальном демо поднять официальный Concordium V&A Docker verifier; если ID App QR неудобен для авто-E2E, добавить в Dashboard режим реального ID App + перепроверяемую тестовую сессию с реальными `VRA`/`VAA` tx на testnet. |
| **S6** | **Dev 1 + Dev 2** | Проверить в Discord/GitHub, вышли ли уже официальные testnet-адреса Agent IDP / Human Consent / открыт ли P11 devnet. | Если вышли — подключаем напрямую; если нет — идём по нашему CIS-4 + `register_data` + `cordon migrate --pll` с юнит-тестом десериализации в типы `release/p11`. |

---

### План Dev 1 — Rust / Smart Contracts / Backend

#### Этап 1 (День 1): Спайки + Смарт-контракты + Деплой на Testnet
- [ ] Закрыть спайки **S1, S2, S3, S4** и зафиксировать фактические адреса/сигнатуры в `TECH_SPEC.md`.
- [ ] Инициализировать Rust workspace (`contracts/` и `backend/`) + общий крейт `cordon-core` (CBOR `memo`, `P11LockConfigV0`, Merkle tree, 5-check CIS-8004 badge verifier).
- [ ] Реализовать `contracts/cordon-mandate` (все entrypoints из разд. 3.2: `create_mandate`, `sub_delegate`, `check_draw`, `request_consent`, `approve_consent`, `record_draw`, `revoke_branch`, `reclaim_revoked_child`, `anchor_audit_root`, `get_mandate`, `export_p11_lock_config`) + unit/integration тесты на `concordium-smart-contract-testing` (покрыть `AttenuationViolation`, `MandateOrAncestorRevoked`, `HumanConsentRequired`, `PerTxLimitExceeded`).
- [ ] Собрать и задеплоить `contracts/credential-registry` (CIS-4) и `contracts/cordon-mandate` на Concordium testnet (`scripts/deploy-contracts.sh`). Выдать Dev 2 реальные `<index,0>` и JSON-схемы параметров.

#### Этап 2 (День 2): `cordon-guardian` (:4001) + `cordon-facilitator` (:4002) + `cordon-zk`
- [ ] Реализовать `cordon-zk`: V&A adapter (`VRA`/`VAA`), выпуск CIS-4 credential (`registerCredential` + `registerRevocationKeys`), non-interactive ZK presentation prover & verifier с привязкой `challenge`.
- [ ] Реализовать `cordon-guardian` (`:4001`):
  - строгий парсер raw V1 tx (только `TokenUpdate` type 27, ровно 1 `Transfer`, отказ на `UpdateCredentialKeys` и любые другие типы);
  - 5-шаговая проверка badge мерчанта + `payTo == agentWallet`;
  - симуляция `cordon_mandate::check_draw` + проверка CIS-4 `credentialStatus`;
  - per-account mutex nonce + таблица `spend_reservations`;
  - SQLite append-only hash-chain + Merkle tree (ALLOW & DENY) + `register_data` anchoring + `/api/audit/:seq/proof`;
  - все REST-эндпоинты и SSE `/api/events` из разд. 4.1;
  - боевой эндпоинт `/api/attack/leaked-key` (реальная отправка tx с `k2` на ноду testnet и возврат реального reject!).
- [ ] Реализовать `cordon-facilitator` (`:4002`): все 9 MUST-проверок, проверка `numSignatures: 2` по `getAccountInfo`, проверка `cordonProof.zkPresentation`, добавление подписи спонсора, отправка и ожидание finality (~10с), триггер `record_draw`.

#### Этап 3 (День 3): `cordon-cli` + Интеграция + Стресс-тест на Testnet
- [ ] Реализовать `cordon-cli`:
  - `cordon lock-setup` (4-key `threshold = 2` Lock Account + `EUDemo` + 0 CCD);
  - `cordon register-agents` (CIS-8 привязка реального Solana/ETH ключа суб-агента + регистрация в `<12802,0>` + `setAgentWallet(lockAccount)`);
  - `cordon attack-leaked-key`;
  - `cordon migrate --pll --mandate <id>` (вывод CBOR+JSON `LockConfigV0` + юнит-тест совместимости с `release/p11`).
- [ ] Совместный прогон всех 12 сценариев с Dev 2 на живом testnet, фиксация реальных txHash для чеклиста CCDExplorer.

#### Этап 4 (День 4): Полировка, деплой бэкенда, ревью `PATH_TO_PRODUCTION.md`
- [ ] Задеплоить `:4001` и `:4002` на публичный хост (или стабильный demo-сервер с HTTPS) с мониторингом баланса CCD у спонсора.
- [ ] Помощь Dev 2 в прогоне финального E2E и записи 3-минутного демо-видео; проверка корректности всех технических формулировок в `README.md` и `docs/PATH_TO_PRODUCTION.md`.

---

### План Dev 2 — TypeScript / Frontend / Dashboard / MCP / Merchants

#### Этап 1 (День 1): Каркас TS + SDK + Demo Merchants + Agent Cards
- [ ] Закрыть спайк **S5** (Browser Wallet / WDK подключение + Hosted MCP REST).
- [ ] Поднять pnpm workspace (`packages/cordon-sdk`, `packages/cordon-mcp`, `apps/dashboard`, `apps/merchants`).
- [ ] В `packages/cordon-sdk`:
  - полные TS-типы, совпадающие с разд. 4.1–4.2;
  - mock-адаптер для `:4001`/`:4002` (чтобы Dashboard и Merchants работали с 1-го дня независимо от Dev 1);
  - билдер V1 Sponsored `TokenUpdate` (с CBOR `memo`) и helper подписи ключом `k2` / Browser Wallet / WDK;
  - клиентский верификатор Merkle inclusion proof (SHA-256) для браузера.
- [ ] Реализовать `apps/merchants` (`:4010`):
  - **Merchant A** (`/merchant-a/dataset`, `2 EUDemo`), **Merchant B** (`/merchant-b/wine`, `12 EUDemo` + 18+/EU ZKP, `/merchant-b/premium-case`, `18 EUDemo`);
  - **Rogue Suite** (`/rogue/unverified`, `/rogue/tampered-card`, `/rogue/sybil-clone`);
  - хостинг byte-exact Agent Cards (A2A v1.0 + ERC-8004 + Concordium badge + `cordon-mandate/v1`), выгрузить публичные URL для Dev 1, чтобы зарегистрировать их в `<12802,0>`.

#### Этап 2 (День 2): Principal Dashboard (`apps/dashboard`) + `cordon-mcp`
- [ ] Реализовать **Principal Dashboard** (Next.js App Router, дизайн уровня Ramp/Brex, 0 крипто-жаргона):
  - **Вкладка 1 «Allowance & Onboarding»:** V&A QR-поток (`VRA`/`VAA` статусы), форма лимитов в EUR (total cap, max/tx, daily, auto-consent threshold, категории, срок), подпись Human Consent (`k0`) и создание мандата;
  - **Вкладка 2 «MandateMesh & Leaked Key Challenge»:**
    - крупный блок с **QR-кодом живого приватного ключа агента `k2`** + 2 кнопки живых атак (*«Steal EUDemo with k2 (1-of-2)»* и *«Hijack Keys (UpdateCredentialKeys)»*) с мгновенным выводом реального reject от L1 ноды / Guardian;
    - интерактивное дерево мандатов (`Principal → Orchestrator → Solana/EVM Sub-Agent (CIS-8)`) с живыми прогресс-барами бюджета, модалкой `Sub-Delegate` и красной кнопкой **«Emergency Kill Branch»**;
    - всплывающий drawer **Human Consent Gate** по SSE-событию `consent_requested` с кнопкой `Approve (k0)`;
  - **Вкладка 3 «Art. 12 Audit Vault & P11 Migration»:** live SSE-лента ALLOW/DENY со ссылками на `testnet.ccdscan.io`, кнопка *«Verify Merkle Proof»* (клиентская проверка против `register_data`), кнопка *«Anchor Batch Now»*, панель предпросмотра P11 `LockConfigV0`.
- [ ] Реализовать `packages/cordon-mcp` (все 6 MCP-инструментов из разд. 4.4) и проверить подключение в Claude Code.

#### Этап 3 (День 3): Стыковка с живым Rust-бэкендом + E2E-прогон
- [ ] Переключить `cordon-sdk`, `apps/dashboard`, `apps/merchants` и `cordon-mcp` с моков на живые `:4001` и `:4002` (Dev 1).
- [ ] Зарегистрировать финальные публичные Agent Cards (byte-exact, HTTPS) через `cordon register-agents`.
- [ ] Написать и довести до 100% зелёного прогона `scripts/e2e-demo.ts` (автоматически воспроизводит все покупки + все 7 атак + Kill Branch + Art. 12 proof + `migrate --pll`).

#### Этап 4 (День 4): Документация, 3-минутное видео и подача
- [ ] Написать `README.md` (архитектура, быстрый старт, таблица ссылок на CCDExplorer), `docs/PATH_TO_PRODUCTION.md` (3 вопроса W5 + Roadmap 2027 + Grant Milestones M1–M4) и `docs/DEMO_SCRIPT.md`.
- [ ] Записать и смонтировать демо-видео строго **≤ 3:00** по посекундному сценарию (QR утёкшего ключа → онбординг → покупки A & B 18+ без человека → суб-делегирование Solana/EVM агенту → 7 отказов → Human Consent → Kill Branch → Art. 12 proof + CCDExplorer → `cordon migrate --pll`).
- [ ] Проверить публичность всех ссылок (GitHub, деплой мерчантов/карточек, CCDExplorer, видео) и подать заявку до **9 декабря 2026, 23:59 UTC**.

---

### Точки синхронизации (Sync Checkpoints)
1. **Через 3 часа (конец Фазы 0):** синхронизация результатов спайков `S1`–`S6` → финализация `.env` и любых корректировок в разд. 3–4.
2. **Конец Дня 1:** Dev 1 отдаёт адреса `<cordon_mandate,0>` и `<cis4,0>` на testnet; Dev 2 отдаёт публичные byte-exact URL Agent Cards для регистрации в `<12802,0>`.
3. **Середина Дня 2:** первая живая сквозная транзакция `cordon-mcp → Merchant A → Guardian (:4001) → Facilitator (:4002) → Concordium Testnet`.
4. **Конец Дня 3 (Code Freeze):** 100% зелёный `scripts/e2e-demo.ts` и полный список ссылок CCDExplorer.
5. **День 4 (до 20:00 UTC — запас 4 часа до дедлайна):** готовое видео ≤ 3:00, чистый публичный репозиторий, подача на платформе Encode.

---

## 6. Приёмочный чеклист (Acceptance Criteria)

Проект считается готовым к записи демо и сабмиту только когда пройдены все 12 проверок на **живом Concordium testnet**:

1. **Lock Account on-chain:** на `testnet.ccdscan.io` виден аккаунт с 4 ключами, `threshold = 2`, балансом `EUDemo`/`EURR` и **`0 CCD`**.
2. **Атака #1 (Утёкший ключ `k2`):** реальная попытка перевода с одной подписью `k2` отклонена **нодой Concordium**.
3. **Атака #2 (`UpdateCredentialKeys`):** попытка смены ключей через Guardian отклонена с `FORBIDDEN_TX_TYPE` и попала в Art. 12 журнал.
4. **Атака #3 (Prompt injection на неверифицированный адрес):** `/rogue/unverified` → `RecipientNotEligible`.
5. **Атака #4 (Подменённая Agent Card):** `/rogue/tampered-card` → `CARD_HASH_MISMATCH`.
6. **Атака #5 (Sybil-клон мерчанта):** `/rogue/sybil-clone` → `PAYTO_WALLET_MISMATCH`.
7. **Атака #6 (Эскалация суб-делегирования):** попытка суб-агента делегировать cap/scope выше своего → on-chain reject `AttenuationViolation`.
8. **Успех #1 (Merchant A, Sponsored V1 PLT):** покупка за `2 EUDemo` через `cordon-mcp` финализирована на testnet (`sponsor != sender`, 2 подписи отправителя, CBOR `memo`).
9. **Успех #2 (Merchant B, 18+ EU без человека):** автономная CIS-4 ZK-презентация проходит верификацию, покупка за `12 EUDemo` финализирована; повторное предъявление той же презентации на другой заказ отклоняется (`INVALID_CHALLENGE`).
10. **Human Consent Gate:** покупка `18 EUDemo` (> порога `15`) сначала блокируется (`HumanConsentRequired`), затем после клика *Approve (`k0`)* в Dashboard успешно проходит.
11. **O(1) Emergency Kill Branch:** после 1 клика *Revoke* (`revoke_branch` + `revokeCredentialOther`) мгновенно отклоняются и оркестратор, и кросс-чейн CIS-8 суб-агент, и ZK-презентация у Merchant B.
12. **Art. 12 Audit & P11 Migration:** Merkle inclusion proof для заблокированной атаки валидируется в Dashboard против `register_data` на testnet; `cordon migrate --pll` выводит валидный `LockConfigV0` (`SimpleV0`).
