//! Minimal CIS-8004 Agent Registry test double.
//!
//! Implements only what `cordon_mandate::check_draw` consumes: the
//! `agentOf(AgentTokenId) -> AgentView` view, serialized exactly as in
//! CIS-8004 v1.1 (`AgentTokenId ::= (8: Byte) (id: Byte⁸)`, optional fields
//! prefixed with 0/1). Agents are upserted with `upsert`; rejects with
//! `AgentNotFound` (-1) for unknown token ids, like the real registry.
#![no_std]

use concordium_std::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgentTokenId(pub u64);

impl Serial for AgentTokenId {
    fn serial<W: Write>(&self, out: &mut W) -> Result<(), W::Err> {
        8u8.serial(out)?;
        self.0.serial(out)
    }
}

impl Deserial for AgentTokenId {
    fn deserial<R: Read>(source: &mut R) -> ParseResult<Self> {
        if u8::deserial(source)? != 8 {
            return Err(ParseError::default());
        }
        Ok(AgentTokenId(u64::deserial(source)?))
    }
}

impl schema::SchemaType for AgentTokenId {
    fn get_type() -> schema::Type { schema::Type::ByteList(schema::SizeLength::U8) }
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ExternalKeyId {
    pub namespace: String,
    pub key_type: String,
    pub public_key: Vec<u8>,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub enum ExternalRefKind {
    Cis8(ExternalKeyId),
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct ExternalReference {
    pub contract_address: ContractAddress,
    pub kind: ExternalRefKind,
}

#[derive(Serialize, SchemaType, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgentStatus {
    Active,
    Revoked,
}

#[derive(Serialize, SchemaType, Clone, PartialEq, Eq, Debug)]
pub struct AgentView {
    pub token_id: AgentTokenId,
    pub owner_account: AccountAddress,
    pub agent_uri: Option<String>,
    pub metadata_hash: Option<HashSha2256>,
    pub external_reference: Option<ExternalReference>,
    pub agent_wallet: Option<AccountAddress>,
    pub status: AgentStatus,
    pub registered_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub revocation_reason: Option<String>,
}

#[derive(Serialize, SchemaType, Reject, Debug, PartialEq, Eq)]
pub enum RegistryError {
    AgentNotFound,
    #[from(ParseError)]
    ParseParams,
}

#[derive(Serial, DeserialWithState)]
#[concordium(state_parameter = "S")]
pub struct State<S = StateApi> {
    agents: StateMap<u64, AgentView, S>,
}

#[init(contract = "CIS-8004")]
fn init(_ctx: &InitContext, builder: &mut StateBuilder) -> InitResult<State> {
    Ok(State { agents: builder.new_map() })
}

#[receive(contract = "CIS-8004", name = "upsert", parameter = "AgentView", error = "RegistryError", mutable)]
fn upsert(ctx: &ReceiveContext, host: &mut Host<State>) -> Result<(), RegistryError> {
    let view: AgentView = ctx.parameter_cursor().get()?;
    let _ = host.state_mut().agents.insert(view.token_id.0, view);
    Ok(())
}

#[receive(
    contract = "CIS-8004",
    name = "agentOf",
    parameter = "AgentTokenId",
    return_value = "AgentView",
    error = "RegistryError"
)]
fn agent_of(ctx: &ReceiveContext, host: &Host<State>) -> Result<AgentView, RegistryError> {
    let id: AgentTokenId = ctx.parameter_cursor().get()?;
    host.state().agents.get(&id.0).map(|v| v.clone()).ok_or(RegistryError::AgentNotFound)
}
