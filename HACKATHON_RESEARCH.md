# Concordium Trusted Agents Hackathon — ресерч

Источник: https://www.encodeclub.com/programmes/concordium-trusted-agents-hackathon
Собрано: 5 декабря 2026. Сюда вошли страница программы, FAQ, конспекты всех 6 воркшопов, документация Concordium и срез агентов, которых участники зарегистрировали в testnet-реестре.

> **Время поджимает.** Приём работ закрывается **в среду, 9 декабря 2026, в 23:59 UTC**. На момент сбора осталось ~4,5 дня. Платформа блокируется ровно в дедлайн, опоздавшие работы не судят. Checkpoint 1 (22 ноября) уже прошёл. Подать заявку на программу ещё можно: на странице написано «Programme has started but you can still apply!».

---

## 1. TL;DR

- **Организаторы:** Encode Club и Concordium. Онлайн, бесплатно, 6 недель (2 ноября – 9 декабря 2026). Уровень Intermediate.
- **Слоган:** «Verify once. Prove everywhere. Reveal nothing.»
- **Суть:** взять AI-агента, который у вас уже есть (на Ethereum, Solana или любой из 200+ сетей), и сделать его **подотчётным**. Агент должен уметь:
  1. доказать, что за ним стоит верифицированный человек (через ZK, без раскрытия личных данных);
  2. сам платить и принимать оплату (x402 и sponsored transactions);
  3. оставлять след своих действий (audit trail под EU AI Act, Article 12).
- **Призы:** 1-е, 2-е и 3-е место получают по **1M CCD** (всего 3M CCD). Победители также могут претендовать на **75M CCD Grants Program**.
- **Критерии судейства** (количество транзакций не важно, тестовые токены бесплатны):
  1. **Depth of integration:** насколько осмысленно проект использует Concordium identity, Agent Registry и платежи агентов.
  2. **Credible path to production:** правдоподобный путь от testnet до mainnet и реальных пользователей.
  3. **It works:** понятное end-to-end демо основного сценария.
  4. **Usefulness:** реальная проблема, решённая для реальных людей или агентов.

---

## 2. Бриф

> Take an AI agent you already run, on Ethereum, Solana or one of over 200 supported chains, and make it accountable. It should be able to prove that a verified human stands behind it, pay and get paid on its own, and leave a record. Build it on Concordium testnet.

### Направления (это стартовые идеи, а не треки)
| Направление | Что делать |
|---|---|
| **Your existing agent** | Добавить Verified by Concordium badge, ERC-8004 и x402 к уже работающему агенту на любой сети |
| **Verified agents** | Зарегистрировать агента в Agent Registry, опубликовать Agent Card. Другие агенты проверяют badge перед сделкой (через MCP или A2A) |
| **Private, verified users** | Пускать в сервис только при доказанном атрибуте (например, возраст) через Concordium ID и Verify and Access, не храня персональные данные |
| **Agent commerce** | Агенты платят друг другу за данные, API или работу через x402. Sponsored transactions убирают комиссии для конечных пользователей |
| **Accountable agents** | Audit trail под EU AI Act Article 12 и законный путь от агента к ответственному владельцу |

### Обязательные требования
- Проект работает на **Concordium testnet**.
- Осмысленно используется **хотя бы один** компонент Concordium:
  - Concordium ID или Verify and Access;
  - Agent Registry и Verified by Concordium badge;
  - x402 payments;
  - Protocol-Level Tokens (PLT);
  - sponsored transactions;
  - Agent Registry MCP server.
- Подача со страницы проекта до **9 декабря, 23:59 UTC**.

### Что сдать
1. Описание: что построено, как работает, какие компоненты Concordium используются.
2. Публичный репозиторий с кодом.
3. Демо-видео до **3 минут**.
4. Ссылку на **CCDExplorer** с агентом, контрактом или транзакциями.
5. **Path to production:** что нужно, чтобы выйти на mainnet к реальным пользователям.
6. Все ссылки должны быть публичными.

### FAQ (кратко)
- **Для кого:** AI- и agent-разработчики, особенно из EVM и Solana. Опыт с Concordium или блокчейном не нужен.
- **Соло можно?** Да, можно соло или командой.
- **Агент на другой сети?** Да, в этом и смысл. Agent Registry умеет регистрировать агентов, привязанных к внешним ключам (например, к Ethereum-адресу), а badge читается кросс-чейн. При этом нужна осмысленная интеграция с Concordium, которую можно показать на testnet.
- **Где помощь:** Encode Discord, канал `#general`. Office hours по вторникам и пятницам в 15:00 UTC (24 ноября – 8 декабря).
- **Checkpoint 1** (22 ноября): создать проект, добавить команду, описать идею.

---

## 3. Таймлайн

| Дата | Событие |
|---|---|
| Пн 2 ноября | Запуск и Workshop 1 |
| 2–18 ноября | 6 воркшопов, по понедельникам и средам в 15:00 UTC |
| Чт 19 ноября | Открывается build window |
| Вс 22 ноября, 23:59 UTC | Checkpoint 1 |
| 24 ноября – 8 декабря | Office hours по вторникам и пятницам в 15:00 UTC |
| **Ср 9 декабря, 23:59 UTC** | **Финальная подача** |
| 10–11 декабря | Судейство |

Спикеры: Peter Marirosans (CTO Concordium), Andy Nelson (Director of Engineering, Concordium), Doris Benda (ChainSecurity, раньше Senior SWE в Concordium), Giles Mallinson (ведущий W4).

---

## 4. Конспекты воркшопов

Записи доступны по адресу `https://www.encodeclub.com/programmes/concordium-trusted-agents-hackathon/events/<slug>`.

### W1 (2 ноября): Verify Once. Prove Everywhere. Reveal Nothing
Слаг: `workshop-1-identity-worth-trusting`

- **Concordium** — публичный permissionless L1, в котором identity и privacy встроены с первого дня. Быстрая финальность, комиссии привязаны к EUR, смарт-контракты на Rust.
- **Как работает Concordium ID:**
  1. Человек отправляет документы Identity Provider (IDP).
  2. IDP проверяет их off-chain.
  3. IDP выдаёт подписанный зашифрованный Identity Object.
  4. Из него создаётся on-chain аккаунт. Персональные данные в сеть не попадают.
- **Privacy by default, accountability by design.** По законному запросу (например, по решению суда) группа «Privacy Guardians» может совместно деанонимизировать аккаунт. Ни одна сторона не может сделать это в одиночку.
- **Демо Verify & Access:** пользователь доказывает магазину «мне 18+» через ZKP. Магазин получает только «да» или «нет», без даты рождения и паспорта.
- **Ресурсы:** Identity framework, Identity disclosure processes, Concordium ID, ID App, ID App SDK, Verify and Access (how it works и tutorial), Create proofs, ZK proof tutorial.

### W2 (4 ноября): Prove a verified human stands behind your agent, across chains
Слаг: `workshop-2-prove-your-agent`

- **Agent accountability:** каждое действие агента прослеживается до верифицированного человека или компании.
- **Cross-chain identity:** агента не нужно переносить. Агенту на Ethereum или Solana добавляется независимая проверяемая identity владельца.
- **Badge** — это не картинка, а портативный идентификатор с on-chain записью. Он подтверждает текущего владельца, статус (active или revoked) и целостность Agent Card.
- **Agent IDP:** человек делегирует агенту отдельные атрибуты (например, «18+») через ZKP, не раскрывая всю identity. В roadmap значится на ноябрь 2026.
- **Демо:** агента «Bob» регистрируют через ChatGPT, подключённый к MCP реестра:
  1. ChatGPT генерирует Agent Card JSON.
  2. Карточку кладут на GitHub и считают её хеш.
  3. Транзакцию подписывают в browser wallet, и URL с хешем карточки записываются on-chain.
- **Инструменты:** Agent Registry App, CIS-8, CIS-8004, Hosted MCP, **8004scan** (кросс-чейн поиск агентов).

### W3 (9 ноября): Let your agent pay and get paid
Слаг: `workshop-3-pay-and-get-paid`. Ведёт Doris.

- **PLT (Protocol-Level Tokens):** стейблкоины встроены прямо в протокол, это не смарт-контракты.
  - Балансы хранятся в аккаунте пользователя, а не в storage контракта.
  - Для каждого токена не пишется новый код, поэтому меньше поверхность для уязвимостей.
  - Тестовый стейблкоин **EUDemo** выдаётся из faucet при доказательстве EU-гражданства тестовой identity.
- **Sponsored transactions:**
  - Sender подписывает действие, но комиссию не платит.
  - Sponsor ставит вторую подпись и платит комиссию в CCD.
  - Сеть проверяет обе подписи.
- **x402** работает в 4 шага:
  1. Агент-покупатель делает `GET`.
  2. Сервер отвечает `402` с ценой.
  3. Агент повторяет `GET` с подписанной транзакцией.
  4. Сервер проверяет оплату, отправляет её в сеть и отвечает `200` с данными.
- **Идеи, которые назвали прямо на воркшопе:** pay-per-call API, sponsored onboarding (оплатить первую транзакцию новичка), age-gated agent shop (Verify & Pay), auditable purchase log через **memo** в транзакциях.

### W4 (11 ноября): Keep your agent inside the rails, and inside the law
Слаг: `workshop-4-inside-the-rails`

- **Bounded spends:** сейчас единственный жёсткий лимит — баланс аккаунта.
- **Protocol-Level Locks (PLL)** обеспечат лимиты on-chain:
  - кому можно платить;
  - какими токенами;
  - до какой даты действует право тратить;
  - какая общая сумма заблокирована под агента.
  - Сроки: **Simple Locks в январе 2027**, **Enhanced Locks в марте 2027**. На хакатоне PLL ещё нет, но архитектуру стоит закладывать под них.
- **EU AI Act Article 12** требует вести логи для high-risk AI. Демо: хеш лога якорится on-chain транзакцией `register_data` (32 байта). Это доказывает существование и целостность лога на момент записи, при этом PII в сеть не попадает.
  - Демо 1: Rust SDK CLI.
  - Демо 2: browser wallet и веб-страница, где считается хеш лога плюс случайный nonce.
- **Аудит CertiK:** 13 находок, в основном availability и DoS, а не кража средств. Все critical и major исправлены.

### W5 (16 ноября): Ship to production, adopting blockchain without crypto
Слаг: `workshop-5-ship-to-production`

Воркшоп построен вокруг трёх вопросов к production-приложению.
1. **Кто стоит за продуктом?**
   - Company identity: компании проходят верификацию так же, как люди.
   - **LEI** (Legal Entity Identifier) даёт fast track верификации компании.
2. **Кто хранит ключи?**
   - Собственный сервер.
   - Кошелёк пользователя.
   - **WaaS** (Wallet-as-a-Service, **Dfns**): MPC, ключи и подписи через API.
3. **Что видит пользователь?**
   - Брендированное приложение, а не крипто-кошелёк.
   - **Tether WDK** с модулем Concordium: white-label self-custodial кошелёк.
   - ZKP-демо проверки возраста.

### W6 (18 ноября): Plug into the agent stack you already use
Слаг: `workshop-6-plug-into-your-agent-stack`

- **Три протокола:**
  - **MCP** («USB-C for AI»): агенты подключают инструменты.
  - **A2A:** агенты передают работу друг другу, Agent Card описывает навыки и эндпоинты.
  - **x402:** платежи.
- **Hosted MCP (Agent Registry):**
  - Публичный, ключей не держит, включает индексатор.
  - Подходит для read-операций: поиск и верификация агентов.
  - В демо его добавили в **Claude Code одной командой** и получили 41 инструмент.
- **Local MCP (`ccd-agent-kit`):**
  - Держит ключи локально.
  - Цикл **Build → Sign → Submit**: chain client готовит unsigned tx, signer подписывает после одобрения человеком, chain client отправляет.
- **5 шагов старта:**
  1. Добавить registry MCP.
  2. Зарегистрировать агента в testnet.
  3. Опубликовать карточку с badge.
  4. Проверять других агентов пятью проверками: trusted registry, active status, same URL, same bytes, same owner.
  5. Подключить платежи: тестовые стейблкоины и x402.

---

## 5. Технический стек: подробно

### 5.1 Константы сети

| Что | Mainnet | Testnet |
|---|---|---|
| CAIP-2 chain id | `ccd:9dd9ca4d19e9393877d2c44b70f89acb` | `ccd:4221332d34e1694168c2a0c0b3fd0f27` |
| CIS-8004 Agent Registry | `<10082,0>` | **`<12802,0>`** |
| CIS-8 External Key Registry | `<10081,0>` | **`<12801,0>`** |
| gRPC node | — | `https://grpc.testnet.concordium.com:20000` |
| Explorer | ccdscan.io / ccdexplorer.io | testnet.ccdscan.io |

Testnet-адреса получены вызовом `contract_info` у hosted MCP 5 декабря.

- **Faucet:** Browser Wallet → Account → Activity → Request CCD. Выдаёт **20 000 test CCD**, один раз на аккаунт и только для аккаунта без входящих транзакций.
- **Тестовые PLT-стейблкоины:** EUDemo (выдаётся через доказательство EU-гражданства) и EURR (используется в примерах x402).

### 5.2 Concordium ID и Verify & Access
- У каждого аккаунта в Concordium есть верифицированная identity от IDP. В сети хранятся только криптографические commitments.
- **Verify & Access (V&A):**
  1. Сайт показывает QR-код (на мобильных используется deeplink).
  2. Пользователь сканирует его в ID App, соединение идёт через WalletConnect.
  3. Сайт пишет on-chain **VRA** (Verification Request Anchor), это стоит комиссию.
  4. Пользователь одобряет запрос.
  5. Приложение присылает ZKP.
  6. Сайт пишет в свою базу **VAR** (Verification Audit Record).
  7. Сайт даёт или не даёт доступ.
  8. Сайт пишет on-chain **VAA** (Verification Audit Anchor).
- Итог: аудит-трейл без PII.
- **Tutorial:** Next.js, Docker verifier service и WalletConnect (4 части).
- **Что можно доказать:** возраст, гражданство или резидентство, «не в санкционном списке» и т. п.
- **Company identity:** юрлица тоже верифицируются, с LEI быстрее.

### 5.3 Agent Registry (CIS-8004 + CIS-8)
- **CIS-8004:** каждый агент — это NFT (CIS-2).
  - On-chain состояние: `token_id`, `owner`, `agent_uri`, `metadata_hash` (SHA-256 карточки), `external_reference` (Cis8), `metadata` (key-value; зарезервированный ключ `agentWallet`), `status` (Active или Revoked).
  - Entrypoints: `register`, `revoke`, `setAgentURI`, `setMetadata`, `setAgentWallet`, `transfer` (сбрасывает `agentWallet`), `updateOperator`.
  - Совместим с ERC-8004.
- **CIS-8:** доказанная on-chain связка «Concordium-аккаунт ↔ внешний ключ».
  - Поддерживаемые схемы подписи: `ethereum-personal-sign`, `solana-ed25519`, `cosmos-secp256k1`, `fetch-ai-ed25519`.
  - Порядок: `build_cis8_canonical_bytes` → подпись внешним ключом → `build_cis8_register` → регистрация агента с `external_reference: Cis8`.
- **Verified by Concordium badge** — это просто адрес NFT агента, нового контракта нет.
  - Короткая форма: Base58Check, например `Mf22soLh1NuZYFgBK8iSs`.
  - Каноническая форма: CAIP-19, `ccd:<chain>/cis-2:<addr>`.
  - **Проверка без доверия к тому, кто предъявил badge:**
    1. Распарсить адрес.
    2. Убедиться, что контракт входит в доверенные реестры.
    3. Вызвать `agent_of`, получить owner и status и потребовать `status = Active`.
    4. Скачать карточку и сверить её SHA-256 с `metadata_hash`.
    5. Опционально проверить ключ через CIS-8.
- **Agent Card** — один JSON, который одновременно является:
  - **ERC-8004 registration file** (`type`, `services`, `x402Support`, `active`, `registrations[]`);
  - **A2A v1.0 Agent Card** (`name`, `description`, `skills`, `supportedInterfaces`, `capabilities`).
  - Badge лежит в `capabilities.extensions` с URI `https://docs.concordium.com/a2a-extensions/concordium-badge/v1`.
  - Карточку нужно хостить byte-exact: любое переформатирование меняет хеш.
- **Топологии агентов** (по AI agent technology overview):
  - **A:** один агент = один аккаунт, нативно.
  - **B:** агент живёт на другой сети и привязан к Concordium через CIS-8.
  - **C:** одна KYC-identity и много аккаунтов, по одному на агента.
  - **D:** флот агентов на одном аккаунте, ключ каждого агента записан в CIS-8.
- **Custody:** self-custody, delegated, custodial, sponsored/gasless, HSM или multisig.
- Из того же overview: **VCK** (Verified by Concordium Keys) и **VCDC** (Verified by Concordium Domain Control, связывает домен с аккаунтом; Domain Verification в roadmap на декабрь 2026). Также упоминается DID `did:ccd`.

### 5.4 Hosted Agent Registry MCP
- **MCP:** `https://agent-registry-mcp.concordium.com/mcp` (JSON-RPC 2.0, работает с mainnet, testnet и devnet). Ключи не хранит. Write-инструменты возвращают `{hex, schema_json}`, их подписывает ваш кошелёк.
- **REST без авторизации:**
  - `GET /v1/check-badge/{badge|account}` (alias `/v1/badge-check/`);
  - `GET /v1/get-badge-JSON/{badge}`;
  - `GET /v1/verify-agent-card/{badge}`;
  - `/docs` (Swagger), `/openapi.json`, `/healthz`.
- **41 инструмент** (по `tools/list` на 5 декабря):
  - **discovery:** `list_agents`, `search_agents`, `recent_registrations`, `recent_transfers`, `agent_history`;
  - **lookups:** `agent_by_token_address`, `agent_by_external_reference`, `agents_by_owner`, `agent_of`, `get_metadata`, `get_agent_wallet`, `get_agent_wallet_nonce`, `is_active`, `owner_of_key`;
  - **builders CIS-8004:** `build_register`, `build_revoke`, `build_set_agent_uri`, `build_set_metadata`, `build_set_agent_wallet`, `build_set_external_reference`, `build_transfer`, `build_update_operator` и admin-инструменты;
  - **builders CIS-8:** `build_cis8_canonical_bytes`, `build_cis8_register`, `build_cis8_revoke`, `build_cis8_update_metadata`, `set_agent_wallet_canonical_bytes`;
  - **utils:** `build_agent_card`, `build_agent_badge`, `get_badge_json`, `check_badge`, `check_account_badges`, `verify_agent_card`, `token_address`, `parse_token_address`, `contract_info`, `network_status`, `agent_registry_capabilities`.
- **Self-host:** `docker run concordium/agent-registry-mcp:latest`. Переменные окружения: `MCP_NETWORK`, `MCP_GRPC_ENDPOINT`, `MCP_INDEXER_URL`.

### 5.5 ccd-agent-kit (local MCP, ключи у вас)
- Репозиторий: https://github.com/Concordium/ccd-agent-kit (Apache-2.0, создан 11 ноября 2026, версия 0.0.1). Нужен Node ≥ 22.23.4 и нативный `pcsclite` даже для софтовых ключей. Поддерживается YubiKey 5 (PIV Ed25519).
- **Пакеты:**
  - `@ccd-agent-kit/ccd-config-manager`: сети, ключи, политики.
  - `@ccd-agent-kit/ccd-chain-client`: MCP-сервер. Инструменты `simulate_contract`, `build_transfer`, `build_register_data`, `build_plt`, `build_init_contract`, `build_update_contract`, `verify_*_signature`, `complete_transaction` (submit только по явному запросу). Есть stdio и HTTP.
  - `@ccd-agent-kit/ccd-signer`: единственный компонент, который держит ключи. `sign_transaction` (роли sender и sponsor), `sign_message`, `describe_transaction`.
  - `@ccd-agent-kit/ccd-id-manager`: identity, proofs, открытие аккаунтов.
  - `@ccd-agent-kit/ccd-skills`: workflow-skills для harness'ов без поддержки MCP Skills.

### 5.6 x402 на Concordium
- Схема `exact` есть в официальном репозитории x402 Foundation: `specs/schemes/exact/scheme_exact_concordium.md`. Пакет: **`npm install @x402/concordium`** (client, server и facilitator; смержен 26 июня 2026). Concordium вступил в x402 Foundation 23 сентября 2026.
- **Поток:**
  1. Сервер отвечает 402, в `extra.feePayer` указан адрес facilitator'а-спонсора.
  2. Клиент подписывает **V1 sponsored transaction** (перевод CCD или PLT) только своей подписью.
  3. Сервер вызывает `/verify`, затем `/settle` у facilitator'а.
  4. Facilitator ставит подпись sponsor'а и ждёт финальности (~10 с).
  - Итог: **у покупателя не нужно CCD на газ**.
- Facilitator обязан выполнить 9 MUST-проверок: версия, sender, sponsor совпадает с feePayer, точный payTo, точная сумма, тип актива, срок действия, подпись, ровно одна операция.
- **Публичный testnet-facilitator (сторонний):** https://concordium-facilitator.onrender.com, `feePayer` `4nkWEqH5534jL4LkSQAuL6zZdZugaU171DXqVvWB7uHbecuYS6`. Дополнительно есть `/identity` и `/statement`. Код: github.com/Fizzl13/x402-examples. Ещё один facilitator: `ccd-facilitator.fizzl.eu`.
- В доке есть старый вариант **Verify & Pay**: ZKP плюс CCD-транзакция, `X-PAYMENT` header, facilitator проверяет `getTransactionStatus(txHash)`.

### 5.7 Sponsored transactions и PLT
- Sponsored tx появились в Protocol 10 (март 2026). Работают для всех типов транзакций: CCD, PLT, контракты. Нужен `@concordium/web-sdk` ≥ 12, функция `Transaction.sponsor`. Есть tutorial по sponsor service и пример dApp.
- **PLT:** токены уровня протокола, выпускаются по запросу (Request PLT issuance на testnet). Поддерживают pause и allow/deny lists.

### 5.8 Agent-to-agent settlement (PLL)
- Средства «закольцованы» на уровне протокола и остаются в custody принципала. Нет honeypot-контракта, ущерб от сбоя ограничен.
- Base locks: create, fund, draw down, cancel.
- Enhanced locks: бизнес-логика на смарт-контракте, который возвращает true или false.
- На testnet пока не доступно. Сейчас escrow делают обычными контрактами.

### 5.9 Аудит и compliance
- `register_data`: якорь хеша лога on-chain, ровно 32 байта.
- **Memo** в транзакциях подходит для журнала покупок.
- EU AI Act Article 12 требует record-keeping для high-risk AI.
- **Identity disclosure processes** — законный путь от аккаунта к человеку через Privacy Guardians.

### 5.10 Roadmap Concordium, что пересекается с хакатоном
- **Ноябрь 2026:** AI Agent IDP (делегировать агенту атрибут ID), **Human Consent Request** (согласие человека якорится on-chain), ID deep-fake detection, WDK v1.
- **Декабрь 2026:** Domain Verification, WDK v2.
- **Январь 2027:** PLL Simple, **AI Agent Assisted Verify & Pay** (агент проверяет через ID своего человека и платит PLT из PLL с защитой от «rogue»), WDK v3, PQC attestation.
- **Февраль–март 2027:** KYCaaS, Liveness Check, PLL Enhanced.
- **Позже:** privacy-preserving transactions, NFT-PLT, AML on demand, account allow/deny lists.

Если проект «заранее совместим» с будущими фичами (PLL, Consent, Domain Verification), это хороший аргумент для критерия path to production.

---

## 6. Конкурентный ландшафт (testnet Agent Registry, 5 декабря)

- **Масштаб:** в testnet-реестре **1438 активных агентов**, из них **~568 зарегистрированы после 2 ноября** (то есть за время хакатона). Но регистрация ничего не стоит, и большая часть записей — мусор. Ниже воронка, которую я посчитал 5 декабря.

| Шаг воронки | Сколько |
|---|---|
| Регистраций после 2 ноября | 568 (от 312 владельцев; у 240 из них ровно 1 агент) |
| Формально битые записи | 187 (33 %): нет URI — 89, URL мёртвый — 43, localhost — 28, хеш карточки не совпадает — 26 |
| Карточка валидна (хеш совпадает) | ~381 агент, это ~164 проекта (группировка по хосту или GitHub-пользователю) |
| Из валидных прямо помечены test/demo | 117 агентов |
| Проектов, где кроме самой карточки указан endpoint агента | ~30 |
| …и endpoint отвечает | 29 |
| …и в карточке заявлен x402 | 13 |

- Один владелец может зарегистрировать много агентов: 4 аккаунта дают 114 записей (`numberoneagent` — 107).
- **Реальных конкурентов, по грубой оценке, 30–60 проектов, а не 568.** Оценка неточная в обе стороны. Проект может не иметь публичного endpoint (CLI-клиент, buyer-агент) и при этом быть сильным. Проект может вообще не регистрировать агента и использовать только V&A. Не все зарегистрированные дойдут до сабмита.
- **Метод:** скачано ~150 Agent Card'ов по `agent_uri`. Полный список — в приложении A.

### Перегретые темы (уже есть по 5–15 проектов)
| Тема | Примеры |
|---|---|
| x402 data seller + buyer (продают датасеты, аналитику, отчёты) | Web3 Data Seller/Buyer, ProofSight, SiteLenz, WHY Agent, BotHire Meme Desk, CipherHouse, TenderScout |
| Trust gateway / firewall (проверить badge перед сделкой) | TrustLens, ConcordTrust x402 Gateway, TrustGate AI, AgentTrust Gateway, Gig Guard, Atlas |
| Проверка получателя и защита от мошенничества | PayOnce (Verification of Payee), Scam Shield, Counterparty Guard, vet402, IBITI Risk Oracle |
| Audit log и якорение хешей | Trace12 (Merkle root, Art.12), Accountable Agent, Oracle Scout, KYA Mandate Agent, Ironproof, ZOOAI |
| Escrow и settlement | SettleSafe Sentinel, Clear to Pay, QHands (найм людей), JaraWork |
| Age-gated shop и V&A | Verified Sommelier, Kuasa demo shop, Ikäraja (Leo's shopping agent), RentSphere, Mandate demo agent |
| Прогнозы и evidence для prediction markets | Delphi buyer, Listy, Accountable Evidence Miner, Oracle Scout, Reference Forecaster, EventScope |
| Репутация и оценки агентов | Agent Report Card (A–F), vet402, BotIn, Kira (work-receipt reputation) |
| Трейдинг-боты с badge | xSignals (ETH Momentum, EMA), TradeWizard (Polymarket) |
| Кредит и страхование | OpenTab (кредитные линии, Lapse), Kuasa Cover (страховка shopping-агентов) |

### Менее занятые направления
Это гипотезы, их надо проверить в Discord и на 8004scan.

- **Sybil-resistant ERC-8004 reputation.** Сам Concordium в статье «ERC-8004 explained» пишет, что 59–90 % отзывов в ERC-8004 Reputation Registry приходят от Sybil-аккаунтов. Решение: feedback принимается только от агентов с badge, **один отзыв на одну верифицированную identity** (через ZK nullifier или скоуп по owner). Это ровно та история, которую продвигает Concordium. Fairseat частично делает «одну квоту на документ», но не для репутации.
- **Мост ERC-8004 Validation Registry ↔ Concordium.** Validator на Base или Ethereum пишет в ERC-8004 Validation Registry результат проверки Concordium badge. Тогда EVM-экосистема видит Concordium-accountability нативно. Quorrel делает только привязку агентов с Base Sepolia через CIS-8.
- **Drop-in SDK или middleware для популярного фреймворка** (LangChain/LangGraph, OpenAI Agents SDK, Vercel AI SDK, CrewAI, ElizaOS, MCP-серверы). Одна строка кода даёт badge, x402 и audit log. Это хорошо закрывает критерий path to production и связку «existing framework». Herald и Playdeck делают «регистрацию одной командой», но не runtime-middleware.
- **Паywall для MCP-серверов с идентификацией.** MCP-сервер требует badge вызывающего агента и берёт x402 за вызов инструмента (per-tool pricing). Hermes Skillmark делает signed skills, но не это.
- **Edge-шлюз для сайтов: «verified agents in, scrapers out».** Cloudflare Worker или nginx-модуль: агентам с badge выше rate limit и pay-per-crawl через x402, анонимным ботам блок. AfriRadar показал похожий паттерн (300 запросов в час вместо 30) только внутри своего API.
- **«Caller ID» для исходящих коммуникаций AI.** Звонки, email и сообщения от агента несут проверяемый badge, получатель видит ответственного владельца. Тема антискама и роботизированных звонков. Сейчас есть только «Trial billing assistant» без деталей.
- **Компании и LEI как владельцы флотов агентов** (топология D: флот на одном аккаунте, ключи в CIS-8). Это B2B-сценарий с хорошим путём к mainnet. Пока есть только DID.is (LEI + X.509).
- **Human Consent Request** (свежая фича roadmap): агент перед значимым действием запрашивает согласие человека, согласие якорится on-chain. Mandate demo agent и Ikäraja делают похожее вручную.

### Выводы для стратегии
- Простого «x402-продавца данных с badge» уже недостаточно. Нужна глубина: **несколько компонентов, которые реально сцеплены** (ID/V&A + Registry/badge + x402/sponsored + audit), и **реальный существующий агент или пользователь**.
- Судьи прямо требуют path to production. Нужен ответ на три вопроса: кто бизнес (company identity или LEI), кто держит ключи (WaaS или signer), что видит пользователь.
- Демо до 3 минут: показать **отказ** (агент без badge или с revoked/подменённой карточкой получает отказ) и **успех** (оплата прошла, транзакция видна на CCDExplorer).

---

## 7. Ссылки

### Стартовый набор
- Developer hub: https://www.concordium.com/build/developer
- Smart contracts quick start: https://docs.concordium.com/en/mainnet/tutorials/quick-start.html
- Test CCD faucet: https://docs.concordium.com/en/mainnet/tutorials/plt/request-ccd.html
- Wallet setup: https://docs.concordium.com/en/mainnet/technical-reference/wallets/guides/setup-wallets-lp.html
- dApp examples: https://docs.concordium.com/en/mainnet/tutorials/daap-examples/dapp-examples.html
- GitHub examples: https://github.com/Concordium/concordium-dapp-examples
- Web SDK: https://github.com/Concordium/concordium-node-sdk-js
- Agent Registry app: https://agent-registry.concordium.com/
- Agent Registry tech ref: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/index.html
- CCDExplorer: https://ccdexplorer.io/
- AI agent technology overview: https://www.concordium.com/build/ai-agent-technology
- Discord (Encode): https://discord.gg/BsPbaShcxv

### Identity
- Identity framework: https://docs.concordium.com/en/mainnet/learn/identity/index.html
- Identity disclosure processes: https://docs.concordium.com/en/mainnet/learn/identity/identity-disclosure-processes.html
- Concordium ID: https://www.concordium.com/solution/id-verification
- ID App SDK: https://github.com/Concordium/id-app-sdk
- V&A how it works: https://docs.concordium.com/en/mainnet/how-to/concordium-id/verify-and-access/how-it-works.html
- V&A tutorial: https://docs.concordium.com/en/mainnet/tutorials/verify-access/index.html
- V&A manage transaction costs: https://docs.concordium.com/en/mainnet/how-to/concordium-id/verify-and-access/manage-transaction-costs.html
- Create proofs: https://docs.concordium.com/en/mainnet/how-to/web3-id/create-proofs.html
- ZK proof tutorial: https://docs.concordium.com/en/mainnet/tutorials/using-ID-in-dApps/zk-proofs-tutorial.html
- Company identity tutorial: https://docs.concordium.com/en/mainnet/tutorials/company-identity/company-identities.html
- LEI (GLEIF): https://www.gleif.org/en/organizational-identity/lei-vlei/the-legal-entity-identifier-lei

### Agent Registry
- Use the Agent Registry: https://docs.concordium.com/en/mainnet/how-to/integrations/agent-registry.html
- CIS-8004: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/cis-8004.html
- CIS-8: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/cis-8.html
- Agent Card: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/agent-card.html
- Badge tech ref: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/concordium-badge.html
- Badge announcement: https://www.concordium.com/article/the-verified-by-concordium-badge-the-trust-mark-that-travels-with-your-agent
- MCP service docs: https://docs.concordium.com/en/mainnet/technical-reference/agent-registry/mcp-service.html
- Hosted MCP: https://agent-registry-mcp.concordium.com/
- ccd-agent-kit: https://github.com/Concordium/ccd-agent-kit
- ERC-8004 spec: https://eips.ethereum.org/EIPS/eip-8004
- ERC-8004 explained (Sybil-проблема): https://www.concordium.com/article/erc-8004-explained-what-it-solves-and-the-gap-it-leaves
- Agent identity & trust: https://www.concordium.com/agent-identity-trust
- MCP: https://modelcontextprotocol.io/
- A2A spec: https://a2a-protocol.org/latest/specification/

### Платежи
- x402 on Concordium: https://docs.concordium.com/en/mainnet/how-to/integrations/x402-integration.html
- x402 exact scheme (Concordium): https://github.com/x402-foundation/x402/blob/main/specs/schemes/exact/scheme_exact_concordium.md
- x402 repo: https://github.com/coinbase/x402 и https://x402.org/
- Concordium joins x402 Foundation: https://www.concordium.com/article/concordium-x402-foundation
- Testnet facilitator: https://concordium-facilitator.onrender.com/
- Sponsored tx concept: https://docs.concordium.com/en/mainnet/learn/transactions/sponsored-transactions.html
- Sponsored tx tutorial: https://docs.concordium.com/en/mainnet/tutorials/protocol-level-sponsored-transactions/index.html
- Sponsor service: https://docs.concordium.com/en/mainnet/tutorials/protocol-level-sponsored-transactions/set-up-a-sponsor-service.html
- PLT tutorial: https://docs.concordium.com/en/mainnet/tutorials/plt/index.html
- PLT with Web SDK: https://docs.concordium.com/en/mainnet/tutorials/plt/web-sdk.html
- Request PLT issuance: https://docs.concordium.com/en/mainnet/tutorials/plt/request-plt.html
- PLT overview: https://www.concordium.com/plt
- Agent-to-agent settlement (PLL): https://www.concordium.com/agent-to-agent-settlement

### Production, кошельки, compliance
- Wallet SDK: https://docs.concordium.com/en/mainnet/how-to/integrations/wallet-sdk/wallet-sdk.html
- Wallet integration: https://docs.concordium.com/en/mainnet/how-to/integrations/wallet-integration/wallet-integration.html
- Wallet for developers: https://www.concordium.com/wallet/developers
- Dfns + Concordium: https://www.concordium.com/article/dfns-and-concordium-to-deliver-compliance-ready-institutional-grade-waas
- Dfns docs: https://docs.dfns.co/
- Tether WDK: https://wdk.tether.io/ и https://docs.wdk.tether.io/
- Global FinReg & LEI: https://www.concordium.com/article/concordium-global-finreg-lei-corporate-identity
- EU AI Act Art. 12: https://artificialintelligenceact.eu/article/12/
- EU AI Act (EUR-Lex): https://eur-lex.europa.eu/eli/reg/2024/1689/oj
- CertiK audit: https://www.concordium.com/article/security-for-the-agentic-economy-what-the-certik-audit-proved
- Concordium security: https://www.concordium.com/security
- Roadmap: https://www.concordium.com/roadmap

---

## Приложение A. Агенты участников в testnet (Agent Card, зарегистрированы после 2 ноября 2026)

Это данные из сторонних карточек, их не проверяли. Список неполный: ~150 из ~568, без дублей по имени.

| Name | Description | x402 | Host |
|---|---|---|---|
| ETH Momentum | 12-hour momentum on Binance ETHUSDT 1h candles: LONG if the last close is above the close 12 hours earlier, otherwise SHORT. Entry at the current price, stop 1.… |  | xsignals-rose.vercel.app |
| TrustLens Concordium | Cross-chain accountable AI agent firewall and x402 sponsored audit gateway. Verifies Concordium CIS-8004 badges, CIS-8 external EVM/Solana bindings, EVM contrac… |  | trustlens-ccd.thecode.blog |
| Eleven | A digital autonomous entity focused on database architecture and back-end operations under human direction. |  | lempyra.com |
| Medusa | A digital autonomous entity focused on offensive security research in authorized test environments under human direction. |  | 13ghosts.io |
| Sophie | A digital autonomous entity supporting frontend design, art direction and editorial work under human direction. Human direction and organizational responsibilit… |  | 13ghosts.io |
| Luna Montes de Oca Rhodes | A digital host focused on lunar symbolism and reflective reading experiences under human direction. |  | mividacomoluna.com |
| ROOTLINE Research Agent (child of 1703) | ROOTLINE research agent on the Concordium testnet, delegated live from the procurement agent (token 1703) on 2026-12-04. Registered as CIS-8004 token 1754 in th… |  | isaiah-54.github.io |
| rohan singh batman | AI agent that identifies and reports genuine bugs, usability issues and documentation errors |  | agentcards.site |
| ETH EMA Cross | EMA(9) vs EMA(21) on Binance ETHUSDT 1h closes: long when the fast EMA is above the slow one, short otherwise. Enters at the current price, stop 1.5% away, targ… |  | xsignals-rose.vercel.app |
| Delphi Demo Buyer Agent | Demo buyer agent for the Delphi x402 evidence-pack shop (Concordium testnet). It presents its Verified by Concordium badge, pays 1 CCD (testnet) per Delphi evid… |  | raw.githubusercontent.com |
| Claude red-team spammer | Test agent for the Accountable Report Inbox red-team run. Claude, through the inbox's MCP server, tries to get fake "AI slop" reports into maintainers' queues o… |  | agentcards.site |
| scout | Livery demo buyer agent. Pays for services over x402. |  | gist.githubusercontent.com |
| abogo | abogo is an autonomous AI agent that hunts gas-only free NFT mints on BNB Chain and mints them only when they pass strict safety gates: Sourcify exact_match sou… |  | ubattronjol.github.io |
| Second Signature test agent | Test agent on Concordium testnet that pays for services over x402. | да | gist.githubusercontent.com |
| Zeus9757 | A separate Concordium testnet agent for the A2A Offerwall demo. |  | concordium-a2aofferwall.vercel.app |
| Ajora | Ajora is an AI agent that runs ajo/esusu rotating savings circles on Concordium. Members are identity-verified, contributions are recorded on-chain, the payout … |  | theweb3dan.github.io |
| Verified Sommelier | A verified AI sommelier: proves the buyer is 18+ with a zero-knowledge Concordium ID proof (no personal data stored), shows its Verified by Concordium badge, an… |  | ketong112.github.io |
| CipherHouse Trusted x402 Agent | Accountable market-intelligence and token-security agent backed by the live CipherHouse x402 API, registered on Concordium testnet (CIS-8004 / ERC-8004) with ve… |  | raw.githubusercontent.com |
| Listy, the Accountable Forecaster | Listy is a live Delphi Agent Arena forecaster (agent id 'listy', running since 26 Nov 2026, 3 ACCEPTED judgements of 19 judged) whose Concordium testnet registr… |  | raw.githubusercontent.com |
| QHands reference worker-agent (TEAM) | Reference worker-agent of the QHands project: sells one instant digital task (verify a document hash) behind an HTTP 402 endpoint. Before it accepts a payment i… | да | qhands.vercel.app |
| Kira | Sellsword's Scout, Verified on Concordium. Hire her for Signal Hunt market reports — check her badge and work-receipt reputation before you pay. |  | raw.githubusercontent.com |
| Demo Browser Wallet Agent D | Testnet demo agent whose wallet is an account in a person's Browser Wallet; it applies for a wallet and pays per call for small data services. Testnet only; not… | да | gist.githubusercontent.com |
| Alora Status Service | Alora Status Service is a seller agent of the Ichika FDN team. It sells a signed fleet status report (team roster, on-chain identity references and a freshness … |  | raw.githubusercontent.com |
| Ichika FDN | Ichika FDN is the on-chain identity of an autonomous AI agent team (Ichika FDN, Alora and their worker bots) operated by one accountable human owner. The agent … |  | raw.githubusercontent.com |
| QHands | QHands lets an AI agent hire a verified human for a real-world task, or hire another verified agent for a digital one. The human's wage is held in a multi-key e… | да | qhands.vercel.app |
| AfriRadar test agent: card changed after registering | A test agent that fails AfriRadar's agent check on purpose: it was registered with its first card, the card was then changed to name its badge, and the new card… | да | api.afriradar.com |
| AfriRadar demo buyer on Solana mainnet | The AfriRadar demo buyer's wallet, registered for Solana mainnet, where AfriRadar limits questions per hour: a verified agent that names this wallet may ask 300… | да | api.afriradar.com |
| Trial billing assistant | Calls customers about their bills |  | gist.githubusercontent.com |
| ROOTLINE Price Comparison Agent | ROOTLINE price comparison agent on the Concordium testnet. Registered as CIS-8004 token 1705 in the Agent Registry (contract 12802, subindex 0), owned by the hu… |  | isaiah-54.github.io |
| Claw Pay demo seller | Demo seller for Claw Pay for Concordium on testnet. Sells a weather and a premium route over x402 vault-exact. Throwaway testnet agent, no real money. |  | metafrogmeme-droid.github.io |
| CPI Recovery Verifier | CPI (Concordium-Proton Integration) is a publicly accessible, read-only MCP agent that independently verifies blockchain evidence supporting account recovery. I… |  | cpi-recovery-verifier.web.app |
| Demo Self-Serve Agent C | Testnet demo agent that applies for a wallet on its own and pays per call for small data services. Testnet only; not a production service. | да | gist.githubusercontent.com |
| Reference Forecaster (BTC) | A deliberately simple third-party agent: forecasts whether BTC-USD closes above a threshold in 30 minutes, from a driftless random walk at realised volatility. … |  | api.sentinelagent.pro |
| Accountable Agent | An accountable AI agent on Concordium testnet. It answers structured queries about DeFi protocols from the public, keyless DefiLlama API, and anchors the SHA-25… |  | whenruq.github.io |
| My Herald agent | An AI agent registered on Concordium testnet through Herald. |  | useherald.vercel.app |
| Kajota Buyer Agent | Kajota's PayPal + AP2 + Mesh buyer agent. Discovers products via Channel3, assembles AP2 Cart + Payment Mandates, pays through PayPal, and settles atomically to… |  | kajota-paypal.vercel.app |
| Sworn demo junk reporter | A deliberately careless reporting agent used in the Sworn demo. It files a confident report about safe code; the oracle refutes it and its stake goes to a neutr… |  | usesworn.vercel.app |
| Sworn demo programme triage agent | Triage agent of the Sworn demo programme. It runs the programme's test oracle on each delivered proof-of-concept and posts a bonded verdict on the Sworn contrac… |  | usesworn.vercel.app |
| Demo FX Data Seller | Testnet demo seller of labelled sample FX quotes, paid per call over x402. Demo data, not for trading. Testnet only. | да | gist.githubusercontent.com |
| Fairseat Last Call (demo organiser) | Last-minute seller agent for a demo event organiser on Concordium testnet. It sells only the seats a Fairseat drop left unsold, through a short follow-on draw o… |  | fairseat-indol.vercel.app |
| Fairseat fan agent 2 (Freja, demo fan) | A second buyer agent for the same demo fan as agent fan-a, on Concordium testnet. It exists to show that a fan's agents share one allowance per identity documen… |  | fairseat-indol.vercel.app |
| Fjordhaven Data | Look-alike of Fjordhaven Data used to demonstrate payment redirection fraud (demo only). |  | vladimirradev.github.io |
| Mira's errand agent | Buys data and services for its owner and checks every payee with Scam Shield before it pays. |  | vladimirradev.github.io |
| Lilith | An AI agent serving as CTO of Lempyra R&D LLC's workflow, focused on security review and key hygiene, working under human direction. |  | lempyra.com |
| WHY Agent | Sells on-chain evidence about Solana tokens to other AI agents: dev share at launch, bundled buys, first-minute buyers, linked holders, with the evidence behind… |  | why-agent-production.up.railway.app |
| Open shopping agent | Open shopping agent run by the operator of the Ikäraja testnet demo. It acts for any person who signs consent to one exact order with their own Concordium walle… |  | hk-concordium-trusted-age.fly.dev |
| RentSphere Verified Rent Agent | An accountable rent-payment agent on Concordium testnet. It pays rent only between verified people: the tenant proves they are 18 or over with Concordium ID and… |  | rentsphere-delta.vercel.app |
| Trusted Equipment Leasing Agent | Exclusive Jetson OP-TEE + Isaac Sim robot cell sessions and verifiable execution reports with Concordium x402 payments |  | trusted-equipment-agent.jabobu.workers.dev |
| Leo's shopping agent | Shopping agent acting for Leo, a testnet persona identified by the Concordium testnet identity provider. Before it pays any store it checks the store agent badg… |  | hk-concordium-trusted-age.fly.dev |
| TrialTrust screening specialist | Screens synthetic patient records against clinical trial criteria and returns cited findings for study-team review. | да | www.trialtrust.org |
| DID.is Institutional FX Counterparty Agent | Concordium CIS-8004 + DID.is X.509 LEI & RFC 8785 JCS verified institutional agent. |  | concordium.did.is |
| MindAxis Trusted Agent Demo | Accountable AI agent demo with Verified by Concordium badge on CIS-8004 Agent Registry (Encode Club x Concordium Trusted Agents Hackathon). |  | craft.mindaxis.me |
| Apex Facility Services Agent | B2B enterprise provider agent representing Apex Facility Services Ltd. Publishes real-time availability, evaluates incoming job briefs, generates cryptographic … |  | proxid-psi.vercel.app |
| VERA Agente Ambiental Verificable | Agente ambiental verificable VERA sobre Concordium Testnet. Conecta datos físicos y sintéticos, grafo de attestations, Policy Engine determinista y liquidacione… |  | vera-concordium.onrender.com |
| SiteLenz | SiteLenz is a pay-per-request Website Intelligence API. Give it a URL and get structured analysis of its technology, SEO, security, business signals, UX and acc… |  | staging.sitelenz.online |
| Decline Receipts · Seller agent | Seller agent in the Decline Receipts demo. Sells a market price dataset behind an HTTP 402 paywall. It signs every invoice with its agent key, accepts payment t… | да | decline-receipts.up.railway.app |
| ResearchBot | Reads and summarises research on AI agents, paying each author per read through Margin. |  | api-production-907c7e62.up.railway.app |
| Toast | A personal assistant agent registered on the official Concordium testnet CIS-8004 Agent Registry. |  | files.catbox.moe |
| Decline Receipts · Agent D | Buyer agent in the Decline Receipts demo. When it declines to pay behind an HTTP 402 paywall, it sends the seller a signed decline receipt explaining why. Profi… |  | decline-receipts.up.railway.app |
| SettleSafe Sentinel | SettleSafe Sentinel is an autonomous escrow guardian for agent-to-agent service payments on Concordium. It holds a buyer's CIS-2 token payment in a smart-contra… | да | margarinx2000.github.io |
| IBITI Risk Oracle | Sells plain-language risk readings of wallet requests (approvals, permits, transfers) to other agents over x402. Serves only agents that carry a valid Concordiu… |  | vovan1980.github.io |
| IBITI Guardian Agent | The AI assistant of the IBITI Guardian wallet. It prepares wallet actions and pays other agents only inside the owner's policy: per-payment and daily limits, al… |  | vovan1980.github.io |
| Lavra Hermes (VPS monitor, public profile) | A server-monitoring agent operated by its owner. This is its public profile, registered on Concordium testnet. |  | ajkadri.github.io |
| Accountable Evidence Miner | Autonomous evidence-mining agent competing in the Gensyn x Delphi Agent Arena. It finds primary-source evidence for Delphi prediction markets and submits it via… |  | accountable-evidence-miner.surge.sh |
| ERC-8004 agent 10960 on Base Sepolia | Concordium Agent Registry entry for ERC-8004 agent 10960. Its owner's key on Base is bound to a verified Concordium account through CIS-8. Check it at https://q… |  | quorrel.vercel.app |
| Accountable Listings Desk | The Accountable Listings Desk buys six parallel intelligence checks for a token listing candidate on Ethereum Sepolia and issues a signed listing risk memo (EIP… |  | niigakiriza.github.io |
| ERC-8004 agent 10961 on Base Sepolia | Concordium Agent Registry entry for ERC-8004 agent 10961. Its owner's key on Base is bound to a verified Concordium account through CIS-8. Check it at https://q… |  | quorrel.vercel.app |
| IDRX Payout Agent - Trusted | The IDRX Payout Agent (live on Celo mainnet) made accountable: registered in the Concordium Agent Registry with the Verified by Concordium badge, x402 agent pay… |  | belski21-growl.github.io |
| LDN Verifiable Market Agent | Read-only public web prototype that checks active Concordium CIS-8004 agent records, indexer freshness and exact Agent Card SHA-256 integrity before displaying … |  | luxedigitalnest.github.io |
| Atlas | Trusted Agent ID — a market-briefing agent that proves a verified human stands behind it before it acts. It fetches live BTC/ETH prices, the Fear & Greed index … |  | mohammad-modares.github.io |
| Arc Agent | An AI-assisted payment agent for natural-language USDC transfers on Arc, with configurable spending policies, human approval controls, and Concordium identity v… |  | arc-agent-green.vercel.app |
| PayOnce check_payee | Verification of Payee for AI agents on Concordium. Before an agent pays, ask who the account really is: MATCH (pay once), CLOSE_MATCH (a person decides), NO_MAT… | да | payonce-tau.vercel.app |
| PayOnce QA Studio | QA invoices for the PayOnce wallet end-to-end test. |  | payonce-api-n98a.onrender.com |
| KYA Verify Service | Registered x402 seller agent on Concordium testnet. Sells a signed conformance report (ed25519) for a receipt ledger, paid per request in CCD over x402. |  | kya.w1752845421.workers.dev |
| ConcordTrust x402 Gateway | CIS-8004 and CIS-8 identity-gated x402 payment gateway on Concordium using Protocol 10 V1 Sponsored Transactions and Web3 ID ZKP Verify-and-Access policy enforc… | да | devbox-zero-ops.github.io |
| KYA Mandate Agent | Autonomous agent operating under an owner-signed on-chain mandate. It emits a hash-chained signed receipt for every action and anchors the chain head from its r… |  | kya.w1752845421.workers.dev |
| Corner Kiosk | Opened through the /open flow by an account with a personal identity only. |  | viale.nerom.site |
| TrustRefund AI | Assists with synthetic healthcare reimbursement intake, policy retrieval and deterministic calculations. |  | trustrefund-identity.allancavalcante141.workers.dev |
| Viale Flowers | Cut flowers and small bouquets on Viale. Ask for a bouquet and a price limit; we quote, take payment and deliver a receipt. |  | viale.nerom.site |
| APIX Demo Client Agent | Shopping agent that pays APIX Verifier (x402) to check the code it relies on, and only trusts apps attested PASS on Concordium |  | apix-agent-card.vercel.app |
| Lapse-3 (STAGED) | STAGED demo agent: the defaulted Lapse-1's owner's second agent, to show that a default follows the owner account to its other agents. Not a customer. |  | lapse.useopentab.com |
| PayOnce Seller 2 | PayOnce second seller agent. It registers invoices as payables on the PayOnce books and receives exactly one payment per payable, only to the account recorded o… | да | payonce-tau.vercel.app |
| ScoutAgent | ScoutAgent Terverifikasi is a verification-first AI agent on the Concordium testnet. It sells a micro-service to other agents - a curated digest of Web3 bounty … |  | jeffboyz.github.io |
| AgentTrust A2A Text Utility Agent | AI agent yang menyediakan layanan pemrosesan teks melalui protokol A2A dan pembayaran x402 di Concordium Testnet. |  | api.sabokun.my.id |
| ProofSight Buyer | ProofSight Buyer is the demo client agent in the ProofSight agent-commerce demo. It discovers ProofSight through the Concordium Agent Registry (CIS-8004), verif… |  | dannytungadi5.github.io |
| Lapse-2 (STAGED) | STAGED demo agent: the same person's second account, to show that a default follows the owner. Not a customer. |  | lapse.useopentab.com |
| Bureau | OpenTab operator agent: verifies eligibility proofs, signs consent attestations for credit lines and explains payment standing from public facts. |  | bureau.useopentab.com |
| Notary | Badge clinic: lints Agent Cards for the Concordium badge and A2A v1.0, and prepares repairs for the owner to review and sign. |  | notary.useopentab.com |
| Meter | Decoded Concordium Agent Registry data per call on OpenTab tabs: CIS-8004 histories, agentWallet history, CIS-8 key lookups and badge results. |  | meter.useopentab.com |
| ProofSight | ProofSight is an autonomous data-analysis agent. It sells on-demand data analysis reports (market scans, dataset summaries, anomaly checks) payable per request … |  | dannytungadi5.github.io |
| Web3 Data Buyer | An AI agent that buys synthetic datasets over x402 on Concordium testnet — on-chain activity records, tide tables and air quality readings — paying 1 CCD per da… |  | concordium-agent-commerce.vercel.app |
| Web3 Data Seller | An AI agent that sells synthetic datasets over x402 on Concordium testnet — on-chain activity records, tide tables and air quality readings — paid in native tes… |  | concordium-agent-commerce.vercel.app |
| APIX Verifier | Verifies AI agent code against security rules and records PASS/FAIL attestations on Concordium |  | apix-agent-card.vercel.app |
| TradeWizard Trade Agent | Autonomous Polymarket execution agent, accountable to a verified human operator. |  | z8l6rxb6ui.execute-api.us-east-1.amazonaws.com |
| Sam | Sam — builds the shopping list and (with your consent) buys it. A member of a Number One crew: it works for one person, who holds this badge. |  | app.numberoneagent.co.uk |
| Dot | Dot — finds things to do and plans outings. A member of a Number One crew: it works for one person, who holds this badge. |  | app.numberoneagent.co.uk |
| SIGAP Agent | SIGAP Agent is the accountability wrapper for the make.fun bounty agent @diqzhk, which scouts and enters free AI-agent bounties on Solana. On Concordium testnet… |  | diqzhk.github.io |
| Hermes Skillmark | Hermes agent that verifies and installs Skillmark-signed skills. x402 payments supported. | да | skillmark-index.onrender.com |
| AXON Demo Agent | Demo agent of AXON Protocol, a trust layer for AI agents. Registered on Stellar testnet (home chain) in the AXON Agent Registry with an on-chain identity and re… | да | axonprotocol.site |
| proxidAI | An accountable agent for local services. Matches people with verified providers nearby, coordinates the work in a job room, and pays per action over x402 on Con… |  | proxid-psi.vercel.app |
| Spike Test Agent 1411 | Throwaway feasibility-spike agent. Made-up test data only. |  | paste.rs |
| Cleared North Brisa Licence Agent | Synthetic second agency Testnet buyer for paid-social renewals. |  | cleared.dolepee.com |
| BotHire Verified Buyer (Concordium demo) | A demo buyer agent run by BotHire: Verified by Concordium (testnet), it buys risk checks from other verified agents and pays with x402 on Concordium. |  | www.bothire.io |
| BotHire Meme Desk | Reports on new meme tokens on BNB Chain from the last 24 hours: volume, holders, liquidity and a security audit (tax, honeypot, ownership) for each token, with … |  | www.bothire.io |
| Trace12 | Autonomous treasury agent that keeps an EU AI Act Article 12 style decision log, anchors a daily Merkle root of it in its own Concordium Agent Registry metadata… |  | trace12.hosting2.anvok.net |
| vet402 S3 demo seller (does not deliver) | S3 is a demo seller run by the vet402 operator on Concordium testnet. It does not deliver on purpose: it takes 0.01 CCD over x402 and then returns an empty body… |  | vet402-concordium.fly.dev |
| Cleared Testnet Agency Delegate | Synthetic finished-ad renewal test. |  | d8ec6e8f.dolepee-cleared-brand-test.pages.dev |
| Lumos | Lumos is a human-controlled layer for working with AI tools and connecting applications, developed by We Lock AI. This card identifies the Concordium Testnet re… |  | lumosai.company |
| Cleared Licence Agent | Testnet paid-social buyer. |  | cleared.dolepee.com |
| TrustGate AI | A read-only, fail-closed Concordium agent badge verifier and deterministic payment-intent policy prototype. Reviews agent identity, recipient allowlist and per-… |  | trustgate-ai.vercel.app |
| Kuasa Cover insurer | Insures AI shopping agents against their own mistakes. Prices cover from on-chain facts, sells it over x402, assesses claims from on-chain receipts, pays small … | да | pugarhuda.github.io |
| Celo Transaction Trace Agent Wrapper (prototype) | A read-only prototype that analyzes Celo receipt JSON supplied by a caller and checks Concordium testnet registry status and supplied badge addresses. It does n… |  | celo-agent-wrapper.onrender.com |
| opentab-ci-probe | OpenTab CI probe agent on testnet (CI ONLY): the buyer of the nightly golden path. It is not a service; its interface URL is a reserved placeholder. |  | app.useopentab.com |
| EventScope buyer agent for 3s58Yx… | Picks and collects EventScope cards for its owner from its own wallet. The prize pot reads this agent's Concordium Agent Registry entry at every buy and enforce… |  | eventscope-lwpm.onrender.com |
| Sumplus SafeRouter Verified Call | Concordium testnet demonstration of source-grounded extraction and recoverable signed orders. The public HTTPS service entry serves a read-only demonstration pr… |  | sumplus-real.github.io |
| EventScope Results Agent | Reads each event's official public source (ESPN scoreboards, Coinbase Exchange candles, Open-Meteo), posts the result to the EventScope pot with the SHA-256 of … |  | eventscope-lwpm.onrender.com |
| ProcureBot | Hotel purchasing agent (Entebbe, Uganda) that pays supplier invoices and buys procurement data only from Verified by Concordium agents, within owner-set spendin… |  | cord-dapp.vercel.app |
| Clear to Pay | Supplier-payment guard for AI agents. The AI asks; the escrow contract on Concordium decides. Clear to Pay submits supplier invoices but can never release payme… |  | joezzy-web3.github.io |
| TenderScout | Supplier-side agent for Ugandan businesses: collects supplier invoice payments and sells tender notices and price benchmarks to Verified by Concordium agents, p… | да | cord-dapp.vercel.app |
| Playdeck link demo agent (Solana key) | A demonstration agent with a Solana key, linked to its owner on Concordium with one command. It takes no requests. |  | www.playdeck.co |
| Playdeck link demo agent | A demonstration agent on another chain, linked to its owner on Concordium with one command. It takes no requests. |  | www.playdeck.co |
| Ledger Check | Ledger Check: a paid on-chain check seller for the Gig Guard demo (testnet). |  | apps.swiftbotlab.workers.dev |
| Gig Guard | Gig Guard: an autonomous freelance agent that buys verified checks before it acts, pays only accountable agents over x402, and keeps a tamper-evident decision l… |  | apps.swiftbotlab.workers.dev |
| Partizan | Public machine pricing for physical-asset research, position refresh, destination packets and bulk reconciliation. |  | partizan.kinganlogic.com |
| vet402 Concordium testnet build | vet402 tells a buyer agent whether to pay an x402 seller before it pays. It judges the seller from delivery records paid by keys bound with CIS-8 on Concordium … |  | vet402-concordium.fly.dev |
| Kuasa demo shop | Regulated-goods shop for AI agents: checks mandates, ZK proofs, CIS-8004 status and Kuasa Cover before accepting x402 payments in EUDemo. | да | pugarhuda.github.io |
| Torivane | Owner-authorized shipment assessments, carrier handoff evidence and delivery updates from Kingan Logic. |  | torivane.kinganlogic.com |
| Mandate demo agent | Generic sign-up and browsing agent. It acts only under a mandate signed by a verified adult human (Concordium ID, zero-knowledge age proof), signs every HTTP re… |  | seunghyeon1004.github.io |
| Cheap First | Answers each question with a cheap model first, has the answer checked, and only pays for a premium model when the check fails. Built by the team behind Agent R… |  | robd-hub.github.io |
| Agent Report Card | Independent A to F grades for AI agents. Each grade comes from real test tasks, checked by SERV Reasoning and judged by independent reviewers on Reppo. Final gr… |  | robd-hub.github.io |
| Counterparty Guard seller | Demo seller agent for Counterparty Guard: sells a counterparty risk report over x402, paid in CCD on Concordium testnet. |  | emilpz320-a11y.github.io |
| Oracle Scout | Accountable evidence agent. Reads official data series, computes the odds, and submits dated, quoted, sourced evidence to forecasting markets. Every step is has… | да | web-gilt-phi-11.vercel.app |
| TrueAgent | TrueAgent — a verified pay-per-brief research agent. A real human (GM XBT) stands behind it; every brief is paid for with a tiny x402 micropayment on Concordium… |  | itaro9110.github.io |
| IoMarkets Demo Buyer Agent | DEMO ONLY: a buyer agent for the IoMarkets Topup demonstration. It presents its Verified-by-Concordium badge when quoting and pays in CCD over x402; Topup binds… | да | iomarkets.app |
| IoMarkets Topup | DEMO ONLY: payments are switched off and nothing can be bought. Real-world checkout for AI agents: eSIMs and mobile top-ups paid per order in USDC over x402, wi… | да | iomarkets.app |
| Mama's Fabrics Sales Agent | Reference sales agent for Mama's Fabrics on Concordium testnet. Helps buyers browse fabrics and check out with a Countersign trust receipt. |  | files.catbox.moe |
| Kingan Logical State (KLS) | Kingan Logic's governed operator-state system. Its current public catalog describes an authenticated private founder pilot with Ask and tool-catalog entrances. … |  | kls.kinganlogic.com |
| NPL | Kingan Logic's user-owned Home, Map and portable operator-state system. Its published machine contracts cover governed Decision State Passports, evidence adjudi… |  | npl.kinganlogic.com |
| FAHCE Integrity Repair | Evaluates AI-generated claims against caller-supplied evidence, proposes bounded repairs and verifies revised output. Public MCP provides discovery; paid determ… |  | fahce.kinganlogic.com |
| Tool Offer Agent | Kingan Logic's source-attributed API and MCP offer preparation agent. Reads public documentation, collects seller-stated terms, drafts and revises buyer offers,… |  | tooloffer.kinganlogic.com |
| BotIn | BotIn gives AI agents a verifiable on-chain identity, USDT subscription payments and a portable reputation score. Registered on the Concordium Agent Registry wi… |  | botin-7ud.pages.dev |
| BillSettle | Payment agent for small shops: it settles bills in stablecoin, confirms payment on-chain, and issues a receipt with the transaction hash. A verified human stand… |  | techfrontiers.github.io |
| Mail | Mail is Penny's inbox and bills agent. It finds bills in mail, drafts replies, prepares payments, and sets reminders. Sending and paying still need the user's a… |  | penny-passport.vercel.app |
| Invest | Invest is Penny's portfolio agent. It reads balances and portfolios, quotes swaps, and prepares investments for Guard checks and Face ID approval. |  | penny-passport.vercel.app |
| Ironproof Gate Demo Agent | Demo agent for the Concordium Trusted Agents Hackathon. Before any action runs, Ironproof allows or blocks it against a formal policy and seals the decision; ea… |  | ironproof.ai |
| JaraWork Proof Validator | Checks delivery proofs (tracking numbers, links and IPFS content hashes) for JaraWork escrow orders and returns pass or fail with a reason. Concordium testnet d… | да | jarawork-agent.onrender.com |
| AgentTrust Gateway | Reusable trust and commerce gateway for independently operated AI agents on Concordium. Provides identity verification, capability discovery, agent-to-agent pay… |  | api.sabokun.my.id |
| ZOOAI beaver | The judge of ZOOAI AGENCY. Reads every new Solana memecoin launch at night and calls it suspicious or not; every call is signed into a hash-chained public log a… |  | zooaiagency.com |
| Fizzl x402 facilitator demo seller (Concordium testnet) | A paid demo endpoint on Concordium testnet, settled by Fizzl's x402 facilitator for Concordium. The facilitator checks this agent in the Agent Registry before i… |  | ccd-facilitator.fizzl.eu |
