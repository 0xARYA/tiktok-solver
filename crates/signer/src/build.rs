use serde::{Deserialize, Serialize};

/// What one release of the signing scripts fixes. Never changes once extracted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub sdk_version: String,
    pub scm_version: String,
    pub signing: Signing,
}

/// How a release signs the requests of its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signing {
    /// SDK 5.0: a computed `X-Bogus`, then `_signature`.
    Legacy,
    /// SDK 5.1: as 5.2, but `X-Gnarly` leaves out the release and the page's request counts.
    EarlyGnarly,
    /// SDK 5.2: a computed `X-Bogus`, then `X-Gnarly`.
    Gnarly,
    /// SDK 5.3: `X-Dynosaur`, which vouches for the extra script, then `X-Gnarly`.
    Dynosaur(ExtraScript),
}

/// The second script (`webmssdk_ex`) a page loads. An older one proves nothing: its version is `0`, its seed zero
/// and its proof empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraScript {
    pub scm_version: String,
    pub seed: u32,
    /// Its `computeExProof`, which every release writes in another way. The last step is the result.
    pub proof: Vec<Step>,
    /// The proof the server issues for the script.
    pub server_proof: String,
    /// When the server issued it, in Unix milliseconds.
    pub issued_at: u64,
    /// How the script writes its report. Nothing for one without a proof.
    pub numbering: Option<Numbering>,
}

/// The numbers a script puts in the place of its report's names. It lists the names by their hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbering {
    pub salt: u32,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    /// Nothing for a name the script keeps elsewhere, which an object has one of at most.
    pub name_hash: Option<u32>,
    pub number: u32,
    /// The fields of an object.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

/// One calculation on unsigned 32-bit numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub operation: Operation,
    pub left: Operand,
    pub right: Operand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Xor,
    Or,
    Add,
    Multiply,
    ShiftLeft,
    ShiftRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operand {
    /// The page's seed.
    Seed,
    Number(u32),
    /// The result of an earlier step, by its position.
    Step(usize),
}
