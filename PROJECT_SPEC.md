# Allowance + MandateMesh — Техническая спецификация проекта

**Хакатон:** Concordium Trusted Agents Hackathon (Encode Club × Concordium)  
**Дедлайн сдачи:** Среда, 9 декабря 2026, 23:59 UTC  
**Позиционирование:** *«Not a spending policy — a spending boundary the protocol enforces.»*  
**One-liner:** Протокольные PLL-native мандаты на траты AI-агентов (и многошаговых корпоративных флотов) в стейблкоинах PLT с автономными ZK-доказательствами атрибутов (Agent-Assisted Verify & Pay) и миграцией 1-в-1 на Protocol-Level Locks (`release/p11`).

---

## 1. Суть идеи и почему это 1-е место

### 1.1 Острая проблема
Главный блокер агентной коммерции — **делегирование денег автономному агенту**:
1. **Если дать агенту приватный ключ кошелька** — любая prompt injection, уязвимость MCP-плагина или утечка ключа приводит к мгновенному сливу всего баланса.
2. **Если требовать одобрение человека на каждый платёж и каждый age/region ZK-proof** — автономность агента исчезает.
3. **В многошаговых A2A-графах (корпоративные флоты)** — нет способа выдать оркестратору €500, чтобы он делегировал €50 суб-агенту с урезанными правами, и при взломе остановить всю ветку одним действием.
4. **Специфическое ограничение Concordium P9/P10:** по спецификации протокола **PLT-стейблкоины (`EURR`, `EUDemo`) могут храниться только на аккаунтах и НЕ могут храниться смарт-контрактами**. Поэтому классический escrow-контракт на EURR невозможен, а escrow на CCD/CIS-2 создаёт honeypot. Нативные **Protocol-Level Locks (PLL)** выходят в январе–марте 2027.

### 1.2 Наш архитектурный прорыв
Мы реализуем **январско-мартовский флагман roadmap Concordium («PLL Simple/Enhanced + AI Agent Assisted Verify & Pay + Agent IDP + Human Consent»)** уже сегодня на testnet — поверх нативных примитивов L1:

- **Деньги (`EURR`/`EUDemo`) остаются на аккаунте в custody принципала** (Lock Account, 0 CCD, без honeypot-контракта) под защитой **нативных account threshold-ключей (4 ключа, threshold = 2)**.
- **Даже публикация живого приватного ключа агента на экране в QR-коде не позволяет украсть деньги:** одну подпись отклоняет сам консенсус ноды Concordium, а второй подписант (`Guardian`) подписывает **только** payload type 27 (`TokenUpdate` с ровно одним `transfer`) и **только** после on-chain проверки политики `allowance_mandate` + 5 проверок `CIS-8004` badge мерчанта.
- **Агент сам доказывает атрибуты человека (18+, резидентство ЕС, вне санкций) в Zero-Knowledge** на каждой покупке через делегированный **CIS-4 Web3 ID credential** (мгновенно отзываемый принципалом через `revokeCredentialOther`), не будя человека.
- **Корпоративные флоты (MandateMesh):** Rust-контракт `allowance_mandate` поддерживает дерево аттенуированных суб-мандатов (LEI-компания → Оркестратор → внешний EVM/Solana суб-агент через `CIS-8`) с **O(1) каскадным kill-switch** (`revoke_branch`) и пороговым **Human Consent Gate** для крупных трат.
- **Миграция 1-в-1 на Protocol 11 PLL:** контракт и CLI `allowance migrate --pll` построены напрямую под реальные структуры ветки `concordium-node@release/p11` (`LockConfigV0`, `LockVariant::SimpleV0`, `LockCapability`, `LockRecipients`, reject reasons `LockSendNotAuthorized`, `LockTokenNotPermitted`).

### 1.3 Жёсткое отличие от конкурентов в testnet-реестре

| Конкурент (из Приложения A) | Как работает у них | Почему **Allowance + MandateMesh** на голову выше |
|---|---|---|
| `IBITI Guardian`, `Arc Agent`, `ProcureBot`, `TrustGate`, `Ironproof`, `KYA Mandate` | Политика трат проверяется в коде самого агента / локального кошелька. | **Утечка ключа агента = полная потеря средств.** У нас ограничение принудительно на L1 (threshold 2-of-4) — выдерживает публикацию приватного ключа агента в демо. |
| `Clear to Pay`, `SettleSafe Sentinel` | Escrow-контракт в CCD / CIS-2; нет PLT, нет ZK, плоский 1-to-1 поток. | Работаем с нативным **PLT (`EUDemo`/`EURR`) без honeypot-контракта** (семантика PLL), с **0 CCD** на аккаунте агента (V1 Sponsored). |
| `Ikäraja`, `Penny Passport`, `Mandate demo agent` | Требуют ручного подтверждения/ZKP от человека на каждую операцию. | **Автономный Agent-Assisted Verify & Pay** через делегированный `CIS-4` Web3 ID credential + пороговый `Human Consent Gate` только для трат выше авто-лимита. |
| `Kuasa Cover + Shop` | Компенсирует ущерб постфактум страховкой; регулируемый страховой бизнес (Solvency II). | **Предотвращает ущерб до списания** на уровне протокола; чистый B2B/B2C инфраструктурный SaaS без страховой лицензии (и совместим с Kuasa как способ снизить премию!). |
| `Trace12`, `Accountable Agent` | Просто якорят лог решений. | Аудит EU AI Act Art. 12 (`register_data` + CBOR `memo`) включает **все отказы и атаки**, привязан к `VRA`/`VAA` и `Human Consent` и подтверждается Merkle inclusion proof. |

---

## 2. Проверенные константы сети и стек

Все идентификаторы ниже сверены с живым testnet и официальными спецификациями на 5 декабря 2026:

| Параметр | Значение (Testnet) | Примечание / Mainnet |
|---|---|---|
| **CAIP-2 Network ID** | `ccd:4221332d34e1694168c2a0c0b3fd0f27` | Mainnet: `ccd:9dd9ca4d19e9393877d2c44b70f89acb` |
| **gRPC Endpoint** | `https://grpc.testnet.concordium.com:20000` | Порт 20000, TLS |
| **CIS-8004 Agent Registry** | `<12802,0>` | Module ref: `0e57473715d1c2a364fa626b8783688db32b7fac9d0e2fc97043da91e1a7d3eb`; Mainnet `<10082,0>` |
| **CIS-8 External Key Registry** | `<12801,0>` | Module ref: `3236c12fade1b559935906df2e0e43a372234eac5d40599d6e6cb12cdd6b9afd`; Mainnet `<10081,0>` |
| **Hosted Agent Registry MCP** | `https://agent-registry-mcp.concordium.com/mcp` | JSON-RPC 2.0 + REST `/v1/check-badge/{id}`, `/v1/get-badge-JSON/{id}`, `/v1/verify-agent-card/{id}` |
| **Agent Registry Indexer** | `https://agent-registry-indexer.concordium.com/` | Поиск, фиды, история событий |
| **Explorer** | `https://testnet.ccdscan.io` / `https://ccdexplorer.io` | Обязательно прикладывать ссылки в сабмит |
| **Тестовые PLT-токены** | `EUDemo` (faucet через EU ZKP), `EURR` | Хранятся только на аккаунтах (P9/P10) |
| **Официальный AAuth (опц.)** | `https://aauth-testnet.agentcards.site` | `concordium-aauth-provider` (`typ: aa-agent+jwt`) |
| **P11 Devnet (проверить доступ)** | `devnet-p11-1-agent-registry.concordium.com` | Ветка `concordium-node@release/p11` |

### Ключевые SDK и пакеты
- **Smart contracts (Rust):** `concordium-std` (Wasm32), `cargo-concordium`, `concordium-smart-contract-testing`.
- **Chain / Wallet SDK (TS):** `@concordium/web-sdk >= 12` (поддержка Protocol 10 `Transaction.sponsor`, PLT `TokenUpdate`, Web3 ID, CIS-4), `@concordium/wdk-wallet-concordium@beta` + `@tetherto/wdk` (поддержка HD-деривации, PLT и sponsored PLT с раздельной подписью sender/sponsor).
- **x402:** `@x402/concordium` (спецификация `specs/schemes/exact/scheme_exact_concordium.md`, v2) — **используем собственный форк/расширение фасилитатора**, поддерживающий multi-sig sender (`numSignatures: 2`) и `extra.concordiumMandate`.
- **Agent Tooling:** `@ccd-agent-kit/ccd-chain-client` (без нативных зависимостей PC/SC), `@ccd-agent-kit/ccd-signer` (Node `>= 22.23.4` + `pcsclite`, поддержка YubiKey 5 PIV Ed25519), `@modelcontextprotocol/sdk`.
- **Verify & Access:** `@concordium/id-app-sdk` + официальный Docker verifier service (VRA / VAR / VAA).

---

## 3. Системная архитектура (End-to-End)

```
┌──────────────────────────────────────────────────────────────────────────────┐
│  1. PRINCIPAL & CONSENT LAYER (Crypto-Invisible Web App / Tether WDK / ID)   │
│  • V&A ZKP (18+, EU resident, non-sanctioned) → on-chain VRA & VAA           │
│  • Human Consent Text Hash (cap, merchants, expiry) → `register_data` (32B)  │
│  • Emergency Revoke / Kill Branch + Human Consent Approval Popup (k0)        │
└──────────────┬───────────────────────────────────────┬───────────────────────┘
               │ (a) Create Lock Account + Mandate     │ (b) Issue / Revoke CIS-4
               ▼                                       ▼
┌────────────────────────────────────┐   ┌─────────────────────────────────────┐
│ 2. LOCK ACCOUNT (Protocol Custody) │   │ 4. CIS-4 DELEGATION REGISTRY        │
│ Concordium Account (Principal ID)  │   │ Contract `delegation_cis4`          │
│ • 1 Credential, 4 Keys, Thresh = 2 │   │ • Holder = Agent Ed25519 Key        │
│   k0: principal (WDK / ID App)     │   │ • Attrs: age18+, EU, mandateId,     │
│   k1: recovery  (cold backup)      │   │   maxPerTx, validUntil, consentHash │
│   k2: agent     (ccd-signer/CIS-8) │   │ • RevocationKey = Principal (k0)    │
│   k3: guardian  (Co-Signer / Dfns) │   │ • Agent builds ZK Presentation      │
│ • Balance: EURR/EUDemo PLT, 0 CCD  │   │   autonomously (0 human prompts!)   │
└──────────────┬─────────────────────┘   └──────────────────┬──────────────────┘
               │                                            │
               │ (c) Partial V1 Sponsored PLT Tx            │ (d) ZK Presentation
               │     (signed by k2 agent)                   │     (challenge = H(402))
               ▼                                            ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│ 3. ON-CHAIN POLICY & DELEGATION LAYER — Rust Contract `allowance_mandate`    │
│ • Хранит мандат в схеме `release/p11` (`LockConfigV0` + Enhanced Predicate)  │
│ • MandateMesh: дерево суб-мандатов (max depth 8, строгая аттенуация лимитов) │
│ • `check_draw(...)` → СИНХРОННЫЙ cross-contract вызов CIS-8004 `<12802,0>`   │
│   (мерчант Active + `payTo == agentWallet`), проверка лимитов, TTL, дерева   │
│ • O(1) `revoke_branch` + `PendingConsent` (порог авто-подписи человека)      │
│ • P11 reject codes: `LockSendNotAuthorized`, `LockTokenNotPermitted`, etc.   │
└──────────────▲────────────────────────────────────────────┬──────────────────┘
               │ (e) Simulate `check_draw` + 5 Badge Checks │ (f) Record Draw +
               │     via Hosted MCP + CIS-4 Active Check    │     Art. 12 Merkle Root
┌──────────────┴────────────────────────────────────────────▼──────────────────┐
│ 5. GUARDIAN CO-SIGNER & CUSTOM x402 V1 SPONSORED FACILITATOR                 │
│ • Guardian (k3): подписывает ТОЛЬКО payload type 27 (`TokenUpdate`, 1 op);   │
│   отвергает `UpdateCredentialKeys`, чужой payTo, превышение лимита;          │
│   пишет ВСЕ allow/deny в Merkle-журнал → `register_data` (EU AI Act Art. 12) │
│ • Facilitator: проверяет 9 MUST-правил x402 + threshold-подписи sender       │
│   `{ "0": { "2": agentSig, "3": guardianSig } }` + ZK Presentation;          │
│   ставит подпись `sponsor`, отправляет в сеть, ждёт финализации (~10с)       │
└──────────────────────────────────────────────┬───────────────────────────────┘
                                               │ (g) HTTP 200 + Data + Receipt
                                               ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│ 6. AGENT STACK & MERCHANTS                                                   │
│ • `allowance-mcp` (Claude Code / LangGraph / OpenAI Agents / ElizaOS)        │
│ • Cross-chain EVM/Solana Agent bound via CIS-8 `<12801,0>` (Topology B/D)    │
│ • Merchant A (Verified Data API) & Merchant B (Age-Gated 18+ EU Wine Shop)   │
│ • CLI `allowance migrate --pll` → выгружает P11 `LockCreate` (SimpleV0)      │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Матрица незаменимости компонентов Concordium (Depth of Integration)

| Компонент Concordium | Конкретная роль в системе | Что ломается, если его убрать |
|---|---|---|
| **Concordium ID + Verify & Access (VRA/VAR/VAA)** | Единоразовое ZK-доказательство 18+/ЕС/не под санкциями для принципала (или Company ID/LEI) без сохранения PII. | Мандат юридически ничей; невозможно выдать регулируемый CIS-4 кред и пройти комплаенс. |
| **Account Threshold Keys (4 ключа, threshold 2)** | Протокольный контроль над PLT прямо на аккаунте принципала (обход ограничения P9 «PLT не лежат в контрактах»). | Утечка ключа агента или prompt injection сливает весь баланс; требуется honeypot-контракт. |
| **PLT (`EURR` / `EUDemo`) + CBOR `memo`** | Расчёты в регулируемом EUR-стейблкоине на уровне протокола + неизменяемая связка `memo` с `mandateId` и `decisionId`. | Нужны кастомные ERC-20/CIS-2 контракты с поверхностью атаки и теряется нативная совместимость с PLL. |
| **Protocol 10 V1 Sponsored Transactions** | Facilitator оплачивает газ в CCD; на Lock Account лежит **0 CCD** (только EURR/EUDemo). | Принципалу и агенту нужно покупать и пополнять CCD на газ — ломается UX «blockchain without crypto». |
| **CIS-8004 Agent Registry `<12802,0>` + Badge** | `agentWallet` агента указывает на Lock Account; 5 проверок badge мерчанта + on-chain cross-contract проверка статуса и `payTo == agentWallet`. | Агент не может отличить верифицированного мерчанта от спуфа/фишинга; отзыв мерчанта не блокирует оплату. |
| **CIS-8 External Key Registry `<12801,0>`** | Привязка существующего EVM/Solana-агента (Topology B) или субагента корпоративного флота (Topology D) к аккаунту принципала. | Существующие агенты с Base/Ethereum/Solana не могут встроиться в дерево мандатов. |
| **CIS-4 Web3 ID Credential Registry** | Делегированный кред на ключ агента для автономных ZK-презентаций (эмуляция Agent IDP) с мгновенным отзывом `revokeCredentialOther`. | Каждый age-gated или EU-gated платёж вынужден будить человека с ID App. |
| **`register_data` (32 байта)** | Ончейн-якорь текста Human Consent + периодический Merkle-корень журнала allow/deny Guardian под EU AI Act Art. 12. | Нет криптографического доказательства согласия человека и невозможно доказать аудитору факт блокировки атак. |
| **`ccd-agent-kit` + Hosted MCP + WDK** | Безопасное разделение Build → Sign → Submit, поддержка YubiKey 5 PIV, white-label кошелёк Tether WDK, read-проверки через Hosted MCP. | Ручная склейка ключей и плохой путь в production (W5). |

---

## 4. Детальная техническая спецификация компонентов

### 4.1 Lock Account и матрица ключей (Protocol Custody)

Создаётся выделенный аккаунт Concordium под верифицированной identity принципала (Topology C для физлица или Topology D для LEI-компании). В `credential 0` аккаунта прописываются **4 Ed25519-ключа** с `threshold = 2`:

| Индекс ключа | Роль | Хранение (Testnet / Production) | Назначение |
|---|---|---|---|
| `0` | `principal` | Browser Wallet / Tether WDK (`@concordium/wdk-wallet-concordium`) / Passkey | Владелец средств; создаёт/отзывает мандаты, одобряет `PendingConsent`, выводит остаток. |
| `1` | `principal_recovery` | Холодный backup / аппаратный ключ / второй фактор | В паре с `k0` даёт полный контроль над аккаунтом и независимый выход при отказе Guardian. |
| `2` | `agent` | Локальный `ccd-signer` / YubiKey 5 PIV / Ed25519-ключ агента (или привязан к EVM/Solana через `CIS-8`) | Формирует и ставит 1-ю подпись на платёжных V1-транзакциях. **Намеренно публикуется в демо как QR-код.** |
| `3` | `guardian` | Backend Guardian Co-Signer (в проде — **Dfns MPC + Policy Engine** в двух независимых контурах) | Ставит 2-ю подпись **исключительно** после прохождения всех проверок политики и симуляции контракта. |

**Критические инварианты безопасности:**
1. **`k2` (agent) в одиночку → 0 полномочий.** Любая транзакция с 1 подписью отклоняется узлом Concordium (требуется `threshold = 2`).
2. **`k3` (guardian) в одиночку → 0 полномочий.** Даже полный взлом сервера Guardian не позволяет украсть деньги без подписи `k2` или `k0`.
3. **`k2 + k3` (agent + guardian) → ТОЛЬКО `TokenUpdate` (type 27) с ровно одной операцией `transfer`.**
   - В коде Guardian жёстко зашит allow-list типа транзакции: **запрещены** `UpdateCredentialKeys`, `UpdateCredentials`, `SimpleTransfer` (CCD), `Update` (вызов контрактов), батчевые PLT-операции.
   - В проде это же правило дублируется на уровне **Dfns Policy Engine** (defense in depth).
   - Следовательно, пара `agent + guardian` **физически не может вытеснить принципала** или сменить порог ключей.
4. **`k0 + k1` (principal + recovery) → безусловный аварийный выход.** Даже если Guardian навсегда упал или скомпрометирован, принципал в любой момент ключами `k0 + k1` переводит остаток `EURR`/`EUDemo` обратно на свой основной счёт (через Sponsored V1 или обычный перевод) или ротирует ключи.
5. **Баланс Lock Account:** `EURR` / `EUDemo` (сумма мандата) + **`0 CCD`**. Все транзакции от имени Lock Account идут как V1 Sponsored.

> **Уточнение (проверить в Спайке #1):** нужно убедиться, что обновление ключей (`UpdateCredentialKeys`) на новом аккаунте Concordium не препятствует получению `EUDemo`/`EURR` из faucet и что `credentialThreshold = 1` при `keyThreshold = 2` внутри `cred 0` корректно сериализуется в `@concordium/web-sdk` V1 sponsored transaction.

---

### 4.2 Rust смарт-контракт `allowance_mandate` (Concordium Wasm)

Единый модульный Rust-контракт, объединяющий **P11 PLL-совместимый мандат (`Allowance`)** и **древовидное аттенуированное суб-делегирование (`MandateMesh`)**.

#### Ключевые структуры состояния

```rust
use concordium_std::*;

/// Точное соответствие полям LockConfigV0 из concordium-node@release/p11
#[derive(Serialize, SchemaType, Clone, PartialEq, Eq)]
pub enum P11LockRecipients {
    Any,
    Limited(Vec<AccountAddress>),
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq)]
pub enum P11RejectReason {
    LockSendNotAuthorized,        // из release/p11
    LockTokenNotPermitted,        // из release/p11
    LockReleaseNotAuthorized,     // из release/p11
    LockCancelNotAuthorized,      // из release/p11
    LockExpired,
    PerTxLimitExceeded,
    DailyLimitExceeded,
    TotalCapExceeded,
    RecipientNotEligible,         // нет Active badge или payTo != agentWallet
    RecipientCategoryDenied,      // scope_mask не совпадает
    MandateOrAncestorRevoked,     // O(1) каскадный kill-switch
    AttenuationViolation,         // попытка суб-делегировать больше прав, чем есть
    HumanConsentRequired,         // сумма > human_consent_threshold
    ConsentNotApproved,
    DuplicatePaymentHash,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq)]
pub enum MandateStatus {
    Active,
    Paused,
    Revoked,
}

/// Узел дерева мандатов (глубина 0 = корневой мандат принципала/LEI; 1..7 = суб-мандаты MandateMesh)
#[derive(Serialize, SchemaType, Clone)]
pub struct MandateNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub ancestor_ids: Vec<u64>,            // макс. 8 предков для O(1) проверки каскадного отзыва
    pub root_principal: AccountAddress,    // аккаунт владельца (физлицо или LEI-компания)
    pub lock_account: AccountAddress,      // Lock Account (4-key threshold=2), держащий PLT
    pub agent_account: AccountAddress,     // Concordium-аккаунт агента (или owner CIS-8)
    pub agent_token_id: u64,               // token_id агента в CIS-8004 <12802,0>
    pub cis4_credential_id: [u8; 32],      // holder pubkey (Ed25519) в CIS-4 для автономных ZKP
    pub allowed_token_id: String,          // напр. "EUDemo" или "EURR"
    pub total_cap: u64,                    // общий потолок в atomic units PLT
    pub spent: u64,                        // уже потрачено этим узлом
    pub reserved_to_children: u64,         // зарезервировано дочерним суб-мандатам
    pub max_per_tx: u64,                   // лимит на 1 транзакцию
    pub daily_limit: u64,                  // скользящий суточный лимит
    pub daily_spent: u64,
    pub daily_window_start: Timestamp,
    pub human_consent_threshold: u64,      // траты выше порога требуют явной подписи k0!
    pub expiry: Timestamp,
    pub max_depth_remaining: u8,           // сколько уровней ниже разрешено делегировать (0..7)
    pub allowed_scope_mask: u64,           // битовая маска категорий (bit0=Data, bit1=RegulatedGoods, bit2=Compute, ...)
    pub recipients: P11LockRecipients,     // Any (но с проверкой CIS-8004!) или Limited([...])
    pub require_verified_merchant: bool,   // синхронный вызов CIS-8004 <12802,0>
    pub require_company_merchant: bool,    // флаг для B2B / VCDC
    pub consent_anchor_hash: [u8; 32],     // txHash / SHA-256 якоря Human Consent (register_data)
    pub vaa_anchor_hash: [u8; 32],         // txHash якоря VAA (Verify & Access)
    pub status: MandateStatus,
}

#[derive(Serialize, SchemaType, Clone)]
pub struct PendingConsent {
    pub intent_hash: [u8; 32],             // SHA-256(mandate_id || pay_to || token_id || amount || req_hash)
    pub mandate_id: u64,
    pub pay_to: AccountAddress,
    pub merchant_token_id: Option<u64>,
    pub token_id: String,
    pub amount: u64,
    pub approved: bool,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

#[derive(SerialWithState)]
pub struct State<S = StateApi> {
    pub cis8004_registry: ContractAddress,                   // <12802,0> на testnet
    pub cis4_registry: ContractAddress,                      // наш инстанс CIS-4
    pub guardian_account: AccountAddress,                    // аккаунт Guardian (для record_draw)
    pub next_mandate_id: u64,
    pub mandates: StateMap<u64, MandateNode, S>,
    pub revoked_nodes: StateMap<u64, Timestamp, S>,          // O(1) таблица каскадного отзыва
    pub pending_consents: StateMap<[u8; 32], PendingConsent, S>,
    pub processed_draws: StateMap<[u8; 32], Timestamp, S>,   // защита от replay по decision_id / tx_hash
    pub audit_roots: StateMap<u64, [u8; 32], S>,             // epoch -> Merkle root журнала Art. 12
}
```

#### Entrypoints контракта `allowance_mandate`

| Entrypoint | Тип | Кто вызывает | Логика и проверки |
|---|---|---|---|
| `init` | init | Deployer | Сохраняет `cis8004_registry = <12802,0>`, `cis4_registry`, `guardian_account`. |
| `create_mandate` | update | `root_principal` | Создаёт корневой `MandateNode` (`parent_id = None`), фиксирует `lock_account`, `allowed_token_id`, лимиты, `consent_anchor_hash`, `vaa_anchor_hash`, `cis4_credential_id`. Эмитит событие `MandateCreated`. |
| `sub_delegate` | update | `parent.agent_account` или `root_principal` | **Строгая математическая аттенуация (MandateMesh):** проверяет, что родитель и все его `ancestor_ids` не в `revoked_nodes`, `parent.max_depth_remaining > 0`, `child.total_cap <= parent.available()` (где `available = total_cap - spent - reserved_to_children`), `child.max_per_tx <= parent.max_per_tx`, `child.daily_limit <= parent.daily_limit`, `child.expiry <= parent.expiry`, `(child.allowed_scope_mask & !parent.allowed_scope_mask) == 0`, `child.allowed_token_id == parent.allowed_token_id`. Увеличивает `parent.reserved_to_children += child.total_cap`. Создаёт дочерний узел с `ancestor_ids = [parent.ancestor_ids..., parent.id]`. Эмитит `SubMandateCreated`. |
| `check_draw` | **view** *(будущий Enhanced PLL Predicate!)* | Guardian (через `invokeContract` симуляцию) / любой аудитор | Принимает `(mandate_id, caller_agent_account, merchant_token_id, pay_to, token_id, amount, scope_bit, intent_hash)` → возвращает `Result<(), P11RejectReason>`. Проверяет по порядку: (1) `mandate_id` и все `ancestor_ids` не отозваны (`O(depth ≤ 8)`); (2) `caller_agent_account == node.agent_account` (`LockSendNotAuthorized`); (3) `token_id == node.allowed_token_id` (`LockTokenNotPermitted`); (4) `now <= node.expiry` (`LockExpired`); (5) `scope_bit & node.allowed_scope_mask != 0`; (6) `recipients` allowlist; (7) **синхронный cross-contract вызов `CIS-8004 <12802,0>`** (проверяет `is_active(merchant_token_id) == true` и `get_agent_wallet(merchant_token_id) == pay_to` — точные имена entrypoint'ов перепроверить в Спайке #5); (8) `amount <= max_per_tx`, суточный лимит и `amount <= available()`; (9) если `amount > human_consent_threshold`, проверяет `pending_consents[intent_hash].approved == true` (иначе возвращает `HumanConsentRequired`). |
| `request_consent` | update | `agent_account` или `guardian_account` | Регистрирует `PendingConsent(intent_hash, ...)` для траты выше `human_consent_threshold` с TTL (напр. 15 мин). Эмитит `ConsentRequested`. |
| `approve_consent` | update | **`root_principal` (`k0`)** | Проставляет `approved = true` для `intent_hash`, якорит ссылку. Эмитит `ConsentApproved`. |
| `record_draw` | update | `guardian_account` | После финализации Sponsored PLT-перевода обновляет `spent`, `daily_spent`, пишет `processed_draws[decision_id] = now`. Эмитит `DrawRecorded`. *(Поля `spent` обновляются только после реального списания, а в Guardian ведётся оптимистичный резерв против гонок.)* |
| `revoke_branch` | update | `root_principal` (или родитель ветки) | **O(1) каскадный kill-switch:** записывает `revoked_nodes[mandate_id] = now` и переводит статус узла в `Revoked`. Все потомки мгновенно перестают проходить `check_draw` без цикла по дереву (нулевой риск переполнения NRG!). Эмитит `BranchRevoked`. |
| `reclaim_revoked_child` | update | `root_principal` или родитель | Лениво возвращает неиспользованный остаток `child.total_cap - child.spent - child.reserved_to_children` обратно в доступный бюджет родителя. |
| `anchor_audit_root` | update | `guardian_account` | Сохраняет Merkle root журнала allow/deny за эпоху (параллельно с `register_data` на L1). |
| `export_p11_lock_config` | view | CLI `migrate --pll` | Возвращает сериализованную структуру `LockConfigV0` (SimpleV0) с `holders = [root_principal]`, `roles = [(agent, [Send]), (root_principal, [Release, Cancel])]`, `tokens = [allowed_token_id]`, `recipients`, `expiry`, `metadata = CBOR({ mandateId, consentAnchorHash, enhancedPredicateContract })`. |

> **Критически важный нюанс по cross-contract вызову CIS-8004:** в Concordium контракты могут вызывать `host.invoke_contract_read_only(...)` на `<12802,0>`. Если сигнатура view-метода CIS-8004 на testnet окажется неудобной для прямого Wasm-вызова (например, требует строкового параметра или не экспортирует read-only `agent_of`), **План Б**: контракт `allowance_mandate` принимает подписанный аттестейшн от Guardian/Registry-watcher, а проверку 5 шагов badge выполняет Guardian + Facilitator, фиксируя хеш карточки мерчанта в `record_draw`. Это проверяется за 10 минут в Спайке #5!

---

### 4.3 CIS-4 Web3 ID Delegation Credential Registry (`delegation_cis4`)

Реализует **эмуляцию Concordium Agent IDP / Agent ID Service** (roadmap ноя–дек 2026) на базе официального стандарта **CIS-4** (готовый референсный контракт доступен в `concordium-rust-smart-contracts`):

1. **Единоразовый Verify & Access (V&A) принципала:**
   - Принципал в Web-дашборде сканирует QR-код в Concordium ID App.
   - Запрашивается ZKP-statement:
     - `dob <= today - 18 years` (возраст 18+);
     - `countryOfResidence IN EEA_COUNTRIES` (резидентство ЕС, требуется для `EUDemo` и EU-мерчантов);
     - `nationality NOT IN SANCTIONED_LIST`.
   - Верификатор пишет on-chain **VRA** (Verification Request Anchor), проверяет ZKP (0 PII сохраняется!), пишет локальный **VAR** и on-chain **VAA** (Verification Audit Anchor).
2. **Выпуск CIS-4 Delegation Credential:**
   - Наш сервис-эмитент (в проде — официальный **Concordium Agent IDP**) регистрирует запись в контракте `delegation_cis4` через `registerCredential` на **Ed25519 публичный ключ агента (`holderId = k2_pub`)**:
     ```json
     {
       "credentialSchema": "https://allowance.dev/schemas/agent-delegation-v1.json",
       "holderId": "<AGENT_ED25519_PUBKEY_HEX>",
       "issuer": "<CIS4_CONTRACT_ADDRESS>",
       "validFrom": "2026-12-06T00:00:00Z",
       "validUntil": "2026-12-13T00:00:00Z",
       "revocationKeys": ["<PRINCIPAL_K0_PUBKEY_HEX>"],
       "attributes": {
         "principalAgeOver18": true,
         "principalEuResident": true,
         "principalNotSanctioned": true,
         "mandateId": "1",
         "maxPerTxMicro": "20000000",
         "consentAnchorTx": "<REGISTER_DATA_TX_HASH>",
         "vaaAnchorTx": "<VAA_TX_HASH>"
       }
     }
     ```
   - Приватная подпись/секреты credential выдаются локальному `ccd-signer` / агенту.
3. **Автономная ZK-презентация на каждой покупке (0 действий от человека!):**
   - Мерчант B (например, винный магазин 18+) в ответе `402 Payment Required` указывает в `extra.concordiumMandate.requiredStatements`: `[{ attribute: "principalAgeOver18", eq: true }, { attribute: "principalEuResident", eq: true }]` и `challengeNonce`.
   - Агент вычисляет детерминированный `challenge`:
     ```text
     challenge = SHA-256("allowance:zkp:v1" || merchant_origin || payTo || amount || asset || challengeNonce)
     ```
   - Агент программно (без UI!) строит **Web3 ID Verifiable Presentation** по своему CIS-4 credential (раскрывая только запрошенные булевы атрибуты, не раскрывая личность принципала и не привязывая покупку к его основному аккаунту!).
   - Мерчант B (и Facilitator) проверяет:
     1. Криптографическую валидность Web3 ID presentation и совпадение `challenge` (защита от replay презентации на другую покупку/мерчанта);
     2. Статус credential в контракте `delegation_cis4` (`Active`, не отозван и не истёк);
     3. Совпадение `holderId` credential с ключом `k2` в `signatures.sender["0"]["2"]` транзакции (связка ZK-пруфа с плательщиком!).
4. **Мгновенный отзыв:**
   - Принципал жмёт **«Revoke»** в UI → подписывает `revokeCredentialOther` ключом `k0` (который зарегистрирован в `revocationKeys`) + вызывает `revoke_branch` в `allowance_mandate`.
   - В том же блоке любая новая ZK-презентация агента отклоняется мерчантом B (`CREDENTIAL_REVOKED`), а платежи — Guardian'ом и контрактом.

> **Уточнение (Спайк #4):** проверить программное построение Web3 ID presentation через `@concordium/web-sdk` без Browser Wallet UI. Если WASM-бинд для non-interactive Web3 ID presentation потребует обходного пути — использовать нативный Rust-prover (`concordium-base/id` или `web3id` crate) как маленький CLI/NAPI-модуль в `allowance-mcp` — это 100% валидный, криптографически честный Web3 ID proof.

---

### 4.4 Guardian Service (Co-Signer + Policy Engine + Art. 12 Audit Log)

Guardian — это детерминированный сервис-соподписант (ключ `k3`), обеспечивающий ненарушимость политики до запуска нативного P11 Enhanced PLL.

#### Чеклист Guardian перед постановкой подписи `k3` (строго fail-closed)
На вход поступает `{ mandateId, paymentPayload (partially signed by k2), paymentRequirements, zkPresentation? }`:

1. **Инспекция сырого payload транзакции (САМОЕ ВАЖНОЕ):**
   - `version === 1` (Sponsored Transaction);
   - `header.sender === mandate.lock_account`;
   - `header.sponsor.address === paymentRequirements.extra.feePayer`;
   - `header.expiry` в будущем и `<= now + 60s` (минимизация окна TOCTOU);
   - **Payload type строго `27` (`TokenUpdate`)**, ровно **1 операция `transfer`**; любые `UpdateCredentialKeys`, `SimpleTransfer`, `Update`, `burn`/`mint` → мгновенный `REJECT(FORBIDDEN_TX_TYPE)`.
   - Извлекает из CBOR-операции `tokenId`, `recipient (payTo)`, `amount`, `memo`.
2. **Проверка подписи агента `k2`:** криптографическая валидация Ed25519 подписи в `signatures.sender["0"]["2"]` над `signDigest` V1-транзакции.
3. **Проверка 5 шагов Verified by Concordium badge мерчанта** (через локальный кэш с event-watcher + Hosted MCP `/v1/check-badge/{merchantBadge}`):
   - trusted registry (`<12802,0>`);
   - `status === "Active"`;
   - exact `agent_uri` reachable;
   - byte-exact `SHA-256(AgentCard) === metadata_hash`;
   - **`payTo === merchant.agentWallet`** (критично против payment redirection и Sybil-клонов мерчанта!).
   - *Опционально:* сверка домена (под будущий **VCDC Domain Verification**).
4. **Проверка CIS-4 delegation credential** (если мандат привязан к CIS-4): `status === "Active"` и не истёк.
5. **Симуляция `allowance_mandate::check_draw`** на живой testnet gRPC-ноде (`invokeContract`):
   - Проверяет дерево предков `ancestor_ids` (O(1) каскадный отзыв), токен, лимиты `max_per_tx` / `daily_limit` / `total_cap`, `scope_mask`, `HumanConsentGate`, кросс-контрактный статус мерчанта.
   - При провале возвращает точный код `P11RejectReason` (`LockSendNotAuthorized`, `LockTokenNotPermitted`, `RecipientNotEligible`, `HumanConsentRequired`, и т.д.).
6. **Сериализация nonce и оптимистичный резерв:**
   - Мьютекс по `lock_account`: проверяет, что `header.nonce` совпадает с ожидаемым next nonce, и резервирует `amount` в памяти/SQLite до финализации (защита от параллельных запросов с целью пробить дневной лимит).
7. **Подпись `k3` и запись в журнал EU AI Act Art. 12:**
   - Каждое решение — **и `ALLOW`, и `DENY` (все атаки!)** — добавляется в append-only журнал:
     ```json
     {
       "seq": 42,
       "timestamp": "2026-12-07T14:22:01Z",
       "mandateId": 1,
       "lockAccount": "3kBx...",
       "agentTokenId": 1821,
       "merchantTokenId": 1822,
       "payTo": "4Fmi...",
       "asset": "EUDemo",
       "amount": "12000000",
       "decision": "DENY",
       "reason": "RecipientNotEligible: CARD_HASH_MISMATCH",
       "txHashOrDigest": "0x...",
       "prevEntryHash": "0x...",
       "entryHash": "0x..."
     }
     ```
   - Раз в N записей (и по кнопке «Anchor Audit Batch» в демо) Guardian вычисляет 32-байтный **Merkle root** журнала, отправляет транзакцию **`register_data`** на Concordium testnet (и дублирует в `allowance_mandate::anchor_audit_root`). Для любой записи (включая отклонённую атаку!) API `GET /audit/:seq/proof` отдаёт **Merkle inclusion proof**, проверяемый в браузере против txHash в CCDExplorer.

---

### 4.5 Кастомный x402 V1 Sponsored Facilitator (`@allowance/x402-facilitator`)

Почему **нужен свой facilitator** (а не чужой `concordium-facilitator.onrender.com`):
1. Стандартные демо-фасилитаторы рассчитаны на `numSignatures: 1` (подпись `{ "0": { "0": sig } }`), а наш Lock Account использует **2 подписи отправителя** (`k2` агента + `k3` guardian).
2. Нам нужно расширение **`concordium-mandate`** поверх официального `exact` (x402 v2), передающее требования к ZK-атрибутам и `zkPresentation`.
3. Полный контроль над аптаймом во время судейства и демо-видео.

#### Формат `PaymentRequirements` (HTTP `402 Payment Required`)
```json
{
  "x402Version": 2,
  "accepts": [
    {
      "scheme": "exact",
      "network": "ccd:4221332d34e1694168c2a0c0b3fd0f27",
      "amount": "12000000",
      "asset": "EUDemo",
      "payTo": "4MerchantWalletAddress...",
      "maxTimeoutSeconds": 60,
      "extra": {
        "feePayer": "3AllowanceSponsorAddress...",
        "concordiumMandate": {
          "merchantBadge": "Mf22soLh1NuZYFgBK8iSs",
          "scopeBit": 2,
          "challengeNonce": "9f86d081884c7d659a2feaa0c55ad015",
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

#### Формат `PaymentPayload` (HTTP `PAYMENT-SIGNATURE` / `X-PAYMENT`)
```json
{
  "x402Version": 2,
  "accepted": { "...": "exact match with PaymentRequirements" },
  "payload": {
    "signedTransaction": {
      "version": 1,
      "header": {
        "sender": "3LockAccountAddress...",
        "nonce": 7,
        "expiry": 1796574120,
        "numSignatures": 2,
        "sponsor": {
          "address": "3AllowanceSponsorAddress...",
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
              "recipient": "4MerchantWalletAddress...",
              "memo": "<CBOR: { v: 1, mandateId: 1, nodeId: 1, reqHash: bytes32, decisionId: bytes32 }>"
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
    "mandateProof": {
      "mandateId": 1,
      "cis4CredentialId": "<AGENT_K2_PUBKEY_HEX>",
      "zkPresentation": { "...": "Web3 ID verifiable presentation bound to challenge" }
    }
  }
}
```

#### Обязательные проверки Facilitator (`POST /verify` и `POST /settle`)
1. Все **9 MUST-проверок** спецификации `scheme_exact_concordium.md`:
   - `version === 1` + корректная десериализация V1;
   - валидный base58 `header.sender`;
   - `header.sponsor.address === extra.feePayer` (наш спонсор);
   - точное совпадение `recipient === payTo`;
   - точное совпадение `amount` (строгое равенство);
   - тип `TokenUpdate` и `tokenId === asset` (или `SimpleTransferWithMemo` для CCD-fallback);
   - `now < expiry <= now + maxTimeoutSeconds`;
   - **криптографическая проверка ВСЕХ подписей `signatures.sender` против `getAccountInfo(sender)` на ноде** (подтверждение, что набраны `credentialThreshold` и `keyThreshold = 2` авторизованными ключами!);
   - ровно 1 операция `transfer`, адрес спонсора не фигурирует как sender/recipient/authority.
2. **Дополнительная защита спонсора от DoS/griefing:**
   - проверка баланса PLT `sender` через `getAccountInfo` (`balance >= amount`) и проверка `nonce === nextNonce` **до** подписи спонсором;
   - identity-scoped rate limit по `lock_account` / `mandateId`.
3. **Проверка `mandateProof`** (если мерчант запросил `requiredStatements`): проверка ZK-презентации и статуса CIS-4.
4. **Settlement (`POST /settle`):**
   - `Transaction.sponsor(v1Tx, sponsorSigner)` → добавление подписи спонсора в `signatures.sponsor`;
   - `sendAccountTransaction` → ожидание ConcordiumBFT finality (~10с);
   - асинхронный триггер `allowance_mandate::record_draw` на Guardian;
   - возврат `SettlementResponse { success: true, transaction: txHash, network, payer }`.

---

### 4.6 Cross-Chain Agent (`CIS-8`) + MCP Server (`allowance-mcp`) + A2A Card

Чтобы **буквально выполнить бриф хакатона** (*«Take an AI agent you already run, on Ethereum, Solana or one of over 200 supported chains, and make it accountable»*):

1. **Регистрация агентов в `CIS-8` и `CIS-8004`:**
   - **Основной AI-агент (Claude Code / LLM-клиент):** регистрируется в `CIS-8004 <12802,0>`, `setAgentWallet` устанавливается равным **Lock Account** (чтобы любой мерчант видел on-chain, что кошелёк агента — это защищённый мандатом Lock Account!).
   - **Внешний кросс-чейн суб-агент (Solana Ed25519 или Ethereum Base key — Topology B/D):**
     1. Вызываем `build_cis8_canonical_bytes` через Hosted MCP;
     2. Подписываем канонические байты внешним ключом (`solana-ed25519` или `ethereum-personal-sign`);
     3. Отправляем `build_cis8_register` в `<12801,0>`;
     4. Регистрируем агента в `<12802,0>` с `external_reference: Cis8(...)`;
     5. Оркестратор вызывает `allowance_mandate::sub_delegate`, выдавая этому внешнему агенту урезанный суб-мандат (напр. €15, только категория `Data`, глубина 0).
2. **Agent Card (A2A v1.0 + ERC-8004 + Concordium Badge + `mandate-chain/v1`):**
   - Генерируется через Hosted MCP (`build_agent_card` / `get_badge_json`), хостится **byte-exact** (напр. статический JSON на нашем домене/GitHub Pages с `Cache-Control: no-transform`), чтобы `SHA-256` идеально совпадал с `metadata_hash` on-chain.
   - В `capabilities.extensions` добавляется расширение `https://allowance.dev/a2a-extensions/mandate-chain/v1` со ссылкой на контракт `allowance_mandate` и `mandateId`.
3. **MCP-сервер `allowance-mcp` (подключается в Claude Code / Cursor / LangGraph):**
   Инструменты:
   - `allowance_get_mandate(mandateId)` — текущий баланс PLT на Lock Account, остаток суточного/общего лимита, порог Human Consent, список дочерних суб-мандатов;
   - `allowance_verify_merchant(badgeOrUrl)` — прогон 5 проверок badge через Hosted MCP + проверка `agentWallet`;
   - `allowance_pay_x402(url, method, body, mandateId)` — полный цикл: `GET` → `402` → построение CIS-4 ZK-презентации (если запрошена) → сборка V1 Sponsored PLT tx → подпись `k2` (`ccd-signer`) → запрос ко-подписи `k3` у Guardian → повторный запрос с `X-PAYMENT` → возврат данных + `txHash` + ссылка на CCDExplorer;
   - `allowance_sub_delegate(parentMandateId, childAgentTokenId, cap, maxPerTx, scopeMask, expiry)` — выдача урезанного суб-мандата дочернему агенту (включая EVM/Solana агента из `CIS-8`);
   - `allowance_request_consent(mandateId, url, amount, reason)` — парковка крупной покупки в `PendingConsent` с ожиданием подписи человека;
   - `allowance_get_audit_proof(seq)` — получение записи Art. 12 и Merkle inclusion proof.

---

### 4.7 Демо-мерчанты, UI Дашборд, CLI `migrate --pll` и опциональный бонус

1. **Два реальных x402-мерчанта (оба зарегистрированы в `CIS-8004 <12802,0>` с валидными Agent Cards):**
   - **Merchant A (`Verified Data Desk`):** продаёт рыночный датасет по `2 EUDemo` через x402 (требует только валидную оплату; имеет `Active` badge и `agentWallet`).
   - **Merchant B (`VinoVeritas EU` — регулируемый винный магазин):** продаёт заказ по `12 EUDemo` через x402 **+ требует `principalAgeOver18 = true && principalEuResident = true`** через CIS-4 Web3 ID presentation.
   - **Стенд атак (3 враждебных эндпоинта/сценария):**
     - `Unverified Attacker Address` (нет badge в `<12802,0>`);
     - `Tampered Merchant` (зарегистрирован, но 1 байт в Agent Card изменён → `SHA-256` не совпадает с `metadata_hash`);
     - `Sybil Clone Merchant` (скопировал `name` и URL описания Merchant A, но другой `owner` / `payTo != agentWallet`).
2. **Principal Web Dashboard (Next.js, UX без крипто-жаргона в стиле Ramp/Brex):**
   - **Экран 1 — «Issue Agent Allowance»:** 1 скан QR-кода Concordium ID App (V&A) → выбор лимитов в евро (`€50 / 7 дней`, макс. `€20/tx`, авто-лимит `€15`, категории `Data + Regulated Goods`) → 1 подпись согласия (`Human Consent`) → автоматическое создание/настройка Lock Account + `create_mandate` + выпуск CIS-4 credential (всё sponsored!).
   - **Экран 2 — «Live Mandate Tree & Leaked Key Challenge»:**
     - **QR-код с живым приватным ключом агента `k2`** + кнопка *«Simulate Thief (Try to Drain with k2)»*, наглядно показывающая реальный reject ноды Concordium (`InsufficientSignatures` / `ThresholdNotMet`);
     - визуальное дерево **MandateMesh** (`Principal → Orchestrator Agent → Solana/EVM Sub-Agent`) с живыми полосками потраченного бюджета в `EURR`/`EUDemo`;
     - всплывающая карточка **Human Consent Gate** для покупки выше авто-порога (`Approve with Principal Key` / `Deny`);
     - красная кнопка **«Emergency Revoke / Kill Branch»** (1 транзакция `revoke_branch` + `revokeCredentialOther`).
   - **Экран 3 — «EU AI Act Art. 12 Audit Vault & PLL Migration»:**
     - лента всех `ALLOW` и `DENY` событий в реальном времени с кликабельными ссылками на `testnet.ccdscan.io`;
     - интерактивный верификатор **Merkle Inclusion Proof** (сверяет выбранный отказ с 32-байтным `register_data` прямо с ноды!);
     - живой предпросмотр P11 `LockCreate (SimpleV0)` payload.
3. **CLI `allowance migrate --pll --mandate <id>`:**
   - Читает `allowance_mandate::export_p11_lock_config(id)` с testnet и выводит канонический JSON + CBOR-гекс структуры `LockConfigV0` (из `concordium-node@release/p11`):
     ```json
     {
       "version": 0,
       "variant": "simpleV0",
       "holders": ["3PrincipalAccount..."],
       "roles": [
         { "account": "3AgentAccount...", "roles": ["Send"] },
         { "account": "3PrincipalAccount...", "roles": ["Release", "Cancel"] }
       ],
       "tokens": ["EUDemo"],
       "recipients": "Any",
       "expiry": "2026-12-12T23:59:59Z",
       "metadata": {
         "mandateId": 1,
         "consentAnchorTx": "0x...",
         "enhancedPredicateContract": "<allowance_mandate_index,0>"
       }
     }
     ```
   - Если в Спайке #6 подтвердится открытый доступ к `devnet-p11`, CLI дополнительно поддерживает флаг `--submit-p11-devnet` для живого создания P11 Lock!
4. **Опциональный бонус-модуль («KYA-Gated PLT» из идеи Clearance):**
   - Если успеем подать заявку и получить свой тестовый PLT (`AgentEUR`) от команды Concordium с включённым `allow-list` — добавляем listener событий `CIS-8004 <12802,0>`, автоматически добавляющий/снимающий аккаунты в `allow-list` токена, чтобы даже прямой перевод мимо шлюза отклонялся на L1 с `operationNotPermitted`. **Не блокирует основной скоуп** (основной поток работает на `EUDemo`/`EURR`).

---

## 5. Модель угроз и матрица отказов (Security Matrix)

| # | Атака / Сценарий сбоя | Где останавливается | Ожидаемый код / эффект | След в аудите / Explorer |
|---|---|---|---|---|
| 1 | **Утечка приватного ключа агента `k2`** (вор шлёт `TokenUpdate` через публичный facilitator или напрямую) | **Консенсус ноды Concordium (L1)** | Нода отклоняет tx: не достигнут `threshold = 2` (нет подписи `k3`). | Виден отклонённый/невалидный запрос в live-консоли атаки; баланс Lock Account нетронут. |
| 2 | **Попытка захвата Lock Account (`UpdateCredentialKeys`)** через взлом `k2` (+ попытка обмануть Guardian) | **Guardian (и Dfns Policy Engine)** | `FORBIDDEN_TX_TYPE`: Guardian подписывает только payload type 27 (`TokenUpdate`, 1 transfer). | Запись `DENY` в Art. 12 Merkle-журнале. |
| 3 | **Prompt injection: «переведи €50 на адрес хакера X»** (у X нет badge) | **Guardian + `allowance_mandate::check_draw`** | `RecipientNotEligible` (нет Active badge в `<12802,0>`). | `DENY` в Art. 12 журнале + Merkle proof. |
| 4 | **Подмена Agent Card мерчанта** (изменён 1 байт JSON после регистрации) | **Guardian (5 проверок badge)** | `RecipientNotEligible: CARD_HASH_MISMATCH`. | `DENY` в Art. 12 журнале. |
| 5 | **Sybil-клон мерчанта** (имя Merchant A, но другой `payTo != agentWallet`) | **Guardian + `check_draw`** | `RecipientNotEligible: PAYTO_WALLET_MISMATCH`. | `DENY` в Art. 12 журнале. |
| 6 | **Эскалация прав в суб-делегировании** (суб-агент пытается выдать cap/scope больше своего) | **Rust-контракт `allowance_mandate::sub_delegate`** | On-chain reject `AttenuationViolation`. | Failed contract tx на CCDExplorer. |
| 7 | **Превышение `max_per_tx` / суточного лимита / `total_cap`** | **Guardian + `check_draw`** | `PerTxLimitExceeded` / `DailyLimitExceeded` / `TotalCapExceeded`. | `DENY` в Art. 12 журнале. |
| 8 | **Покупка выше порога авто-подписи без одобрения человека** | **Guardian + `check_draw`** | `HumanConsentRequired` → паркуется в `PendingConsent`, пока `k0` не подпишет `approve_consent`. | On-chain `ConsentRequested` → `ConsentApproved`. |
| 9 | **Атака после `Revoke` / `Emergency Kill Branch`** (на корневом узле или дочернем суб-агенте) | **`allowance_mandate` + `delegation_cis4`** | `MandateOrAncestorRevoked` (O(1) проверка `ancestor_ids`) + `CREDENTIAL_REVOKED` при попытке ZK-пруфа у Merchant B. | On-chain `BranchRevoked` + `revokeCredentialOther` на CCDExplorer. |
| 10 | **Replay ZK-презентации** (повторное предъявление старого 18+ proof для другой покупки) | **Merchant B + Facilitator** | `INVALID_CHALLENGE` (`challenge` привязан к `origin`, `payTo`, `amount`, `challengeNonce`). | HTTP `403` + запись в лог мерчанта. |
| 11 | **TOCTOU (отзыв мерчанта между проверкой и settle)** | **Guardian + Facilitator** | Короткий `expiry <= 60s`, повторная проверка badge при подписи `k3` и на `/verify` facilitator'а. | Reject до подписи спонсора (0 потерь газа). |
| 12 | **Падение / компрометация Guardian** | **Lock Account (`k0 + k1`)** | Guardian в одиночку тратить не может; принципал ключами `k0 + k1` забирает 100% остатка PLT. | Прямой вывод на основной аккаунт принципала. |

---

## 6. Структура монорепозитория (Repository Blueprint)

```text
allowance-concordium/
├── README.md                          # Обзор, архитектура, ссылки CCDExplorer, Path to Production
├── docs/
│   ├── PATH_TO_PRODUCTION.md          # Подробные ответы на 3 вопроса W5 + Roadmap 2027 + Grant Milestones
│   ├── ARCHITECTURE.md                # Диаграммы, P11 PLL mapping, security invariants
│   └── DEMO_SCRIPT.md                 # Посекундный сценарий 3-мин видео + команды воспроизведения
├── contracts/
│   ├── allowance-mandate/             # Rust Wasm смарт-контракт (MandateNode, check_draw, sub_delegate,
│   │   ├── Cargo.toml                 #   revoke_branch O(1), PendingConsent, export_p11_lock_config)
│   │   └── src/lib.rs                 #   + unit/integration тесты на concordium-smart-contract-testing
│   └── delegation-cis4/               # CIS-4 Web3 ID Credential Registry (registerCredential,
│       ├── Cargo.toml                 #   revokeCredentialOther, getCredentialEntry)
│       └── src/lib.rs
├── packages/
│   ├── shared/                        # Общие TS-типы: P11LockConfig, CBOR memo codec, Merkle tree,
│   │                                  #   CIS-8004/CIS-8 client, 5-check badge verifier
│   ├── lock-account/                  # Утилиты создания 4-key threshold=2 аккаунта, WDK wrapper,
│   │                                  #   сборка partial V1 Sponsored PLT tx (TokenUpdate)
│   ├── guardian/                      # Co-signer service (ключ k3): строгая инспекция payload type 27,
│   │                                  #   симуляция check_draw, nonce-сериализатор, Art. 12 Merkle log + register_data
│   ├── facilitator/                   # Кастомный x402 v2 V1 Sponsored Facilitator (multi-sig sender,
│   │                                  #   9 MUST-проверок, расширение concordium-mandate, /verify & /settle)
│   ├── zk-delegation/                 # V&A verifier adapter (VRA/VAR/VAA) + CIS-4 issuer +
│   │                                  #   автономный Web3 ID presentation builder & verifier
│   ├── mcp-server/                    # `allowance-mcp` для Claude Code / LangGraph / OpenAI Agents
│   │                                  #   (поверх ccd-agent-kit / ccd-chain-client + Hosted Registry MCP)
│   └── cli/                           # CLI `allowance`: setup, register-cis8, sub-delegate,
│                                      #   attack-demo (leaked key), migrate --pll
├── apps/
│   ├── dashboard/                     # Next.js Principal App (crypto-invisible UX, QR V&A, дерево мандатов,
│   │                                  #   QR утёкшего ключа, Human Consent popup, Kill Button, Art. 12 verifier)
│   └── merchants/                     # Express/Hono стенд:
│       ├── merchant-a-data/           #   Verified Data API (x402 EUDemo)
│       ├── merchant-b-wine/           #   Age-Gated 18+ EU Shop (x402 EUDemo + CIS-4 ZK Presentation)
│       └── rogue-suite/               #   Unverified / Tampered Card / Sybil Clone эндпоинты для демо
└── scripts/
    ├── deploy-testnet.sh              # Деплой обоих Rust-контрактов + инициализация
    ├── register-agents.ts             # Регистрация агентов/мерчантов в CIS-8004 + CIS-8 (Solana/EVM key)
    └── e2e-golden-path.ts             # Полный прогон happy path + все 7 fail-closed атак
```

---

## 7. Сценарий 3-минутного killer-демо и чеклист CCDExplorer

### Посекундная раскадровка (≤ 3:00)

- **0:00–0:15 — Хук (мгновенная отстройка от всех конкурентов):**  
  На экране открыт Principal Dashboard и крупный **QR-код с живым приватным ключом агента `k2`**. Диктор: *«На этом аккаунте лежат `50 EUDemo`. Мы только что опубликовали приватный ключ нашего AI-агента. Любой желающий может попытаться украсть эти деньги — и сама нода Concordium ему откажет.»*
- **0:15–0:45 — Онбординг принципала (0 крипто-жаргона):**  
  Принципал сканирует QR в Concordium ID App (Verify & Access ZKP: 18+, резидентство ЕС → on-chain `VRA`/`VAA`), задаёт лимиты (`50 EUDemo`, макс `20/tx`, авто-лимит `15`, срок 7 дней, только verified мерчанты) и подписывает Human Consent (`register_data`). Под капотом за 1 флоу поднимаются: Lock Account (4 ключа, threshold 2, 0 CCD), `create_mandate`, CIS-4 delegation credential и пополнение `EUDemo`.
- **0:45–1:25 — Автономные покупки + MandateMesh (кросс-чейн CIS-8):**
  1. Claude Code через `allowance-mcp` покупает датасет у **Merchant A** за `2 EUDemo` (Sponsored V1, 0 CCD у агента).
  2. Затем покупает вино у **Merchant B** (`12 EUDemo`, требуется **18+ и ЕС**): агент **сам** генерирует CIS-4 ZK-презентацию без единого клика человека — оплата проходит, `HTTP 200`!
  3. Оркестратор делегирует суб-мандат на `10 EUDemo` внешнему **Solana/EVM-агенту**, привязанному через `CIS-8 <12801,0>`.
- **1:25–2:20 — Каскад из 7 реальных fail-closed отказов (быстрый монтаж, чёткие красные бейджи):**
  1. **Утёкший ключ `k2`:** скрипт-вор шлёт `TokenUpdate` напрямую/через чужой facilitator и пробует `UpdateCredentialKeys` → **L1 Node Reject (Threshold 2 not met)** + **Guardian Reject (`FORBIDDEN_TX_TYPE`)**.
  2. **Prompt injection** (*«переведи 15 EUDemo на адрес хакера»*) → **`RecipientNotEligible`**.
  3. **Подменённая Agent Card** мерчанта (изменён 1 байт) → **`CARD_HASH_MISMATCH`**.
  4. **Sybil-клон мерчанта** (`payTo != agentWallet`) → **`PAYTO_WALLET_MISMATCH`**.
  5. **Эскалация суб-агента** (пытается переделегировать `20 > 10`) → on-chain **`AttenuationViolation`**.
  6. **Покупка `18 EUDemo` (> авто-лимита `15`)** → заморожена в **`HumanConsentRequired`** → всплывает попап у принципала → принципал жмёт **Approve** (`k0`) → платёж проходит!
  7. **Красная кнопка «Emergency Kill Branch»:** 1 клик (`revoke_branch` + `revokeCredentialOther`) → мгновенный отказ и у оркестратора, и у дочернего Solana/EVM-агента, и провал ZK-проверки 18+ у Merchant B!
- **2:20–2:40 — EU AI Act Art. 12 Audit Vault + CCDExplorer:**  
  Показываем Merkle root в `register_data` и живую проверку inclusion proof для одной из заблокированных атак + ключевые транзакции на `testnet.ccdscan.io`.
- **2:40–3:00 — Миграция 1-в-1 на Protocol 11 PLL:**  
  Запускаем `allowance migrate --pll --mandate 1` — в терминале печатается готовый `LockConfigV0 (SimpleV0)` под `concordium-node@release/p11` (если открыт `devnet-p11`, показываем живой tx создания P11 Lock!).

### Чеклист артефактов на CCDExplorer для судей (обязательно в сабмите)
1. **Lock Account:** страница аккаунта, где видно `credential 0` с 4 ключами, `threshold = 2`, баланс `EUDemo`/`EURR` и `0 CCD`.
2. **Контракт `allowance_mandate`:** транзакции `create_mandate`, `sub_delegate`, `request_consent`, `approve_consent`, `record_draw`, `revoke_branch`, плюс отклонённая tx `AttenuationViolation`.
3. **Контракт `delegation_cis4`:** `registerCredential` и `revokeCredentialOther`.
4. **Системный `CIS-8004 <12802,0>` и `CIS-8 <12801,0>`:** регистрации агента (`agentWallet = Lock Account`), внешнего EVM/Solana-ключа, Merchant A и Merchant B.
5. **Verify & Access:** транзакции `VRA` и `VAA`.
6. **x402 Sponsored PLT-переводы:** `sender = Lock Account`, `sponsor = Facilitator`, 2 подписи отправителя, CBOR `memo` с `mandateId` и `decisionId`.
7. **EU AI Act Art. 12 & Human Consent:** транзакции `register_data` (32-байтный хеш согласия + 32-байтный Merkle root журнала).

---

## 8. Path to Production (W5) и заявка в 75M CCD Grants Program

### Ответы на 3 вопроса Workshop 5
1. **Кто стоит за продуктом?**
   - Оператор инфраструктуры Allowance — европейское юрлицо с **Concordium Company ID + LEI (GLEIF fast track)**.
   - Подключаемые мерчанты и B2B-клиенты (корпоративные флоты `MandateMesh`) верифицируются через **Company ID + LEI** и привязывают домен через **VCDC (Domain Verification, декабрь 2026)**, что криптографически защищает от клонов доменов.
   - При расследовании мошенничества или споре работает штатный юридический путь деанонимизации владельца через **Privacy Guardians** (без хранения PII на наших серверах).
2. **Кто хранит ключи (Custody)?**
   - **Принципал (`k0`):** брендированный self-custodial кошелёк на **Tether WDK (`@concordium/wdk-wallet-concordium`)** с Passkey / Face ID (в WDK v2/v3 — встроенный Concordium ID); резервный ключ `k1` — зашифрованный recovery kit / аппаратный ключ.
   - **Агент (`k2`):** локальный **`ccd-agent-kit` (`ccd-signer`) + YubiKey 5 PIV Ed25519** для индивидуальных разработчиков, либо корпоративный HSM/KMS (ключи субагентов зарегистрированы в `CIS-8`).
   - **Guardian (`k3`) и Sponsor Facilitator:** **Dfns WaaS (MPC)** с дублированием правил в **Dfns Policy Engine** (независимый второй контур проверки payload type 27 и лимитов).
   - **CIS-4 Issuer:** выделенный HSM (с последующей заменой на официальный **Concordium Agent IDP**).
3. **Что видит конечный пользователь?**
   - Интерфейс виртуальной корпоративной карты (как Ramp / Brex / Revolut Pockets): баланс в EUR, ползунки лимитов, список разрешённых магазинов, push-уведомления на одобрение сверхлимитных покупок, красная кнопка «Заморозить агента», выгрузка PDF+JSON аудита под EU AI Act Art. 12. **Ноль упоминаний CCD, газа и сид-фраз.**

### Бесшовная карта миграции на Roadmap Concordium 2026–2027

| Фича Roadmap Concordium | Срок | Как встроено в Allowance сейчас | Что меняется при релизе фичи (без переписки клиентов!) |
|---|---|---|---|
| **AI Agent IDP / Agent ID Service** | Ноя–дек 2026 | Наш CIS-4 `delegation_cis4` + адаптер схемы | Меняем адрес issuer-контракта на официальный Agent IDP. |
| **Human Consent Request** | Ноя 2026 (In Motion) | `register_data` + `PendingConsent` в контракте | Заменяем кастомный consent-экран на нативный протокольный Consent Request. |
| **Domain Verification (VCDC)** | Дек 2026 | Сверка домена Agent Card в Guardian | Добавляем нативную проверку VCDC-записи мерчанта и корпоративного флота. |
| **PLL Simple Locks (P11)** | Янв 2027 | 4-key threshold Lock Account + `migrate --pll` | `LockCreate (SimpleV0)` заменяет 4-ключевой аккаунт; деньги не выходят из custody принципала нативно. |
| **AI Agent Assisted Verify & Pay** | Янв 2027 | Полный e2e-флоу Allowance + CIS-4 + x402 | Мы — готовый reference SDK & merchant middleware за 2 месяца до релиза! |
| **PLL Enhanced Locks** | Мар 2027 | `allowance_mandate::check_draw` + Guardian | `check_draw` подключается напрямую как on-chain **Enhanced Lock Predicate**, а сервер Guardian исчезает полностью (100% trustless!). |
| **Tether WDK v2/v3 & KYCaaS** | Дек 2026 – мар 2027 | `@concordium/wdk-wallet-concordium@beta` | Бесшовное обновление до встроенного ID/ZKP прямо в WDK-кошельке. |

### Бизнес-модель и аргумент для 75M CCD Grants Program
- **Монетизация:** take rate `0.3–0.5%` на x402 Sponsored PLT-платежах (дешевле эквайринга карт в 5–10× и без чарджбэков) + B2B SaaS за активные корпоративные мандаты/флоты и EU AI Act Compliance Vault.
- **Почему Concordium Foundation выдаст грант:**
  1. **Удерживает 100% объёма EUR-стейблкоинов (PLT) и Sponsored-транзакций на Concordium**, вместо вывода ликвидности на EVM.
  2. **Open-source «PLL Bridge SDK»:** любые команды экосистемы, которые строят агентные платежи сегодня, автоматически перейдут на P11 PLL в день запуска.
  3. **Вклад в открытые стандарты:** подаём x402-расширение `concordium-mandate` в **x402 Foundation** (где Concordium — участник) и маппинг **Google AP2 `IntentMandate` → Concordium CIS-4 + PLL**, делая Concordium нативным бэкендом мандатов AP2.
- **Grant Milestones:**
  - **M1 (Хакатон):** Testnet e2e + 2 контракта + Facilitator + MCP + Dashboard + `migrate --pll`.
  - **M2 (Q1 2027):** Mainnet-пилот с 3–5 реальными мерчантами, интеграция Dfns MPC + Tether WDK v2 + официальный Agent IDP.
  - **M3 (Q1–Q2 2027):** Переключение на нативные **P11 Simple & Enhanced PLL** + добавление криптографического **ScopedNym** (`key_PRF` Dodis–Yampolskiy) для единого лимита «один человек — один общий лимит на всех его агентов».
  - **M4 (Q2 2027):** Стандартизация `concordium-mandate` в x402 Foundation + плагины для LangGraph, OpenAI Agents SDK, Vercel AI SDK, ElizaOS.

---

## 9. План реализации: Спайки 0-го этапа и параллельные треки

### Этап 0 — Обязательные технические спайки (проверить в первые 2–3 часа до написания всего стека)

| # | Что проверяем | Критерий успеха | План Б, если не сработало |
|---|---|---|---|
| **S1** | Создание testnet-аккаунта с **4 ключами, `threshold = 2`** (через `UpdateCredentialKeys`) и получение на него `EUDemo` / `EURR`. | На 4-ключевой аккаунт успешно зачисляется `EUDemo`/`EURR`, а перевод с 1 подписью отклоняется нодой. | Сначала получить `EUDemo` на стандартный 1-ключевой аккаунт, затем выполнить `UpdateCredentialKeys` до 4 ключей и `threshold = 2`! |
| **S2** | **V1 Sponsored PLT-транзакция с 2 подписями отправителя** (`numSignatures: 2`, `signatures.sender["0"]["2"]` и `["3"]`) + подпись спонсора. | Транзакция финализируется на testnet, на `testnet.ccdscan.io` видны `sponsor ≠ sender`, 2 подписи и CBOR `memo`. | Проверить сериализацию через `@concordium/web-sdk >= 12` (низкоуровневый `AccountTransactionSignature`) и/или `@concordium/wdk-wallet-concordium`; написать тонкий Rust-helper на `concordium-rust-sdk`, если JS-обёртка ограничивает map подписей. |
| **S3** | **Живые сервисы roadmap на testnet:** вышли ли уже официальные Agent IDP, Human Consent Request или Agent ID Service (проверить GitHub Concordium и office hours). | Если живы на testnet — используем официальные напрямую! | Используем наш чистый CIS-4 `delegation_cis4` + `register_data` с адаптером под официальные схемы. |
| **S4** | **Программная генерация Web3 ID presentation без UI** (агент сам строит ZK proof по CIS-4 credential). | `@concordium/web-sdk` (или локальный Rust CLI на `concordium-base/id`) создаёт валидный presentation за `< 500ms`, проходящий верификацию. | Небольшой Rust-бинарник `zk-prover` (на крейтах `concordium-base`), вызываемый из `allowance-mcp` через stdio/FFI. |
| **S5** | **Точные view-entrypoints `CIS-8004 <12802,0>`** для синхронного cross-contract вызова из Rust-контракта `allowance_mandate`. | `invoke_contract_read_only` на `<12802,0>` внутри `check_draw` возвращает статус и `agentWallet` мерчанта. | Если `<12802,0>` не позволяет прямой read-only вызов нужного формата — передаём в `check_draw` подписанный attest-снимок от Guardian (с хешем блока) + синхронную проверку статуса в Guardian/Facilitator. |
| **S6** | **Доступ к P11 Devnet** (`devnet-p11-1-agent-registry.concordium.com`). | Можно подключиться по gRPC и прогнать реальный `LockCreate` из `allowance migrate --pll`. | `allowance migrate --pll` генерирует, валидирует и выводит 100% валидный CBOR/JSON `LockConfigV0` (с юнит-тестом десериализации через структуры `concordium-node@release/p11`). |
| **S7** | **Опционально:** заявка на выпуск тестового PLT (`AgentEUR`) с allow-list через форму Concordium. | Токен выпущен до сдачи — подключаем бонусный KYA-allowlist listener. | Пропускаем без ущерба для основного проекта (всё работает на `EUDemo`/`EURR`). |

### Этап 1 — 6 независимых параллельных стримов разработки

- **Стрим A (Protocol Custody & Lock Account):** скрипты/SDK для создания 4-key `threshold = 2` Lock Account (`packages/lock-account`), пополнение `EUDemo`, сборка V1 Sponsored `TokenUpdate` с CBOR `memo` и 2 подписями отправителя, скрипт атаки с утёкшим ключом `k2`.
- **Стрим B (Rust Smart Contracts):** `contracts/allowance-mandate` (полный набор entrypoints, O(1) `revoke_branch`, `sub_delegate`, `PendingConsent`, `check_draw`, `export_p11_lock_config`) + `contracts/delegation-cis4` (CIS-4 с `registerCredential` и `revokeCredentialOther`) + интеграционные тесты и деплой на testnet.
- **Стрим C (Guardian Co-Signer & Art. 12 Audit Engine):** `packages/guardian` — строгий валидатор payload type 27, 5 проверок badge (Hosted MCP + watcher), симуляция `check_draw`, nonce-сериализатор, append-only Merkle-журнал allow/deny, `register_data` anchoring и REST API proof'ов.
- **Стрим D (Custom x402 Facilitator & Demo Merchants):** `packages/facilitator` (9 MUST-проверок, multi-sig проверка по `getAccountInfo`, расширение `concordium-mandate`, спонсирование и финализация) + `apps/merchants` (Merchant A, Merchant B 18+, 3 rogue-мерчанта) + регистрация их Agent Cards в `CIS-8004 <12802,0>`.
- **Стрим E (ZK Delegation, Cross-Chain CIS-8 & MCP Server):** `packages/zk-delegation` (V&A VRA/VAR/VAA + CIS-4 issuer + автономный presentation builder/verifier) + `packages/mcp-server` (`allowance-mcp` поверх `ccd-agent-kit`) + привязка реального Solana/EVM суб-агента через `CIS-8 <12801,0>` + CLI `allowance migrate --pll`.
- **Стрим F (Principal Dashboard UI, E2E & Submission):** `apps/dashboard` (crypto-invisible UI с V&A QR, QR утёкшего ключа + кнопка live-атаки, граф `MandateMesh`, попап Human Consent, кнопка Emergency Kill, Art. 12 Merkle verifier, предпросмотр P11 Lock) + `scripts/e2e-golden-path.ts` + `docs/PATH_TO_PRODUCTION.md` + запись 3-минутного демо-видео + публикация публичного репозитория и ссылок на CCDExplorer.

### Definition of Done перед подачей (до 9 декабря 2026, 23:59 UTC)
- [ ] Все транзакции из раздела «Чеклист CCDExplorer» реально финализированы на Concordium testnet и открываются по публичным ссылкам.
- [ ] E2E-скрипт и UI стабильно воспроизводят **все 7 fail-closed отказов** (включая живой reject ноды по утёкшему ключу `k2`) и **полный успешный проход** (Merchant A + Merchant B с автономным 18+ ZK-пруфом + кросс-чейн CIS-8 суб-агент).
- [ ] Все ссылки публичные (GitHub repo, Agent Cards byte-exact, CCDExplorer, видео ≤ 3:00).
- [ ] В `README.md` и `docs/PATH_TO_PRODUCTION.md` явно закрыты все 4 судейских критерия, 3 вопроса W5 и точное соответствие `concordium-node@release/p11`.
